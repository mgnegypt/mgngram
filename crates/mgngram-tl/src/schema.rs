// TL schema parsing for MGNGRAM.
//
// The vendored schema files under `schema/` come from Kurigram upstream
// commit `778ab4d` (TL layer 237). This crate is the foundation for the
// code generator that will emit every raw TL type and function in Rust,
// mirroring Kurigram's `pyrogram.raw` surface.

use std::collections::HashMap;
use std::fmt;

/// The main Telegram API schema, TL layer 237.
pub const MAIN_API_SCHEMA: &str = include_str!("../schema/main_api.tl");
/// The `MTProto` auth-key creation schema.
pub const AUTH_KEY_SCHEMA: &str = include_str!("../schema/auth_key.tl");
/// The `MTProto` system-messages schema.
pub const SYS_MSGS_SCHEMA: &str = include_str!("../schema/sys_msgs.tl");

/// One `name:type` parameter of a TL constructor or function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    /// Parameter name, for example `user_id` or `flags`.
    pub name: String,
    /// Parameter type as written in the schema, without any flag condition.
    /// For `access_hash:flags.0?long` this is `long`.
    pub ty: String,
    /// The flag field gating this parameter, for example `flags` or `flags2`.
    pub flag_field: Option<String>,
    /// The bit inside `flag_field` gating this parameter.
    pub flag_bit: Option<u8>,
}

/// One TL constructor (a type variant) or function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constructor {
    /// Fully qualified name, for example `messages.sendMessage`.
    pub name: String,
    /// The 32-bit constructor id from the schema.
    pub id: u32,
    /// Parameters in schema order.
    pub params: Vec<Param>,
    /// Result type name, for example `Updates` or `auth.SentCode`.
    pub result: String,
    /// True when declared under `---functions---`.
    pub is_function: bool,
}

/// A parsed TL schema.
#[derive(Debug, Clone, Default)]
pub struct Schema {
    /// TL layer from the `// LAYER n` marker, when present.
    pub layer: Option<u32>,
    /// Every constructor and function, in schema order.
    pub constructors: Vec<Constructor>,
}

/// A schema line that could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// 1-based line number in the schema text.
    pub line: usize,
    /// The offending line, trimmed.
    pub text: String,
    /// What was wrong with it.
    pub reason: &'static str,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TL schema line {}: {} ({})",
            self.line, self.reason, self.text
        )
    }
}

impl std::error::Error for ParseError {}

impl Schema {
    /// Parses a TL schema text.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] for the first malformed constructor line.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let mut schema = Schema::default();
        let mut is_function = false;

        for (index, raw_line) in text.lines().enumerate() {
            let line_number = index + 1;
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(comment) = line.strip_prefix("//") {
                if let Some(layer) = comment.trim().strip_prefix("LAYER") {
                    schema.layer = layer.trim().parse().ok();
                }
                continue;
            }
            match line {
                "---types---" => {
                    is_function = false;
                    continue;
                }
                "---functions---" => {
                    is_function = true;
                    continue;
                }
                _ => {}
            }

            let constructor =
                parse_constructor(line, is_function).map_err(|reason| ParseError {
                    line: line_number,
                    text: line.to_owned(),
                    reason,
                })?;
            schema.constructors.push(constructor);
        }

        Ok(schema)
    }

    /// Looks up a constructor or function by fully qualified name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Constructor> {
        self.constructors.iter().find(|c| c.name == name)
    }

    /// Indexes every constructor by id, for decoding incoming objects.
    #[must_use]
    pub fn by_id(&self) -> HashMap<u32, &Constructor> {
        self.constructors.iter().map(|c| (c.id, c)).collect()
    }

    /// Number of constructors declared under `---types---`.
    #[must_use]
    pub fn type_count(&self) -> usize {
        self.constructors.iter().filter(|c| !c.is_function).count()
    }

    /// Number of functions declared under `---functions---`.
    #[must_use]
    pub fn function_count(&self) -> usize {
        self.constructors.iter().filter(|c| c.is_function).count()
    }
}

fn parse_constructor(line: &str, is_function: bool) -> Result<Constructor, &'static str> {
    let body = line.strip_suffix(';').ok_or("missing trailing semicolon")?;
    let (left, result) = body.split_once('=').ok_or("missing result type")?;
    let result = result.trim();
    if result.is_empty() {
        return Err("empty result type");
    }

    let mut tokens = left.split_whitespace();
    let head = tokens.next().ok_or("missing constructor name")?;
    let (name, id_hex) = head.split_once('#').ok_or("missing constructor id")?;
    if name.is_empty() {
        return Err("empty constructor name");
    }
    let id = u32::from_str_radix(id_hex, 16).map_err(|_| "constructor id is not hex")?;

    let mut params = Vec::new();
    for token in tokens {
        // Template parameters such as {X:Type} declare the generic query
        // type of the invoke* wrappers; they are not wire fields.
        if token.starts_with('{') {
            continue;
        }
        params.push(parse_param(token)?);
    }

    Ok(Constructor {
        name: name.to_owned(),
        id,
        params,
        result: result.to_owned(),
        is_function,
    })
}

fn parse_param(token: &str) -> Result<Param, &'static str> {
    let (name, ty) = token.split_once(':').ok_or("parameter missing type")?;
    if name.is_empty() || ty.is_empty() {
        return Err("empty parameter name or type");
    }

    let (flag_field, flag_bit, ty) = match ty.split_once('?') {
        Some((condition, gated_ty)) => {
            let (field, bit) = condition
                .rsplit_once('.')
                .ok_or("flag condition missing bit")?;
            let bit: u8 = bit.parse().map_err(|_| "flag bit is not a number")?;
            if bit >= 32 {
                return Err("flag bit does not fit in a 32-bit flag word");
            }
            (Some(field.to_owned()), Some(bit), gated_ty)
        }
        None => (None, None, ty),
    };

    Ok(Param {
        name: name.to_owned(),
        ty: ty.to_owned(),
        flag_field,
        flag_bit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_main_api_schema() {
        let schema = Schema::parse(MAIN_API_SCHEMA).expect("main API schema parses");
        assert_eq!(schema.layer, Some(237));
        assert_eq!(schema.constructors.len(), 2700);
        assert_eq!(schema.function_count(), 913);
        assert_eq!(schema.type_count(), 1787);
    }

    #[test]
    fn parses_auth_key_and_sys_msgs_schemas() {
        let auth = Schema::parse(AUTH_KEY_SCHEMA).expect("auth key schema parses");
        assert_eq!(auth.constructors.len(), 21);
        let sys = Schema::parse(SYS_MSGS_SCHEMA).expect("sys msgs schema parses");
        assert_eq!(sys.constructors.len(), 30);
    }

    #[test]
    fn known_constructors_keep_their_ids() {
        let schema = Schema::parse(MAIN_API_SCHEMA).expect("main API schema parses");
        assert_eq!(schema.get("inputPeerUser").map(|c| c.id), Some(0xdde8_a54c));
        assert_eq!(schema.get("user").map(|c| c.id), Some(0xb1b8_cc83));
        assert_eq!(
            schema.get("messages.sendMessage").map(|c| c.id),
            Some(0xfef4_8f62)
        );
        assert_eq!(schema.get("auth.sendCode").map(|c| c.id), Some(0xa677_244f));
    }

    #[test]
    fn flag_gated_params_are_split() {
        let schema = Schema::parse(MAIN_API_SCHEMA).expect("main API schema parses");
        let user = schema.get("user").expect("user constructor exists");
        let access_hash = user
            .params
            .iter()
            .find(|p| p.name == "access_hash")
            .expect("access_hash param exists");
        assert_eq!(access_hash.ty, "long");
        assert_eq!(access_hash.flag_field.as_deref(), Some("flags"));
        assert_eq!(access_hash.flag_bit, Some(0));

        let usernames = user
            .params
            .iter()
            .find(|p| p.name == "usernames")
            .expect("usernames param exists");
        assert_eq!(usernames.ty, "Vector<Username>");
        assert_eq!(usernames.flag_field.as_deref(), Some("flags2"));
        assert_eq!(usernames.flag_bit, Some(0));
    }

    #[test]
    fn constructor_ids_are_unique() {
        let schema = Schema::parse(MAIN_API_SCHEMA).expect("main API schema parses");
        assert_eq!(schema.by_id().len(), schema.constructors.len());
    }

    #[test]
    fn flag_bit_must_fit_in_flag_word() {
        assert!(Schema::parse("user#12345678 flags:# x:flags.31?long = User;").is_ok());
        assert!(Schema::parse("user#12345678 flags:# x:flags.32?long = User;").is_err());
    }

    #[test]
    fn malformed_lines_are_rejected() {
        assert!(Schema::parse("user = User;").is_err());
        assert!(Schema::parse("user#zzzz = User;").is_err());
        assert!(Schema::parse("user#12345678 id = User;").is_err());
        assert!(Schema::parse("user#12345678 id:long = User").is_err());
    }
}
