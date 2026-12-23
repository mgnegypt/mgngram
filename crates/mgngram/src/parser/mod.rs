//! HTML and Markdown message parsing, mirroring Kurigram's parser.
//!
//! Entity offsets and lengths are UTF-16 code units. Text is returned as
//! ordinary Rust text; surrogate-pair accounting happens internally, the
//! same job Kurigram's `add_surrogates` does in Python.

use std::fmt::Write as _;

use crate::enums::{MessageEntityType, ParseMode};
use crate::types::{MessageEntity, valid_date_time_format};

/// Parsed message text plus its entities (`None` when there are none,
/// matching Kurigram's dict shape).
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedText {
    /// Plain message text.
    pub message: String,
    /// Entities sorted by offset, when any survived.
    pub entities: Option<Vec<MessageEntity>>,
}

fn utf16_len(text: &str) -> i32 {
    i32::try_from(text.encode_utf16().count()).unwrap_or(i32::MAX)
}

/// Byte index in `text` for a UTF-16 offset, clamped to char boundaries.
fn byte_index(text: &str, utf16_offset: i32) -> usize {
    if utf16_offset <= 0 {
        return 0;
    }
    let mut units = 0i32;
    for (index, ch) in text.char_indices() {
        if units >= utf16_offset {
            return index;
        }
        units += i32::try_from(ch.len_utf16()).unwrap_or(1);
    }
    text.len()
}

fn unescape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let Some(end) = tail.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some('\u{00a0}'),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| {
                    entity
                        .strip_prefix('#')
                        .and_then(|dec| dec.parse::<u32>().ok())
                })
                .and_then(char::from_u32),
        };
        if let Some(ch) = decoded {
            out.push(ch);
            rest = &tail[end + 1..];
        } else {
            out.push('&');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(ch),
        }
    }
    out
}

struct OpenTag {
    tag: String,
    entity: MessageEntity,
}

/// Parse Kurigram HTML into text and entities.
///
/// # Errors
/// Returns an error for malformed numeric attributes Kurigram would raise
/// on (`emoji-id`, `unix`, mention id) and invalid date-time formats.
pub fn parse_html(text: &str) -> Result<ParsedText, String> {
    // Kurigram trims whitespace around leading/trailing tags only.
    let text = trim_around_tags(text);
    let mut plain = String::new();
    let mut open: Vec<OpenTag> = Vec::new();
    let mut entities: Vec<MessageEntity> = Vec::new();
    let mut rest = text.as_str();

    while !rest.is_empty() {
        if let Some(stripped) = rest.strip_prefix('<')
            && let Some(end) = stripped.find('>')
        {
            let inside = &stripped[..end];
            if handle_tag(inside, &plain, &mut open, &mut entities)? {
                rest = &stripped[end + 1..];
                continue;
            }
        }
        // Data run up to the next tag-like '<'.
        let first_len = rest.chars().next().map_or(0, char::len_utf8);
        let next = rest[first_len..]
            .find('<')
            .map_or(rest.len(), |pos| pos + first_len);
        let data = unescape_html(&rest[..next]);
        let units = utf16_len(&data);
        for tag in &mut open {
            tag.entity.length += units;
        }
        plain.push_str(&data);
        rest = &rest[next..];
    }

    entities.retain(|entity| entity.length > 0);
    entities.sort_by_key(|entity| entity.offset);
    Ok(ParsedText {
        message: plain,
        entities: if entities.is_empty() {
            None
        } else {
            Some(entities)
        },
    })
}

fn trim_around_tags(text: &str) -> String {
    let mut text = text.to_owned();
    // Leading: whitespace, a tag, whitespace -> the tag.
    let trimmed = text.trim_start();
    if trimmed.starts_with('<')
        && let Some(end) = trimmed.find('>')
    {
        let after = &trimmed[end + 1..];
        text = format!("{}{}", &trimmed[..=end], after.trim_start());
    }
    let trimmed = text.trim_end();
    if trimmed.ends_with('>')
        && let Some(start) = trimmed.rfind('<')
    {
        let before = &trimmed[..start];
        text = format!("{}{}", before.trim_end(), &trimmed[start..]);
    }
    text
}

fn parse_attrs(rest: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let mut rest = rest.trim();
    while !rest.is_empty() {
        let name_end = rest
            .find(|c: char| c.is_whitespace() || c == '=')
            .unwrap_or(rest.len());
        let name = rest[..name_end].to_ascii_lowercase();
        rest = rest[name_end..].trim_start();
        let value = if let Some(after_eq) = rest.strip_prefix('=') {
            let after_eq = after_eq.trim_start();
            if let Some(quote) = after_eq.chars().next().filter(|c| *c == '"' || *c == '\'') {
                let inner = &after_eq[quote.len_utf8()..];
                let end = inner.find(quote).unwrap_or(inner.len());
                rest = inner[end..].trim_start_matches(quote).trim_start();
                unescape_html(&inner[..end])
            } else {
                let end = after_eq.find(char::is_whitespace).unwrap_or(after_eq.len());
                rest = after_eq[end..].trim_start();
                unescape_html(&after_eq[..end])
            }
        } else {
            String::new()
        };
        if !name.is_empty() {
            attrs.push((name, value));
        }
    }
    attrs
}

/// Entity for a recognized opening tag, `None` for an unknown tag name
/// (consumed as markup, producing no entity).
fn tag_entity(
    name: &str,
    attrs: &[(String, String)],
    offset: i32,
) -> Result<Option<MessageEntity>, String> {
    let attr = |key: &str| {
        attrs
            .iter()
            .find(|(attr_name, _)| attr_name == key)
            .map(|(_, value)| value.clone())
    };
    let entity = match name {
        "b" | "strong" => MessageEntity::new(MessageEntityType::Bold, offset, 0),
        "i" | "em" => MessageEntity::new(MessageEntityType::Italic, offset, 0),
        "u" | "ins" => MessageEntity::new(MessageEntityType::Underline, offset, 0),
        "s" | "del" | "strike" => MessageEntity::new(MessageEntityType::Strikethrough, offset, 0),
        "blockquote" => {
            let mut e = MessageEntity::new(MessageEntityType::Blockquote, offset, 0);
            e.expandable = Some(attr("expandable").is_some());
            e
        }
        "code" => MessageEntity::new(MessageEntityType::Code, offset, 0),
        "pre" => {
            let mut e = MessageEntity::new(MessageEntityType::Pre, offset, 0);
            e.language = Some(attr("language").unwrap_or_default());
            e
        }
        "spoiler" | "tg-spoiler" => MessageEntity::new(MessageEntityType::Spoiler, offset, 0),
        "a" => {
            let url = attr("href").unwrap_or_default();
            if let Some(id) = url
                .strip_prefix("tg://user?id=")
                .and_then(|tail| tail.split(|c: char| !c.is_ascii_digit()).next())
                .filter(|digits| !digits.is_empty())
            {
                let mut e = MessageEntity::new(MessageEntityType::TextMention, offset, 0);
                e.user_id = Some(
                    id.parse::<i64>()
                        .map_err(|_| format!("Invalid user id: '{id}'"))?,
                );
                e
            } else if url.starts_with("mailto:") {
                MessageEntity::new(MessageEntityType::Email, offset, 0)
            } else {
                let mut e = MessageEntity::new(MessageEntityType::TextLink, offset, 0);
                e.url = Some(url);
                e
            }
        }
        "emoji" | "tg-emoji" => {
            let id = if name == "tg-emoji" {
                attr("emoji-id")
            } else {
                attr("id")
            }
            .unwrap_or_default();
            let mut e = MessageEntity::new(MessageEntityType::CustomEmoji, offset, 0);
            e.custom_emoji_id = Some(
                id.parse::<i64>()
                    .map_err(|_| format!("Invalid custom emoji id: '{id}'"))?,
            );
            e
        }
        "tg-time" => {
            let unix = attr("unix").unwrap_or_default();
            let format = attr("format").unwrap_or_default();
            if !format.is_empty() && !valid_date_time_format(&format) {
                return Err(format!("Invalid date-time format string: '{format}'"));
            }
            let mut e = MessageEntity::new(MessageEntityType::DateTime, offset, 0);
            e.unix_time = Some(
                unix.parse::<i32>()
                    .map_err(|_| format!("Invalid unix time: '{unix}'"))?,
            );
            e.date_time_format = if format.is_empty() {
                None
            } else {
                Some(format)
            };
            e
        }
        _ => return Ok(None),
    };
    Ok(Some(entity))
}

/// Returns false when `inside` is not a tag Kurigram recognizes as markup
/// at all (so the caller treats it as data), true when consumed.
fn handle_tag(
    inside: &str,
    plain: &str,
    open: &mut Vec<OpenTag>,
    entities: &mut Vec<MessageEntity>,
) -> Result<bool, String> {
    // Text like `1 < 2 and 3 > 4` is data, not markup: a tag name must
    // start immediately after `<` (or `</`) with an ASCII letter.
    if inside.starts_with(char::is_whitespace) {
        return Ok(false);
    }
    let inside = inside.trim();
    if inside.is_empty() || inside.starts_with('!') {
        return Ok(false);
    }
    if let Some(name) = inside.strip_prefix('/') {
        if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return Ok(false);
        }
        let name = name.trim().to_ascii_lowercase();
        if let Some(pos) = open.iter().rposition(|tag| tag.tag == name) {
            let tag = open.remove(pos);
            entities.push(tag.entity);
        }
        return Ok(true);
    }
    if !inside.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return Ok(false);
    }
    let name_end = inside
        .find(|c: char| c.is_whitespace() || c == '/')
        .unwrap_or(inside.len());
    let name = inside[..name_end].to_ascii_lowercase();
    let attrs = parse_attrs(&inside[name_end..]);
    let offset = utf16_len(plain);
    let Some(mut entity) = tag_entity(&name, &attrs, offset)? else {
        return Ok(true);
    };
    entity.offset = offset;
    open.push(OpenTag { tag: name, entity });
    Ok(true)
}

const BOLD: &str = "**";
const ITALIC: &str = "__";
const UNDERLINE: &str = "--";
const STRIKE: &str = "~~";
const SPOILER: &str = "||";
const CODE: &str = "`";
const PRE: &str = "```";

fn flush_quote(lines: &mut [Option<String>], queue: &mut Vec<(usize, String)>, expandable: bool) {
    if queue.is_empty() {
        return;
    }
    let joined = queue
        .iter()
        .map(|(_, line)| line.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let first = queue[0].0;
    lines[first] = Some(format!(
        "<blockquote{}>{joined}</blockquote>",
        if expandable { " expandable" } else { "" }
    ));
    for (index, _) in queue.iter().skip(1) {
        lines[*index] = None;
    }
    queue.clear();
}

fn quote_line(line: &str, strict: bool) -> String {
    if strict {
        escape_html(line)
    } else {
        line.to_owned()
    }
}

fn escape_and_create_quotes(text: &str, strict: bool) -> String {
    let mut lines: Vec<Option<String>> = text.lines().map(|line| Some(line.to_owned())).collect();
    if text.ends_with('\n') {
        lines.push(Some(String::new()));
    }
    let mut escaped: Vec<usize> = Vec::new();
    let mut queue: Vec<(usize, String)> = Vec::new();

    let mut inside_expandable = false;
    for index in 0..lines.len() {
        let Some(line) = lines[index].clone() else {
            continue;
        };
        if line.starts_with("**>") && !inside_expandable {
            let stripped = line
                .strip_prefix("**> ")
                .or_else(|| line.strip_prefix("**>"))
                .unwrap_or(&line);
            // Single-line expandable quote: `**> text||`.
            if let Some(single) = stripped.strip_suffix(SPOILER) {
                queue.push((index, quote_line(single, strict)));
                escaped.push(index);
                flush_quote(&mut lines, &mut queue, true);
                continue;
            }
            queue.push((index, quote_line(stripped, strict)));
            escaped.push(index);
            inside_expandable = true;
            continue;
        }
        if line.ends_with(SPOILER) && inside_expandable {
            let unwrapped = line
                .strip_prefix("> ")
                .or_else(|| line.strip_prefix('>'))
                .unwrap_or(&line);
            let stripped = &unwrapped[..unwrapped.len() - SPOILER.len()];
            queue.push((index, quote_line(stripped, strict)));
            escaped.push(index);
            inside_expandable = false;
            flush_quote(&mut lines, &mut queue, true);
            continue;
        }
        if inside_expandable {
            let stripped = line
                .strip_prefix("> ")
                .or_else(|| line.strip_prefix('>'))
                .unwrap_or(&line);
            queue.push((index, quote_line(stripped, strict)));
            escaped.push(index);
        }
    }
    // An unclosed expandable quote still ends here; flushing it now keeps
    // its queue from leaking into the regular quotes below.
    if inside_expandable {
        flush_quote(&mut lines, &mut queue, true);
    }
    for index in 0..lines.len() {
        let Some(line) = lines[index].clone() else {
            continue;
        };
        if line.starts_with('>') {
            let stripped = line
                .strip_prefix("> ")
                .or_else(|| line.strip_prefix('>'))
                .unwrap_or(&line);
            queue.push((index, quote_line(stripped, strict)));
            escaped.push(index);
        } else if !queue.is_empty() {
            flush_quote(&mut lines, &mut queue, false);
        }
    }
    flush_quote(&mut lines, &mut queue, false);
    if strict {
        for (index, line) in lines.iter_mut().enumerate() {
            if !escaped.contains(&index)
                && let Some(value) = line
            {
                *value = escape_html(value);
            }
        }
    }
    lines.into_iter().flatten().collect::<Vec<_>>().join("\n")
}

/// Attribute values are interpolated into generated HTML. In strict mode
/// the source was already escaped; in non-strict mode escape here so a
/// quote in a URL/language/id cannot break out of the attribute.
fn attr_value(value: &str, strict: bool) -> String {
    if strict {
        value.to_owned()
    } else {
        escape_html(value)
    }
}

fn markdown_pattern() -> &'static regex::Regex {
    static PATTERN: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    PATTERN.get_or_init(|| {
        regex::Regex::new(r"(\x60\x60\x60|\x60|~~|--|__|\*\*|\|\|)|(!?)\[(.+?)\]\((.+?)\)")
            .expect("static markdown pattern")
    })
}

/// Render one Markdown link/emoji/time match as generated HTML, or the
/// literal match when it is inside code/pre or not a known tg:// form.
fn push_link(
    out: &mut String,
    whole: &str,
    bang: &str,
    link_text: Option<&str>,
    url: Option<&str>,
    fixed_width: bool,
    strict: bool,
) {
    let (Some(link_text), Some(url)) = (link_text, url) else {
        out.push_str(whole);
        return;
    };
    if fixed_width {
        out.push_str(whole);
    } else if bang.is_empty() {
        let _ = write!(
            out,
            "<a href=\"{}\">{link_text}</a>",
            attr_value(url, strict)
        );
    } else if let Some(query) = url.strip_prefix("tg://emoji?") {
        let id = query
            .split('&')
            .find_map(|pair| pair.strip_prefix("id="))
            .unwrap_or_default();
        let _ = write!(
            out,
            "<tg-emoji emoji-id=\"{}\">{link_text}</tg-emoji>",
            attr_value(id, strict)
        );
    } else if let Some(query) = url.strip_prefix("tg://time?") {
        let mut unix = "";
        let mut format = "";
        for pair in query.split('&') {
            if let Some(value) = pair.strip_prefix("unix=") {
                unix = value;
            } else if let Some(value) = pair.strip_prefix("format=") {
                format = value;
            }
        }
        if format.is_empty() {
            let _ = write!(
                out,
                "<tg-time unix=\"{}\">{link_text}</tg-time>",
                attr_value(unix, strict)
            );
        } else {
            let _ = write!(
                out,
                "<tg-time unix=\"{}\" format=\"{}\">{link_text}</tg-time>",
                attr_value(unix, strict),
                attr_value(format, strict)
            );
        }
    } else {
        out.push_str(whole);
    }
}

/// Parse Kurigram Markdown into text and entities.
///
/// # Errors
/// Propagates HTML-stage errors for malformed generated markup attributes.
///
/// # Panics
/// Never in practice: the delimiter pattern is a compile-time constant.
pub fn parse_markdown(text: &str, strict: bool) -> Result<ParsedText, String> {
    let original = escape_and_create_quotes(text, strict);
    let pattern = markdown_pattern();

    // Single pass over `original`: match offsets always index the string
    // they came from, so non-ASCII text cannot shift them mid-character
    // and literal delimiters inside code spans stay literal.
    let mut out = String::with_capacity(original.len());
    let mut cursor = 0usize;
    let mut open_delims: Vec<&str> = Vec::new();
    let mut fixed_width: Option<&str> = None;
    for captures in pattern.captures_iter(&original) {
        let whole = captures.get(0).expect("whole match");
        if whole.start() < cursor {
            // Inside a consumed pre-opening line.
            continue;
        }
        out.push_str(&original[cursor..whole.start()]);
        cursor = whole.end();
        let delim = captures.get(1).map(|m| m.as_str());
        let bang = captures.get(2).map_or("", |m| m.as_str());
        let link_text = captures.get(3).map(|m| m.as_str());
        let url = captures.get(4).map(|m| m.as_str());

        if let Some(delim) = delim {
            // Inside code/pre only the same delimiter closes it; every
            // other delimiter is literal text.
            if let Some(fixed) = fixed_width
                && delim != fixed
            {
                out.push_str(delim);
                continue;
            }
            let tag = match delim {
                BOLD => "b",
                ITALIC => "i",
                UNDERLINE => "u",
                STRIKE => "s",
                CODE => "code",
                PRE => "pre",
                SPOILER => "spoiler",
                _ => {
                    out.push_str(delim);
                    continue;
                }
            };
            if let Some(pos) = open_delims.iter().position(|open| *open == delim) {
                open_delims.remove(pos);
                if delim == CODE || delim == PRE {
                    fixed_width = None;
                }
                let _ = write!(out, "</{tag}>");
            } else {
                open_delims.push(delim);
                if delim == CODE || delim == PRE {
                    fixed_width = Some(delim);
                }
                if delim == PRE {
                    // The rest of the opening line is the language.
                    let line_end = original[cursor..]
                        .find('\n')
                        .map_or(original.len(), |pos| cursor + pos);
                    let language = &original[cursor..line_end];
                    let _ = write!(out, "<pre language=\"{}\">", attr_value(language, strict));
                    cursor = line_end;
                    continue;
                }
                let _ = write!(out, "<{tag}>");
            }
            continue;
        }

        push_link(
            &mut out,
            whole.as_str(),
            bang,
            link_text,
            url,
            fixed_width.is_some(),
            strict,
        );
    }
    out.push_str(&original[cursor..]);
    parse_html(&out)
}

/// Parse with a Kurigram parse mode. `Default` is non-strict Markdown.
///
/// # Errors
/// Propagates parser errors.
pub fn parse(text: &str, mode: ParseMode) -> Result<ParsedText, String> {
    let text = text.trim();
    match mode {
        ParseMode::Default => parse_markdown(text, false),
        ParseMode::Markdown => parse_markdown(text, true),
        ParseMode::Html => parse_html(text),
        ParseMode::Disabled => Ok(ParsedText {
            message: text.to_owned(),
            entities: None,
        }),
    }
}

fn entity_tags(entity: &MessageEntity, html: bool) -> Option<(String, String)> {
    use MessageEntityType as T;
    Some(match (entity.entity_type, html) {
        (T::Bold, true) => ("<b>".into(), "</b>".into()),
        (T::Bold, false) => (BOLD.into(), BOLD.into()),
        (T::Italic, true) => ("<i>".into(), "</i>".into()),
        (T::Italic, false) => (ITALIC.into(), ITALIC.into()),
        (T::Underline, true) => ("<u>".into(), "</u>".into()),
        (T::Underline, false) => (UNDERLINE.into(), UNDERLINE.into()),
        (T::Strikethrough, true) => ("<s>".into(), "</s>".into()),
        (T::Strikethrough, false) => (STRIKE.into(), STRIKE.into()),
        (T::Code, true) => ("<code>".into(), "</code>".into()),
        (T::Code, false) => (CODE.into(), CODE.into()),
        (T::Spoiler, true) => ("<spoiler>".into(), "</spoiler>".into()),
        (T::Spoiler, false) => (SPOILER.into(), SPOILER.into()),
        (T::Pre, true) => {
            let language = entity.language.as_deref().unwrap_or_default();
            if language.is_empty() {
                ("<pre>".into(), "</pre>".into())
            } else {
                (
                    format!("<pre language=\"{}\">", escape_html(language)),
                    "</pre>".into(),
                )
            }
        }
        (T::Pre, false) => {
            let language = entity.language.as_deref().unwrap_or_default();
            (format!("{PRE}{language}\n"), format!("\n{PRE}"))
        }
        (T::Blockquote, true) => (
            if entity.expandable == Some(true) {
                "<blockquote expandable>".into()
            } else {
                "<blockquote>".into()
            },
            "</blockquote>".into(),
        ),
        (T::TextLink, true) => (
            format!(
                "<a href=\"{}\">",
                escape_html(entity.url.as_deref().unwrap_or_default())
            ),
            "</a>".into(),
        ),
        (T::TextLink, false) => (
            "[".into(),
            format!("]({})", entity.url.as_deref().unwrap_or_default()),
        ),
        (T::TextMention, true) => (
            format!(
                "<a href=\"tg://user?id={}\">",
                entity.user_id.unwrap_or_default()
            ),
            "</a>".into(),
        ),
        (T::TextMention, false) => (
            "[".into(),
            format!("](tg://user?id={})", entity.user_id.unwrap_or_default()),
        ),
        (T::CustomEmoji, true) => (
            format!(
                "<tg-emoji emoji-id=\"{}\">",
                entity.custom_emoji_id.unwrap_or_default()
            ),
            "</tg-emoji>".into(),
        ),
        (T::CustomEmoji, false) => (
            "![".into(),
            format!(
                "](tg://emoji?id={})",
                entity.custom_emoji_id.unwrap_or_default()
            ),
        ),
        (T::DateTime, true) => {
            let unix = entity.unix_time.unwrap_or_default();
            match entity.date_time_format.as_deref() {
                Some(format) if !format.is_empty() => (
                    format!(
                        "<tg-time unix=\"{unix}\" format=\"{}\">",
                        escape_html(format)
                    ),
                    "</tg-time>".into(),
                ),
                _ => (format!("<tg-time unix=\"{unix}\">"), "</tg-time>".into()),
            }
        }
        (T::DateTime, false) => {
            let unix = entity.unix_time.unwrap_or_default();
            match entity.date_time_format.as_deref() {
                Some(format) if !format.is_empty() => (
                    "![".into(),
                    format!("](tg://time?unix={unix}&format={format})"),
                ),
                _ => ("![".into(), format!("](tg://time?unix={unix})")),
            }
        }
        _ => return None,
    })
}

/// Render entities back to HTML or Markdown, as Kurigram's `unparse` does.
#[must_use]
pub fn unparse(text: &str, entities: &[MessageEntity], html: bool) -> String {
    // (byte index, is_close, span length, insertion order, tag)
    let mut insertions: Vec<(usize, bool, i32, usize, String)> = Vec::new();
    let mut order = 0usize;
    for entity in entities {
        // Server-supplied spans can be negative or overflow; such an
        // entity renders as nothing instead of panicking.
        if entity.length <= 0 {
            continue;
        }
        let end_offset = entity.offset.saturating_add(entity.length);
        if entity.entity_type == MessageEntityType::Blockquote && !html {
            let start = byte_index(text, entity.offset);
            let end = byte_index(text, end_offset);
            if start > end {
                continue;
            }
            let mut line_start = start;
            for line in text[start..end].split('\n') {
                insertions.push((line_start, false, entity.length, order, "> ".to_owned()));
                order += 1;
                line_start += line.len() + 1;
            }
            continue;
        }
        let Some((open, close)) = entity_tags(entity, html) else {
            continue;
        };
        insertions.push((
            byte_index(text, entity.offset),
            false,
            entity.length,
            order,
            open,
        ));
        order += 1;
        insertions.push((
            byte_index(text, end_offset),
            true,
            entity.length,
            order,
            close,
        ));
        order += 1;
    }
    // Output order: by index; at one index closing tags come before
    // opening ones, inner spans (shorter) close first and outer spans
    // (longer) open first, so nested entities never misnest. Identical
    // spans open in entity order and close in reverse.
    insertions.sort_by(|a, b| {
        a.0.cmp(&b.0).then_with(|| match (a.1, b.1) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            (true, true) => a.2.cmp(&b.2).then(b.3.cmp(&a.3)),
            (false, false) => b.2.cmp(&a.2).then(a.3.cmp(&b.3)),
        })
    });
    if html {
        // Escaping changes byte offsets; rebuild by walking the original.
        let mut out = String::with_capacity(text.len());
        let mut cursor = 0;
        for (index, _, _, _, tag) in insertions {
            let index = index.min(text.len());
            if index >= cursor {
                out.push_str(&escape_html(&text[cursor..index]));
                cursor = index;
            }
            out.push_str(&tag);
        }
        out.push_str(&escape_html(&text[cursor..]));
        return out;
    }
    let mut out = text.to_owned();
    // Insert from the end in reverse output order so earlier insertions
    // at one index end up leftmost.
    for (index, _, _, _, tag) in insertions.into_iter().rev() {
        let index = index.min(out.len());
        out.insert_str(index, &tag);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_nested_entities_utf16_offsets() {
        let parsed = parse_html("a <b>bold <i>both</i></b> \u{1f600}<code>x</code>").unwrap();
        assert_eq!(parsed.message, "a bold both \u{1f600}x");
        let entities = parsed.entities.unwrap();
        assert_eq!(entities.len(), 3);
        assert_eq!(entities[0].entity_type, MessageEntityType::Bold);
        assert_eq!((entities[0].offset, entities[0].length), (2, 9));
        assert_eq!(entities[2].entity_type, MessageEntityType::Code);
        // The emoji is two UTF-16 units, so code starts at 14, not 13.
        assert_eq!(entities[2].offset, 14);
    }

    #[test]
    fn html_non_ascii_text_does_not_panic() {
        let parsed = parse_html("\u{645}\u{631}\u{62d}\u{628}\u{627} <b>\u{1f600}</b>").unwrap();
        assert_eq!(
            parsed.message,
            "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{1f600}"
        );
    }

    #[test]
    fn html_links_mentions_and_unclosed_tags() {
        let parsed = parse_html(
            "<a href=\"https://example.com\">site</a> <a href=\"tg://user?id=42\">user</a> <b>open",
        )
        .unwrap();
        let entities = parsed.entities.unwrap();
        assert_eq!(entities.len(), 2);
        assert_eq!(entities[0].url.as_deref(), Some("https://example.com"));
        assert_eq!(entities[1].user_id, Some(42));
    }

    #[test]
    fn markdown_bold_link_and_code() {
        let parsed =
            parse_markdown("**bold** [site](https://example.com) `**raw**`", true).unwrap();
        assert_eq!(parsed.message, "bold site **raw**");
        let entities = parsed.entities.unwrap();
        assert_eq!(entities[0].entity_type, MessageEntityType::Bold);
        assert_eq!(entities[1].entity_type, MessageEntityType::TextLink);
        assert_eq!(entities[2].entity_type, MessageEntityType::Code);
    }

    #[test]
    fn markdown_blockquote() {
        let parsed = parse_markdown("> quoted\n> lines\nplain", true).unwrap();
        assert_eq!(parsed.message, "quoted\nlines\nplain");
        let entities = parsed.entities.unwrap();
        assert_eq!(entities[0].entity_type, MessageEntityType::Blockquote);
        assert_eq!(entities[0].length, 12);
    }

    #[test]
    fn parse_modes_and_unparse() {
        let disabled = parse(" **x** ", ParseMode::Disabled).unwrap();
        assert_eq!(disabled.message, "**x**");
        assert!(disabled.entities.is_none());
        let parsed = parse_html("<b>a &amp; b</b>").unwrap();
        let entities = parsed.entities.unwrap();
        assert_eq!(
            unparse(&parsed.message, &entities, true),
            "<b>a &amp; b</b>"
        );
        assert_eq!(unparse(&parsed.message, &entities, false), "**a & b**");
    }

    #[test]
    fn markdown_non_ascii_multiple_delims_do_not_panic() {
        let text = "**a** \u{1f600} **b** \u{645}\u{631}\u{62d}\u{628}\u{627} **c**";
        let parsed = parse_markdown(text, true).unwrap();
        assert_eq!(
            parsed.message,
            "a \u{1f600} b \u{645}\u{631}\u{62d}\u{628}\u{627} c"
        );
        let entities = parsed.entities.unwrap();
        assert_eq!(entities.len(), 3);
        for entity in &entities {
            assert_eq!(entity.entity_type, MessageEntityType::Bold);
        }
    }

    #[test]
    fn markdown_code_span_delims_and_links_stay_literal() {
        let parsed = parse_markdown("**a** `**` **b** `[x](y)`", true).unwrap();
        assert_eq!(parsed.message, "a ** b [x](y)");
        let entities = parsed.entities.unwrap();
        assert_eq!(entities.len(), 4);
        assert_eq!(entities[1].entity_type, MessageEntityType::Code);
        assert_eq!(entities[3].entity_type, MessageEntityType::Code);
    }

    #[test]
    fn markdown_pre_single_backtick_inside_stays_literal() {
        let parsed = parse_markdown("```rust\nlet x = `y`;\n```", true).unwrap();
        assert!(parsed.message.contains("let x = `y`;"));
        let entities = parsed.entities.unwrap();
        assert_eq!(entities.len(), 1);
        assert_eq!(entities[0].entity_type, MessageEntityType::Pre);
        assert_eq!(entities[0].language.as_deref(), Some("rust"));
    }

    #[test]
    fn unparse_bad_spans_do_not_panic() {
        let entities = vec![
            MessageEntity::new(MessageEntityType::Bold, 0, -1),
            MessageEntity::new(MessageEntityType::Italic, i32::MAX - 1, i32::MAX),
            MessageEntity::new(MessageEntityType::Blockquote, 2, -3),
        ];
        assert!(unparse("hello", &entities, true).contains("hello"));
        assert!(unparse("hello", &entities, false).contains("hello"));
    }

    #[test]
    fn unparse_html_escapes_attribute_values() {
        let mut link = MessageEntity::new(MessageEntityType::TextLink, 0, 5);
        link.url = Some("https://e.com/\" onclick=\"evil".to_owned());
        let rendered = unparse("hello", &[link], true);
        assert!(rendered.contains("&quot;"), "{rendered}");
        assert!(!rendered.contains("\" onclick=\""), "{rendered}");
    }

    #[test]
    fn markdown_non_strict_attribute_injection_stays_a_value() {
        let parsed = parse_markdown("[x](https://e.com/\"onclick=\"evil)", false).unwrap();
        assert_eq!(parsed.message, "x");
        let entities = parsed.entities.unwrap();
        assert_eq!(entities.len(), 1);
        assert_eq!(
            entities[0].url.as_deref(),
            Some("https://e.com/\"onclick=\"evil")
        );
    }

    #[test]
    fn unparse_nested_same_end_is_not_misnested() {
        let entities = vec![
            MessageEntity::new(MessageEntityType::Bold, 0, 9),
            MessageEntity::new(MessageEntityType::Italic, 5, 4),
        ];
        assert_eq!(
            unparse("bold both", &entities, true),
            "<b>bold <i>both</i></b>"
        );
    }

    #[test]
    fn html_non_tag_text_is_preserved() {
        let parsed = parse_html("1 < 2 and 3 > 4").unwrap();
        assert_eq!(parsed.message, "1 < 2 and 3 > 4");
        assert!(parsed.entities.is_none());
    }

    #[test]
    fn markdown_expandable_quote_single_line_and_unclosed() {
        let parsed = parse_markdown("**> quoted||\n> regular", true).unwrap();
        assert_eq!(parsed.message, "quoted\nregular");
        let entities = parsed.entities.unwrap();
        assert_eq!(entities.len(), 2);
        assert_eq!(entities[0].entity_type, MessageEntityType::Blockquote);
        assert_eq!(entities[0].expandable, Some(true));
        assert_eq!(entities[1].expandable, Some(false));

        let unclosed = parse_markdown("**> first\n> second", true).unwrap();
        let entities = unclosed.entities.unwrap();
        assert_eq!(entities[0].expandable, Some(true));
    }
}
