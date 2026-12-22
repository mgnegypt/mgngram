//! RPC errors, mirroring Kurigram's `pyrogram.errors.rpc_error`.
//!
//! Kurigram generates one Python exception class per known Telegram error.
//! Rust has no exception hierarchy, so the equivalent is one typed
//! [`RpcError`] carrying the exact generated class name, category, id,
//! message template and parameter for every row in Kurigram's error tables.
//! Unknown errors keep the raw wire text and never invent a parameter.

mod table;

use std::fmt;

/// One known Telegram RPC error row from Kurigram's generated tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RpcErrorInfo {
    /// Unsigned Telegram error code.
    pub code: i32,
    /// Category name, for example `Bad Request`.
    pub category: &'static str,
    /// Error id with any numeric parameter blanked to `X`.
    pub id: &'static str,
    /// Generated Kurigram exception class name.
    pub class_name: &'static str,
    /// Human message template, with at most one `{value}`-style placeholder.
    pub message: &'static str,
    /// Placeholder name in `message`, or `value` when it names none.
    pub value_name: &'static str,
}

/// Parameter embedded in a known RPC error message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RpcParameter {
    /// Numeric parameter, for example the wait in `FLOOD_WAIT_42`.
    Number(i64),
    /// String parameter of the three verification-check errors.
    Text(String),
}

impl fmt::Display for RpcParameter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(value) => write!(f, "{value}"),
            Self::Text(value) => f.write_str(value),
        }
    }
}

/// A Telegram RPC error, known or unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RpcError {
    /// Signed code exactly as received.
    pub raw_code: i32,
    /// Message exactly as received.
    pub raw_message: String,
    /// Known table row, when code and id both matched.
    pub info: Option<&'static RpcErrorInfo>,
    /// Category fallback class name for an unknown id under a known code.
    pub category_class: Option<&'static str>,
    /// Parameter for a known error; always `None` for unknown errors.
    pub parameter: Option<RpcParameter>,
    /// RPC method that caused the error, when the caller supplies it.
    pub rpc_name: Option<String>,
}

const STRING_PARAMETER_PREFIXES: [&str; 3] = [
    "APNS_VERIFY_CHECK_",
    "INTEGRITY_CHECK_CLASSIC_",
    "RECAPTCHA_CHECK_",
];

fn category_class(code: i32) -> Option<&'static str> {
    Some(match code {
        303 => "SeeOther",
        400 => "BadRequest",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "NotFound",
        406 => "NotAcceptable",
        420 => "Flood",
        500 => "InternalServerError",
        503 => "ServiceUnavailable",
        _ => return None,
    })
}

fn split_message(message: &str) -> (String, Option<RpcParameter>) {
    for prefix in STRING_PARAMETER_PREFIXES {
        if let Some(value) = message.strip_prefix(prefix) {
            return (
                format!("{prefix}X"),
                Some(RpcParameter::Text(value.to_owned())),
            );
        }
    }
    let bytes = message.as_bytes();
    let mut first: Option<(usize, usize, i64)> = None;
    let mut id = String::with_capacity(message.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'_' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if first.is_none()
                && let Ok(value) = message[start..end].parse::<i64>()
            {
                first = Some((i, end, value));
            }
            id.push_str("_X");
            i = end;
        } else {
            let ch_len = message[i..].chars().next().map_or(1, char::len_utf8);
            id.push_str(&message[i..i + ch_len]);
            i += ch_len;
        }
    }
    (id, first.map(|(_, _, value)| RpcParameter::Number(value)))
}

impl RpcError {
    /// Build from the wire code and message, as Kurigram's `raise_it` does.
    #[must_use]
    pub fn from_wire(raw_code: i32, raw_message: impl Into<String>) -> Self {
        Self::from_wire_caused_by(raw_code, raw_message, None)
    }

    /// Build from the wire, naming the RPC method that caused it.
    #[must_use]
    pub fn from_wire_caused_by(
        raw_code: i32,
        raw_message: impl Into<String>,
        rpc_name: Option<String>,
    ) -> Self {
        let raw_message = raw_message.into();
        let code = raw_code.unsigned_abs().cast_signed();
        let (id, parameter) = split_message(&raw_message);
        let info = table::TABLE
            .iter()
            .find(|row| row.code == code && row.id == id);
        Self {
            raw_code,
            raw_message,
            info,
            category_class: if info.is_none() {
                category_class(code)
            } else {
                None
            },
            parameter: if info.is_some() { parameter } else { None },
            rpc_name,
        }
    }

    /// Whether neither the code nor the message could be named.
    #[must_use]
    pub const fn is_unknown(&self) -> bool {
        self.info.is_none()
    }

    /// Generated Kurigram class name, category fallback, or `UnknownError`.
    #[must_use]
    pub fn class_name(&self) -> &'static str {
        self.info
            .map(|info| info.class_name)
            .or(self.category_class)
            .unwrap_or("UnknownError")
    }

    /// Wire text with unsigned code: `[420 FLOOD_WAIT_42]`.
    #[must_use]
    pub fn raw_text(&self) -> String {
        format!("[{} {}]", self.raw_code.unsigned_abs(), self.raw_message)
    }

    /// Rendered human description. Unknown errors render their raw text.
    #[must_use]
    pub fn description(&self) -> String {
        let Some(info) = self.info else {
            return self.raw_text();
        };
        let value = self
            .parameter
            .as_ref()
            .map_or_else(|| "None".to_owned(), ToString::to_string);
        info.message
            .replace(&format!("{{{}}}", info.value_name), &value)
    }

    /// Number of known error rows in the generated table.
    #[must_use]
    pub const fn known_count() -> usize {
        table::COUNT
    }
}

impl fmt::Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (code, name) = if let Some(info) = self.info {
            (self.raw_code, info.id)
        } else if self.category_class.is_some() {
            // Kurigram raises the category class, whose NAME is the category.
            let category = table::TABLE
                .iter()
                .find(|row| row.code == self.raw_code.unsigned_abs().cast_signed())
                .map_or("Unknown error", |row| row.category);
            (self.raw_code, category)
        } else {
            (if self.raw_code < 0 { -520 } else { 520 }, "Unknown error")
        };
        write!(f, "Telegram says: [{code} {name}] - {}", self.description())?;
        if let Some(rpc_name) = &self.rpc_name {
            write!(f, " (caused by \"{rpc_name}\")")?;
        }
        Ok(())
    }
}

impl std::error::Error for RpcError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flood_wait_parameter_and_class() {
        let err = RpcError::from_wire_caused_by(
            420,
            "FLOOD_WAIT_42",
            Some("messages.SendMessage".to_owned()),
        );
        assert_eq!(err.class_name(), "FloodWait");
        assert_eq!(err.parameter, Some(RpcParameter::Number(42)));
        assert_eq!(
            err.to_string(),
            "Telegram says: [420 FLOOD_WAIT_X] - Please wait 42 seconds before repeating the action. (caused by \"messages.SendMessage\")"
        );
    }

    #[test]
    fn string_parameter_prefix_is_preserved() {
        let err = RpcError::from_wire(403, "RECAPTCHA_CHECK_signup__abc123");
        assert!(!err.is_unknown());
        assert_eq!(
            err.parameter,
            Some(RpcParameter::Text("signup__abc123".to_owned()))
        );
    }

    #[test]
    fn unknown_id_falls_back_to_category_without_parameter() {
        let err = RpcError::from_wire(400, "SOME_NEW_ERROR_7");
        assert!(err.is_unknown());
        assert_eq!(err.class_name(), "BadRequest");
        assert_eq!(err.parameter, None);
        assert_eq!(err.description(), "[400 SOME_NEW_ERROR_7]");
    }

    #[test]
    fn unknown_code_is_unknown_error_520() {
        let err = RpcError::from_wire(-999, "WHATEVER");
        assert_eq!(err.class_name(), "UnknownError");
        assert!(
            err.to_string()
                .starts_with("Telegram says: [-520 Unknown error]")
        );
    }

    #[test]
    fn table_is_complete_and_class_names_unique() {
        assert_eq!(RpcError::known_count(), 945);
        let mut names: Vec<_> = table::TABLE.iter().map(|row| row.class_name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 945);
    }
}
