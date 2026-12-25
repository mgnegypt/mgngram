//! Inline mode types, Kurigram's `inline_mode` family at
//! `778ab4d`: [`InlineQuery`], [`ChosenInlineResult`], and
//! [`InlineQueryResult`] with its twenty-two subclasses.
//!
//! The query types parse the raw bot inline updates exactly as
//! Kurigram's `_parse` does: the sender is resolved from the
//! update's users when present (its id stays explicit either way),
//! an absent or empty geo point stays absent, and a peer type
//! Kurigram does not name (including the newer `BotPM`) leaves
//! `chat_type` absent instead of inventing one. The whole raw
//! update is preserved. Bound methods (`answer`) and the regex
//! `matches` field land with the methods and filters phases.
//!
//! The result types are write-side, as in Kurigram: `to_raw`
//! builds the raw `InputBotInlineResult` constructor exactly as
//! each subclass's `write` does, quirks included (an animation is
//! type `gif`, a cached or plain mpeg4 gif writes type `gif` even
//! though its Kurigram type is `mpeg4_gif`, a location result
//! writes neither its thumbnail nor its horizontal accuracy, and a
//! cached photo's title and description have no raw field to land
//! in). A result id left unset is a generated UUID, as Kurigram's
//! base class does. Kurigram has no result `_parse`, and the raw
//! constructors do not name their subclass unambiguously, so a
//! received raw result is preserved whole in
//! [`InlineQueryResult::Other`] instead of being guessed into a
//! subclass. Every subclass also keeps an optional whole raw
//! constructor; when one is set, `to_raw` returns it unchanged.

use crate::enums::{ChatType, ParseMode};
use crate::file_id::FileId;
use crate::types::bot::{pack_inline_message_id, resolve_user};
use crate::types::input_content::parse_text_entities;
use crate::types::{
    InlineKeyboardMarkup, InputMessageContent, Location, MessageEntity, ReplyMarkup, User,
};
use mgngram_tl::generated::types::{
    DocumentAttribute as RawDocumentAttribute, GeoPoint as RawGeoPoint,
    InlineQueryPeerType as RawInlineQueryPeerType,
    InputBotInlineMessage as RawInputBotInlineMessage,
    InputBotInlineResult as RawInputBotInlineResult, InputDocument as RawInputDocument,
    InputGeoPoint as RawInputGeoPoint, InputPhoto as RawInputPhoto,
    InputWebDocument as RawInputWebDocument, MessageEntity as RawMessageEntity,
    ReplyMarkup as RawReplyMarkup, Update as RawUpdate, User as RawUser,
};

/// Kurigram's base class generates `str(uuid4())` when a result id
/// is left unset.
fn generate_result_id() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("OS random source");
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = bytes.iter().fold(String::new(), |mut hex, byte| {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
        hex
    });
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn reply_markup_raw(
    reply_markup: Option<&InlineKeyboardMarkup>,
) -> Result<Option<Box<RawReplyMarkup>>, String> {
    reply_markup
        .map(|markup| markup.to_raw().map(Box::new))
        .transpose()
}

/// Kurigram hands the inline keyboard to the input message
/// content's `write`; here it is wrapped as a reply markup.
fn content_send_message(
    content: &InputMessageContent,
    reply_markup: Option<&InlineKeyboardMarkup>,
) -> Result<Box<RawInputBotInlineMessage>, String> {
    let markup = reply_markup.map(|markup| ReplyMarkup::Inline(markup.clone()));
    content.to_raw(markup.as_ref()).map(Box::new)
}

type ParsedCaption = (String, Option<Vec<Box<RawMessageEntity>>>);

fn parse_caption(
    caption: &str,
    parse_mode: Option<ParseMode>,
    caption_entities: Option<&Vec<MessageEntity>>,
) -> Result<ParsedCaption, String> {
    parse_text_entities(caption, parse_mode, caption_entities)
}

fn media_auto(
    parsed: ParsedCaption,
    invert_media: bool,
    reply_markup: Option<&InlineKeyboardMarkup>,
) -> Result<Box<RawInputBotInlineMessage>, String> {
    let (message, entities) = parsed;
    Ok(Box::new(
        RawInputBotInlineMessage::InputBotInlineMessageMediaAuto {
            invert_media,
            message,
            entities,
            reply_markup: reply_markup_raw(reply_markup)?,
        },
    ))
}

/// Send message for subclasses whose Kurigram `write` parses the
/// caption before choosing between the input message content and
/// the automatic media message.
fn send_message_parsed(
    content: Option<&InputMessageContent>,
    reply_markup: Option<&InlineKeyboardMarkup>,
    parsed: ParsedCaption,
    invert_media: bool,
) -> Result<Box<RawInputBotInlineMessage>, String> {
    match content {
        Some(content) => content_send_message(content, reply_markup),
        None => media_auto(parsed, invert_media, reply_markup),
    }
}

/// Send message for subclasses whose Kurigram `write` parses the
/// caption only when no input message content was given.
fn send_message_lazy_caption(
    content: Option<&InputMessageContent>,
    reply_markup: Option<&InlineKeyboardMarkup>,
    caption: &str,
    parse_mode: Option<ParseMode>,
    caption_entities: Option<&Vec<MessageEntity>>,
    invert_media: bool,
) -> Result<Box<RawInputBotInlineMessage>, String> {
    match content {
        Some(content) => content_send_message(content, reply_markup),
        None => media_auto(
            parse_caption(caption, parse_mode, caption_entities)?,
            invert_media,
            reply_markup,
        ),
    }
}

fn web_document(
    url: &str,
    mime_type: &str,
    attributes: Vec<RawDocumentAttribute>,
) -> RawInputWebDocument {
    RawInputWebDocument::InputWebDocument {
        url: url.to_owned(),
        size: 0,
        mime_type: mime_type.to_owned(),
        attributes: attributes.into_iter().map(Box::new).collect(),
    }
}

fn image_size(w: i32, h: i32) -> RawDocumentAttribute {
    RawDocumentAttribute::DocumentAttributeImageSize { w, h }
}

fn video_attribute(w: i32, h: i32, duration: i32) -> RawDocumentAttribute {
    RawDocumentAttribute::DocumentAttributeVideo {
        round_message: false,
        supports_streaming: false,
        nosound: false,
        duration: f64::from(duration),
        w,
        h,
        preload_prefix_size: None,
        video_start_ts: None,
        video_codec: None,
    }
}

fn audio_attribute(
    duration: i32,
    title: Option<String>,
    performer: Option<String>,
) -> RawDocumentAttribute {
    RawDocumentAttribute::DocumentAttributeAudio {
        voice: false,
        duration,
        title,
        performer,
        waveform: None,
    }
}

/// Kurigram decodes a cached file id and copies media id, access
/// hash, and file reference without checking the file type. A
/// missing media id or access hash is a named error here instead
/// of an invented zero.
fn input_document(file_id: &str, field: &str) -> Result<Box<RawInputDocument>, String> {
    let decoded = FileId::decode(file_id).map_err(|error| format!("invalid {field}: {error}"))?;
    Ok(Box::new(RawInputDocument::InputDocument {
        id: decoded
            .media_id
            .ok_or_else(|| format!("{field} has no media id"))?,
        access_hash: decoded
            .access_hash
            .ok_or_else(|| format!("{field} has no access hash"))?,
        file_reference: decoded.file_reference,
    }))
}

fn input_photo(file_id: &str, field: &str) -> Result<Box<RawInputPhoto>, String> {
    let decoded = FileId::decode(file_id).map_err(|error| format!("invalid {field}: {error}"))?;
    Ok(Box::new(RawInputPhoto::InputPhoto {
        id: decoded
            .media_id
            .ok_or_else(|| format!("{field} has no media id"))?,
        access_hash: decoded
            .access_hash
            .ok_or_else(|| format!("{field} has no access hash"))?,
        file_reference: decoded.file_reference,
    }))
}

#[allow(clippy::too_many_arguments)] // One argument per raw field.
fn inline_result(
    id: &str,
    result_type: &str,
    title: Option<String>,
    description: Option<String>,
    url: Option<String>,
    thumb: Option<RawInputWebDocument>,
    content: Option<RawInputWebDocument>,
    send_message: Box<RawInputBotInlineMessage>,
) -> RawInputBotInlineResult {
    RawInputBotInlineResult::InputBotInlineResult {
        id: id.to_owned(),
        r#type: result_type.to_owned(),
        title,
        description,
        url,
        thumb: thumb.map(Box::new),
        content: content.map(Box::new),
        send_message,
    }
}

fn document_result(
    id: &str,
    result_type: &str,
    title: Option<String>,
    description: Option<String>,
    document: Box<RawInputDocument>,
    send_message: Box<RawInputBotInlineMessage>,
) -> RawInputBotInlineResult {
    RawInputBotInlineResult::InputBotInlineResultDocument {
        id: id.to_owned(),
        r#type: result_type.to_owned(),
        title,
        description,
        document,
        send_message,
    }
}

fn present_str(value: Option<&str>) -> Option<&str> {
    value.filter(|text| !text.is_empty())
}

fn location_from_geo(geo: Option<&RawGeoPoint>) -> Option<Location> {
    geo.and_then(Location::from_geo)
}

/// An incoming inline query, Kurigram's `InlineQuery`. When the
/// user sends an empty query, the bot could return some default
/// or trending results.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQuery {
    /// Unique identifier for this query, as text as Kurigram
    /// exposes it.
    pub id: String,
    /// Sender, resolved from the update's users when present.
    pub from_user: Option<User>,
    /// Sender id, present before resolution.
    pub from_user_id: i64,
    /// Text of the query (up to 512 characters).
    pub query: String,
    /// Offset of the results to be returned, controlled by the
    /// bot.
    pub offset: String,
    /// Type of the chat the inline query was sent from. Absent
    /// when the update carries no peer type, or a peer type
    /// Kurigram does not name.
    pub chat_type: Option<ChatType>,
    /// Sender location, only for bots that request user location.
    /// An absent or empty geo point stays absent.
    pub location: Option<Location>,
    /// Whole raw update as received.
    pub raw: Option<Box<RawUpdate>>,
}

impl InlineQuery {
    /// Parse a bot inline query update, Kurigram's
    /// `InlineQuery._parse`. Any other update yields `None`.
    #[must_use]
    pub fn from_raw(raw: &RawUpdate, users: &[Box<RawUser>]) -> Option<Self> {
        let RawUpdate::UpdateBotInlineQuery {
            query_id,
            user_id,
            query,
            geo,
            peer_type,
            offset,
        } = raw
        else {
            return None;
        };
        let chat_type = match peer_type.as_deref() {
            Some(RawInlineQueryPeerType::InlineQueryPeerTypeSameBotPM) => Some(ChatType::Bot),
            Some(RawInlineQueryPeerType::InlineQueryPeerTypePM) => Some(ChatType::Private),
            Some(RawInlineQueryPeerType::InlineQueryPeerTypeChat) => Some(ChatType::Group),
            Some(RawInlineQueryPeerType::InlineQueryPeerTypeMegagroup) => {
                Some(ChatType::Supergroup)
            }
            Some(RawInlineQueryPeerType::InlineQueryPeerTypeBroadcast) => Some(ChatType::Channel),
            // Absent, or BotPM, which Kurigram's _parse does not
            // name: chat_type stays absent.
            _ => None,
        };
        Some(Self {
            id: query_id.to_string(),
            from_user: resolve_user(users, *user_id),
            from_user_id: *user_id,
            query: query.clone(),
            offset: offset.clone(),
            chat_type,
            location: location_from_geo(geo.as_deref()),
            raw: Some(Box::new(raw.clone())),
        })
    }
}

/// A result chosen by the user and sent to their chat partner,
/// Kurigram's `ChosenInlineResult`. Receiving these updates needs
/// inline feedback enabled with `BotFather`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChosenInlineResult {
    /// Unique identifier for the result that was chosen.
    pub result_id: String,
    /// The user that chose the result, resolved from the update's
    /// users when present.
    pub from_user: Option<User>,
    /// Sender id, present before resolution.
    pub from_user_id: i64,
    /// The query that was used to obtain the result.
    pub query: String,
    /// Sender location, only for bots that require user location.
    /// An absent or empty geo point stays absent.
    pub location: Option<Location>,
    /// Identifier of the sent inline message, packed as Kurigram
    /// packs it. Available only if there is an inline keyboard
    /// attached to the message.
    pub inline_message_id: Option<String>,
    /// Whole raw update as received.
    pub raw: Option<Box<RawUpdate>>,
}

impl ChosenInlineResult {
    /// Parse a bot inline send update, Kurigram's
    /// `ChosenInlineResult._parse`. Any other update yields
    /// `None`.
    #[must_use]
    pub fn from_raw(raw: &RawUpdate, users: &[Box<RawUser>]) -> Option<Self> {
        let RawUpdate::UpdateBotInlineSend {
            user_id,
            query,
            geo,
            id,
            msg_id,
        } = raw
        else {
            return None;
        };
        Some(Self {
            result_id: id.clone(),
            from_user: resolve_user(users, *user_id),
            from_user_id: *user_id,
            query: query.clone(),
            location: location_from_geo(geo.as_deref()),
            inline_message_id: msg_id.as_deref().map(pack_inline_message_id),
            raw: Some(Box::new(raw.clone())),
        })
    }
}

/// A link to an animated GIF file, Kurigram's
/// `InlineQueryResultAnimation`. Its Kurigram type is `gif`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultAnimation {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid URL for the GIF file. File size must not exceed
    /// 1MB.
    pub animation_url: String,
    /// Width of the GIF.
    pub animation_width: i32,
    /// Height of the GIF.
    pub animation_height: i32,
    /// Duration of the GIF in seconds.
    pub animation_duration: i32,
    /// URL of the static (JPEG or GIF) or animated (MPEG4)
    /// thumbnail for the result. Absent, the animation itself is
    /// the thumbnail, as Kurigram writes it.
    pub thumb_url: Option<String>,
    /// MIME type of the thumbnail, `image/jpeg` or `image/gif`.
    pub thumb_mime_type: String,
    /// Title for the result.
    pub title: Option<String>,
    /// Short description of the result.
    pub description: Option<String>,
    /// Caption of the GIF to be sent, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the GIF.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultAnimation {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            animation_url: String::new(),
            animation_width: 0,
            animation_height: 0,
            animation_duration: 0,
            thumb_url: None,
            thumb_mime_type: "image/jpeg".to_owned(),
            title: None,
            description: None,
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultAnimation {
    #[must_use]
    pub fn new(animation_url: String) -> Self {
        Self {
            animation_url,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "gif"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it.
    ///
    /// # Errors
    /// Propagates caption parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let animation = web_document(
            &self.animation_url,
            "image/gif",
            vec![video_attribute(
                self.animation_width,
                self.animation_height,
                self.animation_duration,
            )],
        );
        let thumb = match &self.thumb_url {
            Some(thumb_url) => web_document(thumb_url, &self.thumb_mime_type, Vec::new()),
            None => animation.clone(),
        };
        let parsed = parse_caption(
            &self.caption,
            self.parse_mode,
            self.caption_entities.as_ref(),
        )?;
        Ok(inline_result(
            &self.id,
            Self::result_type(),
            self.title.clone(),
            self.description.clone(),
            None,
            Some(thumb),
            Some(animation),
            send_message_parsed(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                parsed,
                false,
            )?,
        ))
    }
}

/// A link to an article or web page, Kurigram's
/// `InlineQueryResultArticle`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultArticle {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// Title of the result.
    pub title: String,
    /// Content of the message to be sent.
    pub input_message_content: Box<InputMessageContent>,
    /// URL of the result.
    pub url: Option<String>,
    /// Short description of the result.
    pub description: Option<String>,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// URL of the thumbnail for the result.
    pub thumb_url: Option<String>,
    /// Thumbnail width.
    pub thumb_width: i32,
    /// Thumbnail height.
    pub thumb_height: i32,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl InlineQueryResultArticle {
    #[must_use]
    pub fn new(title: String, input_message_content: InputMessageContent) -> Self {
        Self {
            id: generate_result_id(),
            title,
            input_message_content: Box::new(input_message_content),
            url: None,
            description: None,
            reply_markup: None,
            thumb_url: None,
            thumb_width: 0,
            thumb_height: 0,
            raw: None,
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "article"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it.
    ///
    /// # Errors
    /// Propagates content and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let thumb = self.thumb_url.as_ref().map(|thumb_url| {
            web_document(
                thumb_url,
                "image/jpeg",
                vec![image_size(self.thumb_width, self.thumb_height)],
            )
        });
        Ok(inline_result(
            &self.id,
            Self::result_type(),
            Some(self.title.clone()),
            self.description.clone(),
            self.url.clone(),
            thumb,
            None,
            content_send_message(&self.input_message_content, self.reply_markup.as_ref())?,
        ))
    }
}

/// A link to an MP3 audio file, Kurigram's
/// `InlineQueryResultAudio`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultAudio {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid URL for the audio file.
    pub audio_url: String,
    /// Title.
    pub title: String,
    /// Performer.
    pub performer: String,
    /// Audio duration in seconds.
    pub audio_duration: i32,
    /// Caption, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the audio.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultAudio {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            audio_url: String::new(),
            title: String::new(),
            performer: String::new(),
            audio_duration: 0,
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultAudio {
    #[must_use]
    pub fn new(audio_url: String, title: String) -> Self {
        Self {
            audio_url,
            title,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "audio"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it:
    /// the performer is written even when empty.
    ///
    /// # Errors
    /// Propagates caption parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let audio = web_document(
            &self.audio_url,
            "audio/mpeg",
            vec![audio_attribute(
                self.audio_duration,
                Some(self.title.clone()),
                Some(self.performer.clone()),
            )],
        );
        let parsed = parse_caption(
            &self.caption,
            self.parse_mode,
            self.caption_entities.as_ref(),
        )?;
        Ok(inline_result(
            &self.id,
            Self::result_type(),
            Some(self.title.clone()),
            None,
            None,
            None,
            Some(audio),
            send_message_parsed(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                parsed,
                false,
            )?,
        ))
    }
}

/// A link to an animated GIF file stored on the Telegram
/// servers, Kurigram's `InlineQueryResultCachedAnimation`. Its
/// Kurigram type is `gif`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultCachedAnimation {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid file identifier for the GIF file.
    pub animation_file_id: String,
    /// Title for the result.
    pub title: Option<String>,
    /// Caption of the GIF to be sent, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the GIF.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultCachedAnimation {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            animation_file_id: String::new(),
            title: None,
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultCachedAnimation {
    #[must_use]
    pub fn new(animation_file_id: String) -> Self {
        Self {
            animation_file_id,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "gif"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it.
    ///
    /// # Errors
    /// A named error for an undecodable file id, plus caption
    /// parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let parsed = parse_caption(
            &self.caption,
            self.parse_mode,
            self.caption_entities.as_ref(),
        )?;
        Ok(document_result(
            &self.id,
            Self::result_type(),
            self.title.clone(),
            None,
            input_document(&self.animation_file_id, "animation_file_id")?,
            send_message_parsed(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                parsed,
                false,
            )?,
        ))
    }
}

/// A link to an MP3 audio file stored on the Telegram servers,
/// Kurigram's `InlineQueryResultCachedAudio`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultCachedAudio {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid file identifier for the audio file.
    pub audio_file_id: String,
    /// Caption, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the audio.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultCachedAudio {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            audio_file_id: String::new(),
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultCachedAudio {
    #[must_use]
    pub fn new(audio_file_id: String) -> Self {
        Self {
            audio_file_id,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "audio"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it.
    ///
    /// # Errors
    /// A named error for an undecodable file id, plus caption
    /// parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let parsed = parse_caption(
            &self.caption,
            self.parse_mode,
            self.caption_entities.as_ref(),
        )?;
        Ok(document_result(
            &self.id,
            Self::result_type(),
            None,
            None,
            input_document(&self.audio_file_id, "audio_file_id")?,
            send_message_parsed(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                parsed,
                false,
            )?,
        ))
    }
}

/// A link to a file stored on the Telegram servers, Kurigram's
/// `InlineQueryResultCachedDocument`. Its Kurigram type is
/// `file`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultCachedDocument {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid file identifier for the file.
    pub document_file_id: String,
    /// Title for the result.
    pub title: String,
    /// Short description of the result.
    pub description: Option<String>,
    /// Caption of the document to be sent, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the document.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultCachedDocument {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            document_file_id: String::new(),
            title: String::new(),
            description: None,
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultCachedDocument {
    #[must_use]
    pub fn new(document_file_id: String, title: String) -> Self {
        Self {
            document_file_id,
            title,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "file"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it.
    ///
    /// # Errors
    /// A named error for an undecodable file id, plus caption
    /// parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let parsed = parse_caption(
            &self.caption,
            self.parse_mode,
            self.caption_entities.as_ref(),
        )?;
        Ok(document_result(
            &self.id,
            Self::result_type(),
            Some(self.title.clone()),
            self.description.clone(),
            input_document(&self.document_file_id, "document_file_id")?,
            send_message_parsed(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                parsed,
                false,
            )?,
        ))
    }
}

/// A link to an animated GIF file stored on the Telegram
/// servers, Kurigram's `InlineQueryResultCachedGif`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultCachedGif {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid file identifier for the GIF file.
    pub gif_file_id: String,
    /// Title for the result.
    pub title: Option<String>,
    /// Caption of the GIF to be sent, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Pass true if the caption must be shown above the message
    /// media.
    pub show_caption_above_media: bool,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the GIF.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultCachedGif {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            gif_file_id: String::new(),
            title: None,
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            show_caption_above_media: false,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultCachedGif {
    #[must_use]
    pub fn new(gif_file_id: String) -> Self {
        Self {
            gif_file_id,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "gif"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it.
    ///
    /// # Errors
    /// A named error for an undecodable file id, plus caption
    /// parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        Ok(document_result(
            &self.id,
            Self::result_type(),
            self.title.clone(),
            None,
            input_document(&self.gif_file_id, "gif_file_id")?,
            send_message_lazy_caption(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                &self.caption,
                self.parse_mode,
                self.caption_entities.as_ref(),
                self.show_caption_above_media,
            )?,
        ))
    }
}

/// A link to a video animation (H.264/MPEG-4 AVC video without
/// sound) stored on the Telegram servers, Kurigram's
/// `InlineQueryResultCachedMpeg4Gif`. Its Kurigram type is
/// `mpeg4_gif`, but its `write` emits type `gif`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultCachedMpeg4Gif {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid file identifier for the MPEG4 file.
    pub mpeg4_file_id: String,
    /// Title for the result.
    pub title: Option<String>,
    /// Caption of the MPEG4 file to be sent, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Pass true if the caption must be shown above the message
    /// media.
    pub show_caption_above_media: bool,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the MPEG4
    /// file.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultCachedMpeg4Gif {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            mpeg4_file_id: String::new(),
            title: None,
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            show_caption_above_media: false,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultCachedMpeg4Gif {
    #[must_use]
    pub fn new(mpeg4_file_id: String) -> Self {
        Self {
            mpeg4_file_id,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result. The raw constructor
    /// writes `gif`, exactly as Kurigram's `write` does.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "mpeg4_gif"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it,
    /// type `gif` included.
    ///
    /// # Errors
    /// A named error for an undecodable file id, plus caption
    /// parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        Ok(document_result(
            &self.id,
            "gif",
            self.title.clone(),
            None,
            input_document(&self.mpeg4_file_id, "mpeg4_file_id")?,
            send_message_lazy_caption(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                &self.caption,
                self.parse_mode,
                self.caption_entities.as_ref(),
                self.show_caption_above_media,
            )?,
        ))
    }
}

/// A link to a photo stored on the Telegram servers, Kurigram's
/// `InlineQueryResultCachedPhoto`. The raw photo constructor has
/// no title or description field, so Kurigram's `write` does not
/// send them; the fields stay explicit here.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultCachedPhoto {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid file identifier of the photo.
    pub photo_file_id: String,
    /// Title for the result.
    pub title: Option<String>,
    /// Short description of the result.
    pub description: Option<String>,
    /// Caption of the photo to be sent, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the photo.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultCachedPhoto {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            photo_file_id: String::new(),
            title: None,
            description: None,
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultCachedPhoto {
    #[must_use]
    pub fn new(photo_file_id: String) -> Self {
        Self {
            photo_file_id,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "photo"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it.
    ///
    /// # Errors
    /// A named error for an undecodable file id, plus caption
    /// parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let parsed = parse_caption(
            &self.caption,
            self.parse_mode,
            self.caption_entities.as_ref(),
        )?;
        Ok(RawInputBotInlineResult::InputBotInlineResultPhoto {
            id: self.id.clone(),
            r#type: Self::result_type().to_owned(),
            photo: input_photo(&self.photo_file_id, "photo_file_id")?,
            send_message: send_message_parsed(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                parsed,
                false,
            )?,
        })
    }
}

/// A link to a sticker stored on the Telegram servers,
/// Kurigram's `InlineQueryResultCachedSticker`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultCachedSticker {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid file identifier of the sticker.
    pub sticker_file_id: String,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the sticker.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultCachedSticker {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            sticker_file_id: String::new(),
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultCachedSticker {
    #[must_use]
    pub fn new(sticker_file_id: String) -> Self {
        Self {
            sticker_file_id,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "sticker"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it:
    /// the automatic message carries an empty text and no
    /// entities.
    ///
    /// # Errors
    /// A named error for an undecodable file id, plus content and
    /// reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let send_message = match self.input_message_content.as_deref() {
            Some(content) => content_send_message(content, self.reply_markup.as_ref())?,
            None => Box::new(RawInputBotInlineMessage::InputBotInlineMessageMediaAuto {
                invert_media: false,
                message: String::new(),
                entities: None,
                reply_markup: reply_markup_raw(self.reply_markup.as_ref())?,
            }),
        };
        Ok(document_result(
            &self.id,
            Self::result_type(),
            None,
            None,
            input_document(&self.sticker_file_id, "sticker_file_id")?,
            send_message,
        ))
    }
}

/// A link to a video file stored on the Telegram servers,
/// Kurigram's `InlineQueryResultCachedVideo`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultCachedVideo {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid file identifier for the video file.
    pub video_file_id: String,
    /// Title for the result.
    pub title: String,
    /// Short description of the result.
    pub description: Option<String>,
    /// Caption of the video to be sent, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the video.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultCachedVideo {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            video_file_id: String::new(),
            title: String::new(),
            description: None,
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultCachedVideo {
    #[must_use]
    pub fn new(video_file_id: String, title: String) -> Self {
        Self {
            video_file_id,
            title,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "video"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it.
    ///
    /// # Errors
    /// A named error for an undecodable file id, plus caption
    /// parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let parsed = parse_caption(
            &self.caption,
            self.parse_mode,
            self.caption_entities.as_ref(),
        )?;
        Ok(document_result(
            &self.id,
            Self::result_type(),
            Some(self.title.clone()),
            self.description.clone(),
            input_document(&self.video_file_id, "video_file_id")?,
            send_message_parsed(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                parsed,
                false,
            )?,
        ))
    }
}

/// A link to a voice message stored on the Telegram servers,
/// Kurigram's `InlineQueryResultCachedVoice`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultCachedVoice {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid file identifier for the voice message.
    pub voice_file_id: String,
    /// Title of the voice message.
    pub title: Option<String>,
    /// Caption, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the voice
    /// message.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultCachedVoice {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            voice_file_id: String::new(),
            title: None,
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultCachedVoice {
    #[must_use]
    pub fn new(voice_file_id: String) -> Self {
        Self {
            voice_file_id,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "voice"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it.
    ///
    /// # Errors
    /// A named error for an undecodable file id, plus caption
    /// parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let parsed = parse_caption(
            &self.caption,
            self.parse_mode,
            self.caption_entities.as_ref(),
        )?;
        Ok(document_result(
            &self.id,
            Self::result_type(),
            self.title.clone(),
            None,
            input_document(&self.voice_file_id, "voice_file_id")?,
            send_message_parsed(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                parsed,
                false,
            )?,
        ))
    }
}

/// A contact with a phone number, Kurigram's
/// `InlineQueryResultContact`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultContact {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// Contact's phone number.
    pub phone_number: String,
    /// Contact's first name.
    pub first_name: String,
    /// Contact's last name.
    pub last_name: String,
    /// Additional data about the contact in the form of a vCard.
    pub vcard: String,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the contact.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// URL of the thumbnail for the result.
    pub thumb_url: Option<String>,
    /// Thumbnail width.
    pub thumb_width: i32,
    /// Thumbnail height.
    pub thumb_height: i32,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultContact {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            phone_number: String::new(),
            first_name: String::new(),
            last_name: String::new(),
            vcard: String::new(),
            reply_markup: None,
            input_message_content: None,
            thumb_url: None,
            thumb_width: 0,
            thumb_height: 0,
            raw: None,
        }
    }
}

impl InlineQueryResultContact {
    #[must_use]
    pub fn new(phone_number: String, first_name: String) -> Self {
        Self {
            phone_number,
            first_name,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "contact"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it:
    /// the title is the first name and the thumbnail MIME type is
    /// `image/jpg`.
    ///
    /// # Errors
    /// Propagates content and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let send_message = match self.input_message_content.as_deref() {
            Some(content) => content_send_message(content, self.reply_markup.as_ref())?,
            None => Box::new(
                RawInputBotInlineMessage::InputBotInlineMessageMediaContact {
                    phone_number: self.phone_number.clone(),
                    first_name: self.first_name.clone(),
                    last_name: self.last_name.clone(),
                    vcard: self.vcard.clone(),
                    reply_markup: reply_markup_raw(self.reply_markup.as_ref())?,
                },
            ),
        };
        let thumb = self.thumb_url.as_ref().map(|thumb_url| {
            web_document(
                thumb_url,
                "image/jpg",
                vec![image_size(self.thumb_width, self.thumb_height)],
            )
        });
        Ok(inline_result(
            &self.id,
            Self::result_type(),
            Some(self.first_name.clone()),
            None,
            None,
            thumb,
            None,
            send_message,
        ))
    }
}

/// A link to a file, Kurigram's `InlineQueryResultDocument`. Its
/// Kurigram type is `file`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultDocument {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid URL for the file.
    pub document_url: String,
    /// Title for the result.
    pub title: String,
    /// MIME type of the content of the file, either
    /// `application/pdf` or `application/zip`.
    pub mime_type: String,
    /// Caption of the document to be sent, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Short description of the result, written even when empty.
    pub description: String,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the document.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// URL of the thumbnail for the result.
    pub thumb_url: Option<String>,
    /// Thumbnail width.
    pub thumb_width: i32,
    /// Thumbnail height.
    pub thumb_height: i32,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultDocument {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            document_url: String::new(),
            title: String::new(),
            mime_type: "application/zip".to_owned(),
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            description: String::new(),
            reply_markup: None,
            input_message_content: None,
            thumb_url: None,
            thumb_width: 0,
            thumb_height: 0,
            raw: None,
        }
    }
}

impl InlineQueryResultDocument {
    #[must_use]
    pub fn new(document_url: String, title: String) -> Self {
        Self {
            document_url,
            title,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "file"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it.
    ///
    /// # Errors
    /// Propagates caption parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let document = web_document(&self.document_url, &self.mime_type, Vec::new());
        let thumb = self.thumb_url.as_ref().map(|thumb_url| {
            web_document(
                thumb_url,
                "image/jpeg",
                vec![image_size(self.thumb_width, self.thumb_height)],
            )
        });
        let parsed = parse_caption(
            &self.caption,
            self.parse_mode,
            self.caption_entities.as_ref(),
        )?;
        Ok(inline_result(
            &self.id,
            Self::result_type(),
            Some(self.title.clone()),
            Some(self.description.clone()),
            None,
            thumb,
            Some(document),
            send_message_parsed(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                parsed,
                false,
            )?,
        ))
    }
}

/// A game, Kurigram's `InlineQueryResultGame`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultGame {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// Short name of the game.
    pub game_short_name: String,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultGame {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            game_short_name: String::new(),
            reply_markup: None,
            raw: None,
        }
    }
}

impl InlineQueryResultGame {
    #[must_use]
    pub fn new(game_short_name: String) -> Self {
        Self {
            game_short_name,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "game"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it.
    ///
    /// # Errors
    /// Propagates reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        Ok(RawInputBotInlineResult::InputBotInlineResultGame {
            id: self.id.clone(),
            short_name: self.game_short_name.clone(),
            send_message: Box::new(RawInputBotInlineMessage::InputBotInlineMessageGame {
                reply_markup: reply_markup_raw(self.reply_markup.as_ref())?,
            }),
        })
    }
}

/// A link to an animated GIF file, Kurigram's
/// `InlineQueryResultGif`. The GIF duration is kept explicit;
/// Kurigram's `write` does not send it.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultGif {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid URL for the GIF file. File size must not exceed
    /// 1MB.
    pub gif_url: String,
    /// URL of the static (JPEG or GIF) or animated (MPEG4)
    /// thumbnail for the result.
    pub thumbnail_url: String,
    /// Width of the GIF.
    pub gif_width: i32,
    /// Height of the GIF.
    pub gif_height: i32,
    /// Duration of the GIF in seconds.
    pub gif_duration: i32,
    /// MIME type of the thumbnail, `image/jpeg`, `image/gif`, or
    /// `video/mp4`.
    pub thumbnail_mime_type: String,
    /// Title for the result.
    pub title: Option<String>,
    /// Caption of the GIF file to be sent, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Pass true if the caption must be shown above the message
    /// media.
    pub show_caption_above_media: bool,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the GIF.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultGif {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            gif_url: String::new(),
            thumbnail_url: String::new(),
            gif_width: 0,
            gif_height: 0,
            gif_duration: 0,
            thumbnail_mime_type: "image/jpeg".to_owned(),
            title: None,
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            show_caption_above_media: false,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultGif {
    #[must_use]
    pub fn new(gif_url: String, thumbnail_url: String) -> Self {
        Self {
            gif_url,
            thumbnail_url,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "gif"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it:
    /// the image-size attribute is written only when both width
    /// and height are positive.
    ///
    /// # Errors
    /// Propagates caption parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let attributes = if self.gif_width > 0 && self.gif_height > 0 {
            vec![image_size(self.gif_width, self.gif_height)]
        } else {
            Vec::new()
        };
        Ok(inline_result(
            &self.id,
            Self::result_type(),
            self.title.clone(),
            None,
            None,
            Some(web_document(
                &self.thumbnail_url,
                &self.thumbnail_mime_type,
                Vec::new(),
            )),
            Some(web_document(&self.gif_url, "image/gif", attributes)),
            send_message_lazy_caption(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                &self.caption,
                self.parse_mode,
                self.caption_entities.as_ref(),
                self.show_caption_above_media,
            )?,
        ))
    }
}

/// A location on a map, Kurigram's `InlineQueryResultLocation`.
/// The thumbnail and horizontal accuracy fields stay explicit;
/// Kurigram's `write` sends neither.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultLocation {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// Location title.
    pub title: String,
    /// Location latitude in degrees.
    pub latitude: f64,
    /// Location longitude in degrees.
    pub longitude: f64,
    /// The radius of uncertainty for the location, measured in
    /// meters; 0-1500.
    pub horizontal_accuracy: Option<f64>,
    /// Period in seconds during which the location can be
    /// updated, 60-86400.
    pub live_period: Option<i32>,
    /// For live locations, a direction in which the user is
    /// moving, in degrees.
    pub heading: Option<i32>,
    /// For live locations, a maximum distance for proximity
    /// alerts about approaching another chat member, in meters.
    pub proximity_alert_radius: Option<i32>,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the location.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// URL of the thumbnail for the result.
    pub thumb_url: Option<String>,
    /// Thumbnail width.
    pub thumb_width: i32,
    /// Thumbnail height.
    pub thumb_height: i32,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultLocation {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            title: String::new(),
            latitude: 0.0,
            longitude: 0.0,
            horizontal_accuracy: None,
            live_period: None,
            heading: None,
            proximity_alert_radius: None,
            reply_markup: None,
            input_message_content: None,
            thumb_url: None,
            thumb_width: 0,
            thumb_height: 0,
            raw: None,
        }
    }
}

impl InlineQueryResultLocation {
    #[must_use]
    pub fn new(title: String, latitude: f64, longitude: f64) -> Self {
        Self {
            title,
            latitude,
            longitude,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "location"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it:
    /// no thumbnail and no accuracy radius are written.
    ///
    /// # Errors
    /// Propagates content and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let send_message = match self.input_message_content.as_deref() {
            Some(content) => content_send_message(content, self.reply_markup.as_ref())?,
            None => Box::new(RawInputBotInlineMessage::InputBotInlineMessageMediaGeo {
                geo_point: Box::new(RawInputGeoPoint::InputGeoPoint {
                    lat: self.latitude,
                    long: self.longitude,
                    accuracy_radius: None,
                }),
                heading: self.heading,
                period: self.live_period,
                proximity_notification_radius: self.proximity_alert_radius,
                reply_markup: reply_markup_raw(self.reply_markup.as_ref())?,
            }),
        };
        Ok(inline_result(
            &self.id,
            Self::result_type(),
            Some(self.title.clone()),
            None,
            None,
            None,
            None,
            send_message,
        ))
    }
}

/// A link to a video animation (H.264/MPEG-4 AVC video without
/// sound), Kurigram's `InlineQueryResultMpeg4Gif`. Its Kurigram
/// type is `mpeg4_gif`, but its `write` emits type `gif`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultMpeg4Gif {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid URL for the MPEG4 file. File size must not exceed
    /// 1MB.
    pub mpeg4_url: String,
    /// URL of the static (JPEG or GIF) or animated (MPEG4)
    /// thumbnail for the result.
    pub thumbnail_url: String,
    /// Video width.
    pub mpeg4_width: i32,
    /// Video height.
    pub mpeg4_height: i32,
    /// Video duration in seconds.
    pub mpeg4_duration: i32,
    /// MIME type of the thumbnail, `image/jpeg`, `image/gif`, or
    /// `video/mp4`.
    pub thumbnail_mime_type: String,
    /// Title for the result.
    pub title: Option<String>,
    /// Caption of the MPEG4 file to be sent, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Pass true if the caption must be shown above the message
    /// media.
    pub show_caption_above_media: bool,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the MPEG4
    /// file.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultMpeg4Gif {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            mpeg4_url: String::new(),
            thumbnail_url: String::new(),
            mpeg4_width: 0,
            mpeg4_height: 0,
            mpeg4_duration: 0,
            thumbnail_mime_type: "image/jpeg".to_owned(),
            title: None,
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            show_caption_above_media: false,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultMpeg4Gif {
    #[must_use]
    pub fn new(mpeg4_url: String, thumbnail_url: String) -> Self {
        Self {
            mpeg4_url,
            thumbnail_url,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result. The raw constructor
    /// writes `gif`, exactly as Kurigram's `write` does.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "mpeg4_gif"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it,
    /// type `gif` included: the video attribute is written only
    /// when both width and height are positive.
    ///
    /// # Errors
    /// Propagates caption parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let attributes = if self.mpeg4_width > 0 && self.mpeg4_height > 0 {
            vec![video_attribute(
                self.mpeg4_width,
                self.mpeg4_height,
                self.mpeg4_duration,
            )]
        } else {
            Vec::new()
        };
        Ok(inline_result(
            &self.id,
            "gif",
            self.title.clone(),
            None,
            None,
            Some(web_document(
                &self.thumbnail_url,
                &self.thumbnail_mime_type,
                Vec::new(),
            )),
            Some(web_document(&self.mpeg4_url, "video/mp4", attributes)),
            send_message_lazy_caption(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                &self.caption,
                self.parse_mode,
                self.caption_entities.as_ref(),
                self.show_caption_above_media,
            )?,
        ))
    }
}

/// A link to a photo, Kurigram's `InlineQueryResultPhoto`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultPhoto {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid URL of the photo. Photo must be in JPEG format.
    /// Photo size must not exceed 5MB.
    pub photo_url: String,
    /// URL of the thumbnail for the photo. Absent, the photo
    /// itself is the thumbnail, as Kurigram writes it.
    pub thumb_url: Option<String>,
    /// Width of the photo.
    pub photo_width: i32,
    /// Height of the photo.
    pub photo_height: i32,
    /// Title for the result.
    pub title: Option<String>,
    /// Short description of the result.
    pub description: Option<String>,
    /// Caption of the photo to be sent, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the photo.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultPhoto {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            photo_url: String::new(),
            thumb_url: None,
            photo_width: 0,
            photo_height: 0,
            title: None,
            description: None,
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultPhoto {
    #[must_use]
    pub fn new(photo_url: String) -> Self {
        Self {
            photo_url,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "photo"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it.
    ///
    /// # Errors
    /// Propagates caption parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let photo = web_document(
            &self.photo_url,
            "image/jpeg",
            vec![image_size(self.photo_width, self.photo_height)],
        );
        let thumb = match &self.thumb_url {
            Some(thumb_url) => web_document(thumb_url, "image/jpeg", Vec::new()),
            None => photo.clone(),
        };
        let parsed = parse_caption(
            &self.caption,
            self.parse_mode,
            self.caption_entities.as_ref(),
        )?;
        Ok(inline_result(
            &self.id,
            Self::result_type(),
            self.title.clone(),
            self.description.clone(),
            None,
            Some(thumb),
            Some(photo),
            send_message_parsed(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                parsed,
                false,
            )?,
        ))
    }
}

/// A venue, Kurigram's `InlineQueryResultVenue`. The thumbnail
/// fields stay explicit; Kurigram's `write` does not send them.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultVenue {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// Title of the venue.
    pub title: String,
    /// Address of the venue.
    pub address: String,
    /// Location latitude in degrees.
    pub latitude: f64,
    /// Location longitude in degrees.
    pub longitude: f64,
    /// Foursquare identifier of the venue, if known.
    pub foursquare_id: Option<String>,
    /// Foursquare type of the venue, if known.
    pub foursquare_type: Option<String>,
    /// Google Places identifier of the venue, if known.
    pub google_place_id: Option<String>,
    /// Google Places type of the venue, if known.
    pub google_place_type: Option<String>,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the venue.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// URL of the thumbnail for the result.
    pub thumb_url: Option<String>,
    /// Thumbnail width.
    pub thumb_width: i32,
    /// Thumbnail height.
    pub thumb_height: i32,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultVenue {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            title: String::new(),
            address: String::new(),
            latitude: 0.0,
            longitude: 0.0,
            foursquare_id: None,
            foursquare_type: None,
            google_place_id: None,
            google_place_type: None,
            reply_markup: None,
            input_message_content: None,
            thumb_url: None,
            thumb_width: 0,
            thumb_height: 0,
            raw: None,
        }
    }
}

impl InlineQueryResultVenue {
    #[must_use]
    pub fn new(title: String, address: String, latitude: f64, longitude: f64) -> Self {
        Self {
            title,
            address,
            latitude,
            longitude,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "venue"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it:
    /// Foursquare wins over Google, empty strings fall through,
    /// and no thumbnail is written.
    ///
    /// # Errors
    /// Propagates content and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let provider = if present_str(self.foursquare_id.as_deref()).is_some()
            || present_str(self.foursquare_type.as_deref()).is_some()
        {
            "foursquare"
        } else if present_str(self.google_place_id.as_deref()).is_some()
            || present_str(self.google_place_type.as_deref()).is_some()
        {
            "google"
        } else {
            ""
        };
        let venue_id = present_str(self.foursquare_id.as_deref())
            .or_else(|| present_str(self.google_place_id.as_deref()))
            .unwrap_or_default();
        let venue_type = present_str(self.foursquare_type.as_deref())
            .or_else(|| present_str(self.google_place_type.as_deref()))
            .unwrap_or_default();
        let send_message = match self.input_message_content.as_deref() {
            Some(content) => content_send_message(content, self.reply_markup.as_ref())?,
            None => Box::new(RawInputBotInlineMessage::InputBotInlineMessageMediaVenue {
                geo_point: Box::new(RawInputGeoPoint::InputGeoPoint {
                    lat: self.latitude,
                    long: self.longitude,
                    accuracy_radius: None,
                }),
                title: self.title.clone(),
                address: self.address.clone(),
                provider: provider.to_owned(),
                venue_id: venue_id.to_owned(),
                venue_type: venue_type.to_owned(),
                reply_markup: reply_markup_raw(self.reply_markup.as_ref())?,
            }),
        };
        Ok(inline_result(
            &self.id,
            Self::result_type(),
            Some(self.title.clone()),
            None,
            None,
            None,
            None,
            send_message,
        ))
    }
}

/// A link to a page containing an embedded video player or a
/// video file, Kurigram's `InlineQueryResultVideo`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultVideo {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid URL for the embedded video player or video file.
    pub video_url: String,
    /// URL of the thumbnail (JPEG only) for the video.
    pub thumb_url: String,
    /// Title for the result.
    pub title: String,
    /// MIME type of the content of the video URL, `text/html` or
    /// `video/mp4`.
    pub mime_type: String,
    /// Video width.
    pub video_width: i32,
    /// Video height.
    pub video_height: i32,
    /// Video duration in seconds.
    pub video_duration: i32,
    /// Short description of the result.
    pub description: Option<String>,
    /// Caption of the video to be sent, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the video.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultVideo {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            video_url: String::new(),
            thumb_url: String::new(),
            title: String::new(),
            mime_type: "video/mp4".to_owned(),
            video_width: 0,
            video_height: 0,
            video_duration: 0,
            description: None,
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultVideo {
    #[must_use]
    pub fn new(video_url: String, thumb_url: String, title: String) -> Self {
        Self {
            video_url,
            thumb_url,
            title,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "video"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it.
    ///
    /// # Errors
    /// Propagates caption parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let video = web_document(
            &self.video_url,
            &self.mime_type,
            vec![video_attribute(
                self.video_width,
                self.video_height,
                self.video_duration,
            )],
        );
        let thumb = web_document(&self.thumb_url, "image/jpeg", Vec::new());
        let parsed = parse_caption(
            &self.caption,
            self.parse_mode,
            self.caption_entities.as_ref(),
        )?;
        Ok(inline_result(
            &self.id,
            Self::result_type(),
            Some(self.title.clone()),
            self.description.clone(),
            None,
            Some(thumb),
            Some(video),
            send_message_parsed(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                parsed,
                false,
            )?,
        ))
    }
}

/// A link to a voice recording in an .OGG container encoded with
/// OPUS, Kurigram's `InlineQueryResultVoice`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineQueryResultVoice {
    /// Unique identifier for this result, generated when unset.
    pub id: String,
    /// A valid URL for the voice recording.
    pub voice_url: String,
    /// Recording title.
    pub title: String,
    /// Recording duration in seconds.
    pub voice_duration: i32,
    /// Caption, 0-1024 characters.
    pub caption: String,
    /// Mode for parsing entities in the caption.
    pub parse_mode: Option<ParseMode>,
    /// Special entities that appear in the caption.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Inline keyboard attached to the message.
    pub reply_markup: Option<InlineKeyboardMarkup>,
    /// Content of the message to be sent instead of the voice
    /// recording.
    pub input_message_content: Option<Box<InputMessageContent>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineResult>>,
}

impl Default for InlineQueryResultVoice {
    fn default() -> Self {
        Self {
            id: generate_result_id(),
            voice_url: String::new(),
            title: String::new(),
            voice_duration: 0,
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            reply_markup: None,
            input_message_content: None,
            raw: None,
        }
    }
}

impl InlineQueryResultVoice {
    #[must_use]
    pub fn new(voice_url: String, title: String) -> Self {
        Self {
            voice_url,
            title,
            ..Self::default()
        }
    }

    /// Kurigram's `type` for this result.
    #[must_use]
    pub const fn result_type() -> &'static str {
        "voice"
    }

    /// Raw constructor, exactly as Kurigram's `write` builds it:
    /// the audio attribute carries the title and no performer.
    ///
    /// # Errors
    /// Propagates caption parsing and reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let audio = web_document(
            &self.voice_url,
            "audio/mpeg",
            vec![audio_attribute(
                self.voice_duration,
                Some(self.title.clone()),
                None,
            )],
        );
        let parsed = parse_caption(
            &self.caption,
            self.parse_mode,
            self.caption_entities.as_ref(),
        )?;
        Ok(inline_result(
            &self.id,
            Self::result_type(),
            Some(self.title.clone()),
            None,
            None,
            None,
            Some(audio),
            send_message_parsed(
                self.input_message_content.as_deref(),
                self.reply_markup.as_ref(),
                parsed,
                false,
            )?,
        ))
    }
}

/// One result of an inline query, Kurigram's `InlineQueryResult`
/// base. A received raw result is preserved whole in `Other`:
/// Kurigram has no result parser and the raw constructors do not
/// name their subclass unambiguously.
#[derive(Debug, Clone, PartialEq)]
pub enum InlineQueryResult {
    Animation(InlineQueryResultAnimation),
    Article(InlineQueryResultArticle),
    Audio(InlineQueryResultAudio),
    CachedAnimation(InlineQueryResultCachedAnimation),
    CachedAudio(InlineQueryResultCachedAudio),
    CachedDocument(InlineQueryResultCachedDocument),
    CachedGif(InlineQueryResultCachedGif),
    CachedMpeg4Gif(InlineQueryResultCachedMpeg4Gif),
    CachedPhoto(InlineQueryResultCachedPhoto),
    CachedSticker(InlineQueryResultCachedSticker),
    CachedVideo(InlineQueryResultCachedVideo),
    CachedVoice(InlineQueryResultCachedVoice),
    Contact(InlineQueryResultContact),
    Document(InlineQueryResultDocument),
    Game(InlineQueryResultGame),
    Gif(InlineQueryResultGif),
    Location(InlineQueryResultLocation),
    Mpeg4Gif(InlineQueryResultMpeg4Gif),
    Photo(InlineQueryResultPhoto),
    Venue(InlineQueryResultVenue),
    Video(InlineQueryResultVideo),
    Voice(InlineQueryResultVoice),
    /// Whole raw constructor as received.
    Other(Box<RawInputBotInlineResult>),
}

macro_rules! result_dispatch {
    ($self:expr, $result:ident => $body:expr) => {
        match $self {
            Self::Animation($result) => $body,
            Self::Article($result) => $body,
            Self::Audio($result) => $body,
            Self::CachedAnimation($result) => $body,
            Self::CachedAudio($result) => $body,
            Self::CachedDocument($result) => $body,
            Self::CachedGif($result) => $body,
            Self::CachedMpeg4Gif($result) => $body,
            Self::CachedPhoto($result) => $body,
            Self::CachedSticker($result) => $body,
            Self::CachedVideo($result) => $body,
            Self::CachedVoice($result) => $body,
            Self::Contact($result) => $body,
            Self::Document($result) => $body,
            Self::Game($result) => $body,
            Self::Gif($result) => $body,
            Self::Location($result) => $body,
            Self::Mpeg4Gif($result) => $body,
            Self::Photo($result) => $body,
            Self::Venue($result) => $body,
            Self::Video($result) => $body,
            Self::Voice($result) => $body,
            Self::Other(raw) => return_other(raw),
        }
    };
}

impl InlineQueryResult {
    /// Preserve a received raw result whole. No subclass is
    /// guessed from the constructor or its type string.
    #[must_use]
    pub fn from_raw(raw: RawInputBotInlineResult) -> Self {
        Self::Other(Box::new(raw))
    }

    /// Unique identifier for this result.
    #[must_use]
    pub fn id(&self) -> &str {
        fn return_other(raw: &RawInputBotInlineResult) -> &str {
            match raw {
                RawInputBotInlineResult::InputBotInlineResult { id, .. }
                | RawInputBotInlineResult::InputBotInlineResultPhoto { id, .. }
                | RawInputBotInlineResult::InputBotInlineResultDocument { id, .. }
                | RawInputBotInlineResult::InputBotInlineResultGame { id, .. } => id,
            }
        }
        result_dispatch!(self, result => &result.id)
    }

    /// Kurigram's `type` for this result. A preserved raw game
    /// result reports `game`, its Kurigram type, since the raw
    /// game constructor carries no type field.
    #[must_use]
    pub fn result_type(&self) -> &str {
        fn return_other(raw: &RawInputBotInlineResult) -> &str {
            match raw {
                RawInputBotInlineResult::InputBotInlineResult { r#type, .. }
                | RawInputBotInlineResult::InputBotInlineResultPhoto { r#type, .. }
                | RawInputBotInlineResult::InputBotInlineResultDocument { r#type, .. } => r#type,
                RawInputBotInlineResult::InputBotInlineResultGame { .. } => "game",
            }
        }
        result_dispatch!(self, result => result_type_of(result))
    }

    /// Raw constructor, exactly as the subclass's Kurigram
    /// `write` builds it. A preserved raw result returns whole.
    ///
    /// # Errors
    /// Propagates file-id, caption parsing, content, and
    /// reply-markup errors.
    pub fn to_raw(&self) -> Result<RawInputBotInlineResult, String> {
        #[allow(clippy::unnecessary_wraps)] // Matches the subclass to_raw shape.
        fn return_other(raw: &RawInputBotInlineResult) -> Result<RawInputBotInlineResult, String> {
            Ok(raw.clone())
        }
        result_dispatch!(self, result => result.to_raw())
    }
}

/// The Kurigram `type` of a subclass result, by its own
/// `result_type`.
trait ResultType {
    fn result_type() -> &'static str;
}

fn result_type_of<T: ResultType>(_result: &T) -> &'static str {
    T::result_type()
}

macro_rules! result_type_impl {
    ($($name:ident),+ $(,)?) => {
        $(
            impl ResultType for $name {
                fn result_type() -> &'static str {
                    Self::result_type()
                }
            }
        )+
    };
}

result_type_impl!(
    InlineQueryResultAnimation,
    InlineQueryResultArticle,
    InlineQueryResultAudio,
    InlineQueryResultCachedAnimation,
    InlineQueryResultCachedAudio,
    InlineQueryResultCachedDocument,
    InlineQueryResultCachedGif,
    InlineQueryResultCachedMpeg4Gif,
    InlineQueryResultCachedPhoto,
    InlineQueryResultCachedSticker,
    InlineQueryResultCachedVideo,
    InlineQueryResultCachedVoice,
    InlineQueryResultContact,
    InlineQueryResultDocument,
    InlineQueryResultGame,
    InlineQueryResultGif,
    InlineQueryResultLocation,
    InlineQueryResultMpeg4Gif,
    InlineQueryResultPhoto,
    InlineQueryResultVenue,
    InlineQueryResultVideo,
    InlineQueryResultVoice,
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_id::FileType;
    use crate::types::{InlineKeyboardButton, InputTextMessageContent};
    use mgngram_tl::generated::types::InputBotInlineMessageID as RawInputBotInlineMessageID;

    fn file_id(file_type: FileType) -> String {
        let mut file_id = FileId::new(file_type, 2);
        file_id.media_id = Some(1001);
        file_id.access_hash = Some(2002);
        file_id.file_reference = vec![1, 2, 3];
        file_id.encode().unwrap()
    }

    fn document_file_id() -> String {
        file_id(FileType::Document)
    }

    fn photo_file_id() -> String {
        let mut file_id = FileId::new(FileType::Photo, 2);
        file_id.media_id = Some(1001);
        file_id.access_hash = Some(2002);
        file_id.file_reference = vec![1, 2, 3];
        file_id.volume_id = Some(777);
        file_id.local_id = Some(888);
        file_id.thumbnail_source = Some(crate::file_id::ThumbnailSource::Legacy);
        file_id.secret = Some(999);
        file_id.encode().unwrap()
    }

    fn raw_user(id: i64) -> Box<RawUser> {
        Box::new(RawUser::User {
            self_: false,
            contact: false,
            mutual_contact: false,
            deleted: false,
            bot: false,
            bot_chat_history: false,
            bot_nochats: false,
            verified: false,
            restricted: false,
            min: false,
            bot_inline_geo: false,
            support: false,
            scam: false,
            apply_min_photo: false,
            fake: false,
            bot_attach_menu: false,
            premium: false,
            attach_menu_enabled: false,
            bot_can_edit: false,
            close_friend: false,
            stories_hidden: false,
            stories_unavailable: false,
            contact_require_premium: false,
            bot_business: false,
            bot_has_main_app: false,
            bot_forum_view: false,
            bot_forum_can_manage_topics: false,
            bot_can_manage_bots: false,
            bot_guestchat: false,
            bot_guard: false,
            bot_forum_sidebar: false,
            id,
            access_hash: Some(42),
            first_name: Some("Mahmoud".to_owned()),
            last_name: None,
            username: None,
            phone: None,
            photo: None,
            status: None,
            bot_info_version: None,
            restriction_reason: None,
            bot_inline_placeholder: None,
            lang_code: None,
            emoji_status: None,
            usernames: None,
            stories_max_id: None,
            color: None,
            profile_color: None,
            bot_active_users: None,
            bot_verification_icon: None,
            send_paid_messages_stars: None,
            linked_community_id: None,
        })
    }

    fn geo_point() -> RawGeoPoint {
        RawGeoPoint::GeoPoint {
            long: 31.25,
            lat: 30.05,
            access_hash: 99,
            accuracy_radius: Some(15),
        }
    }

    #[allow(clippy::type_complexity)]
    fn result_fields(
        raw: &RawInputBotInlineResult,
    ) -> (
        &str,
        &str,
        Option<&str>,
        Option<&str>,
        Option<&str>,
        Option<&RawInputWebDocument>,
        Option<&RawInputWebDocument>,
        &RawInputBotInlineMessage,
    ) {
        let RawInputBotInlineResult::InputBotInlineResult {
            id,
            r#type,
            title,
            description,
            url,
            thumb,
            content,
            send_message,
        } = raw
        else {
            panic!("inline result constructor expected");
        };
        (
            id,
            r#type,
            title.as_deref(),
            description.as_deref(),
            url.as_deref(),
            thumb.as_deref(),
            content.as_deref(),
            send_message,
        )
    }

    fn document_fields(
        raw: &RawInputBotInlineResult,
    ) -> (
        &str,
        &str,
        Option<&str>,
        Option<&str>,
        &RawInputDocument,
        &RawInputBotInlineMessage,
    ) {
        let RawInputBotInlineResult::InputBotInlineResultDocument {
            id,
            r#type,
            title,
            description,
            document,
            send_message,
        } = raw
        else {
            panic!("document result constructor expected");
        };
        (
            id,
            r#type,
            title.as_deref(),
            description.as_deref(),
            document,
            send_message,
        )
    }

    fn web_document_fields(
        raw: &RawInputWebDocument,
    ) -> (&str, i32, &str, &[Box<RawDocumentAttribute>]) {
        let RawInputWebDocument::InputWebDocument {
            url,
            size,
            mime_type,
            attributes,
        } = raw;
        (url, *size, mime_type, attributes)
    }

    fn media_auto_fields(raw: &RawInputBotInlineMessage) -> (bool, &str, Option<usize>, bool) {
        let RawInputBotInlineMessage::InputBotInlineMessageMediaAuto {
            invert_media,
            message,
            entities,
            reply_markup,
        } = raw
        else {
            panic!("media auto constructor expected");
        };
        (
            *invert_media,
            message,
            entities.as_ref().map(Vec::len),
            reply_markup.is_some(),
        )
    }

    fn assert_document(raw: &RawInputDocument) {
        assert_eq!(
            raw,
            &RawInputDocument::InputDocument {
                id: 1001,
                access_hash: 2002,
                file_reference: vec![1, 2, 3],
            }
        );
    }

    #[test]
    fn inline_query_parses_peer_types_geo_and_sender() {
        let cases = [
            (
                Some(RawInlineQueryPeerType::InlineQueryPeerTypeSameBotPM),
                Some(ChatType::Bot),
            ),
            (
                Some(RawInlineQueryPeerType::InlineQueryPeerTypePM),
                Some(ChatType::Private),
            ),
            (
                Some(RawInlineQueryPeerType::InlineQueryPeerTypeChat),
                Some(ChatType::Group),
            ),
            (
                Some(RawInlineQueryPeerType::InlineQueryPeerTypeMegagroup),
                Some(ChatType::Supergroup),
            ),
            (
                Some(RawInlineQueryPeerType::InlineQueryPeerTypeBroadcast),
                Some(ChatType::Channel),
            ),
            (Some(RawInlineQueryPeerType::InlineQueryPeerTypeBotPM), None),
            (None, None),
        ];
        for (peer_type, expected) in cases {
            let raw = RawUpdate::UpdateBotInlineQuery {
                query_id: 12345,
                user_id: 777,
                query: "cats".to_owned(),
                geo: Some(Box::new(geo_point())),
                peer_type: peer_type.map(Box::new),
                offset: "10".to_owned(),
            };
            let parsed = InlineQuery::from_raw(&raw, &[raw_user(777)]).unwrap();
            assert_eq!(parsed.id, "12345");
            assert_eq!(parsed.from_user_id, 777);
            assert_eq!(parsed.from_user.unwrap().id, 777);
            assert_eq!(parsed.query, "cats");
            assert_eq!(parsed.offset, "10");
            assert_eq!(parsed.chat_type, expected);
            let location = parsed.location.unwrap();
            assert_eq!(location.latitude, Some(30.05));
            assert_eq!(location.longitude, Some(31.25));
            assert_eq!(location.accuracy_radius, Some(15));
            assert_eq!(parsed.raw.as_deref(), Some(&raw));
        }

        // Empty and absent geo stay absent, an unresolved sender
        // stays absent with its id explicit, and other updates do
        // not parse.
        for geo in [None, Some(Box::new(RawGeoPoint::GeoPointEmpty))] {
            let raw = RawUpdate::UpdateBotInlineQuery {
                query_id: 1,
                user_id: 404,
                query: String::new(),
                geo,
                peer_type: None,
                offset: String::new(),
            };
            let parsed = InlineQuery::from_raw(&raw, &[]).unwrap();
            assert_eq!(parsed.location, None);
            assert_eq!(parsed.from_user, None);
            assert_eq!(parsed.from_user_id, 404);
        }
        assert_eq!(
            InlineQuery::from_raw(
                &RawUpdate::UpdateBotInlineSend {
                    user_id: 1,
                    query: String::new(),
                    geo: None,
                    id: "x".to_owned(),
                    msg_id: None,
                },
                &[]
            ),
            None
        );
    }

    #[test]
    fn chosen_inline_result_parses_and_packs_message_id() {
        let msg_id = RawInputBotInlineMessageID::InputBotInlineMessageID {
            dc_id: 2,
            id: 555,
            access_hash: 666,
        };
        let raw = RawUpdate::UpdateBotInlineSend {
            user_id: 777,
            query: "cats".to_owned(),
            geo: Some(Box::new(geo_point())),
            id: "result-1".to_owned(),
            msg_id: Some(Box::new(msg_id.clone())),
        };
        let parsed = ChosenInlineResult::from_raw(&raw, &[raw_user(777)]).unwrap();
        assert_eq!(parsed.result_id, "result-1");
        assert_eq!(parsed.from_user.unwrap().id, 777);
        assert_eq!(parsed.query, "cats");
        assert_eq!(parsed.location.unwrap().latitude, Some(30.05));
        assert_eq!(
            parsed.inline_message_id.as_deref(),
            Some(pack_inline_message_id(&msg_id).as_str())
        );
        assert_eq!(parsed.raw.as_deref(), Some(&raw));

        let bare = RawUpdate::UpdateBotInlineSend {
            user_id: 404,
            query: String::new(),
            geo: Some(Box::new(RawGeoPoint::GeoPointEmpty)),
            id: "result-2".to_owned(),
            msg_id: None,
        };
        let parsed = ChosenInlineResult::from_raw(&bare, &[]).unwrap();
        assert_eq!(parsed.location, None);
        assert_eq!(parsed.inline_message_id, None);
        assert_eq!(parsed.from_user, None);
        assert_eq!(parsed.from_user_id, 404);
    }

    #[test]
    fn generated_result_id_is_a_uuid4() {
        let first = InlineQueryResultGame::default();
        let second = InlineQueryResultGame::default();
        assert_ne!(first.id, second.id);
        let parts: Vec<&str> = first.id.split('-').collect();
        assert_eq!(
            parts.iter().map(|part| part.len()).collect::<Vec<_>>(),
            vec![8, 4, 4, 4, 12]
        );
        assert!(parts[2].starts_with('4'));
        assert!(matches!(
            parts[3].chars().next(),
            Some('8' | '9' | 'a' | 'b')
        ));
    }

    #[test]
    fn animation_write_is_gif_with_thumb_fallback() {
        let mut result = InlineQueryResultAnimation::new("https://example.com/a.gif".to_owned());
        result.id = "anim".to_owned();
        result.animation_width = 320;
        result.animation_height = 240;
        result.animation_duration = 3;
        result.title = Some("Title".to_owned());
        result.description = Some("Desc".to_owned());
        result.caption = "**cap**".to_owned();
        let raw = result.to_raw().unwrap();
        let (id, result_type, title, description, url, thumb, content, send) = result_fields(&raw);
        assert_eq!(id, "anim");
        assert_eq!(result_type, "gif");
        assert_eq!(title, Some("Title"));
        assert_eq!(description, Some("Desc"));
        assert_eq!(url, None);
        assert_eq!(thumb, content);
        let (content_url, size, mime, attributes) = web_document_fields(content.unwrap());
        assert_eq!(content_url, "https://example.com/a.gif");
        assert_eq!(size, 0);
        assert_eq!(mime, "image/gif");
        assert_eq!(attributes, &[Box::new(video_attribute(320, 240, 3))]);
        assert_eq!(media_auto_fields(send), (false, "cap", Some(1), false));

        result.thumb_url = Some("https://example.com/t.jpg".to_owned());
        result.thumb_mime_type = "image/gif".to_owned();
        let raw = result.to_raw().unwrap();
        let (_, _, _, _, _, thumb, content, _) = result_fields(&raw);
        assert_ne!(thumb, content);
        let (thumb_url, _, thumb_mime, thumb_attributes) = web_document_fields(thumb.unwrap());
        assert_eq!(thumb_url, "https://example.com/t.jpg");
        assert_eq!(thumb_mime, "image/gif");
        assert_eq!(thumb_attributes.len(), 0);
    }

    #[test]
    fn article_write_carries_content_url_and_thumb() {
        let mut result = InlineQueryResultArticle::new(
            "Title".to_owned(),
            InputMessageContent::Text(InputTextMessageContent::new("hello".to_owned())),
        );
        result.id = "art".to_owned();
        result.url = Some("https://example.com".to_owned());
        result.description = Some("Desc".to_owned());
        let raw = result.to_raw().unwrap();
        let (id, result_type, title, description, url, thumb, content, send) = result_fields(&raw);
        assert_eq!(id, "art");
        assert_eq!(result_type, "article");
        assert_eq!(title, Some("Title"));
        assert_eq!(description, Some("Desc"));
        assert_eq!(url, Some("https://example.com"));
        assert_eq!(thumb, None);
        assert_eq!(content, None);
        assert!(matches!(
            send,
            RawInputBotInlineMessage::InputBotInlineMessageText { message, .. }
                if message == "hello"
        ));

        result.thumb_url = Some("https://example.com/t.jpg".to_owned());
        result.thumb_width = 100;
        result.thumb_height = 50;
        let raw = result.to_raw().unwrap();
        let (_, _, _, _, _, thumb, _, _) = result_fields(&raw);
        let (_, _, mime, attributes) = web_document_fields(thumb.unwrap());
        assert_eq!(mime, "image/jpeg");
        assert_eq!(attributes, &[Box::new(image_size(100, 50))]);
    }

    #[test]
    fn audio_write_keeps_empty_performer() {
        let mut result =
            InlineQueryResultAudio::new("https://example.com/a.mp3".to_owned(), "Song".to_owned());
        result.id = "aud".to_owned();
        result.audio_duration = 180;
        let raw = result.to_raw().unwrap();
        let (id, result_type, title, description, _, thumb, content, send) = result_fields(&raw);
        assert_eq!(id, "aud");
        assert_eq!(result_type, "audio");
        assert_eq!(title, Some("Song"));
        assert_eq!(description, None);
        assert_eq!(thumb, None);
        let (_, _, mime, attributes) = web_document_fields(content.unwrap());
        assert_eq!(mime, "audio/mpeg");
        assert_eq!(
            attributes,
            &[Box::new(audio_attribute(
                180,
                Some("Song".to_owned()),
                Some(String::new())
            ))]
        );
        assert_eq!(media_auto_fields(send), (false, "", None, false));
    }

    #[test]
    fn cached_animation_audio_document_writes() {
        let mut animation = InlineQueryResultCachedAnimation::new(document_file_id());
        animation.id = "ca".to_owned();
        animation.title = Some("Title".to_owned());
        animation.caption = "cap".to_owned();
        let raw = animation.to_raw().unwrap();
        let (id, result_type, title, description, document, send) = document_fields(&raw);
        assert_eq!(id, "ca");
        assert_eq!(result_type, "gif");
        assert_eq!(title, Some("Title"));
        assert_eq!(description, None);
        assert_document(document);
        assert_eq!(media_auto_fields(send), (false, "cap", None, false));

        let mut audio = InlineQueryResultCachedAudio::new(document_file_id());
        audio.id = "cau".to_owned();
        let raw = audio.to_raw().unwrap();
        let (id, result_type, title, description, document, _) = document_fields(&raw);
        assert_eq!(id, "cau");
        assert_eq!(result_type, "audio");
        assert_eq!(title, None);
        assert_eq!(description, None);
        assert_document(document);

        let mut document_result =
            InlineQueryResultCachedDocument::new(document_file_id(), "File".to_owned());
        document_result.id = "cd".to_owned();
        document_result.description = Some("Desc".to_owned());
        let raw = document_result.to_raw().unwrap();
        let (id, result_type, title, description, document, _) = document_fields(&raw);
        assert_eq!(id, "cd");
        assert_eq!(result_type, "file");
        assert_eq!(title, Some("File"));
        assert_eq!(description, Some("Desc"));
        assert_document(document);
    }

    #[test]
    fn cached_gif_and_mpeg4_gif_writes() {
        let mut gif = InlineQueryResultCachedGif::new(document_file_id());
        gif.id = "cg".to_owned();
        gif.title = Some("Title".to_owned());
        gif.caption = "cap".to_owned();
        gif.show_caption_above_media = true;
        let raw = gif.to_raw().unwrap();
        let (id, result_type, title, _, document, send) = document_fields(&raw);
        assert_eq!(id, "cg");
        assert_eq!(result_type, "gif");
        assert_eq!(title, Some("Title"));
        assert_document(document);
        assert_eq!(media_auto_fields(send), (true, "cap", None, false));

        let mut mpeg4 = InlineQueryResultCachedMpeg4Gif::new(document_file_id());
        mpeg4.id = "cm".to_owned();
        assert_eq!(InlineQueryResultCachedMpeg4Gif::result_type(), "mpeg4_gif");
        let raw = mpeg4.to_raw().unwrap();
        let (id, result_type, title, _, document, send) = document_fields(&raw);
        assert_eq!(id, "cm");
        // Kurigram's write emits gif for a cached mpeg4 gif.
        assert_eq!(result_type, "gif");
        assert_eq!(title, None);
        assert_document(document);
        assert_eq!(media_auto_fields(send), (false, "", None, false));
    }

    #[test]
    fn cached_photo_sticker_video_voice_writes() {
        let mut photo = InlineQueryResultCachedPhoto::new(photo_file_id());
        photo.id = "cp".to_owned();
        photo.title = Some("Kept".to_owned());
        photo.description = Some("Kept too".to_owned());
        photo.caption = "cap".to_owned();
        let raw = photo.to_raw().unwrap();
        let RawInputBotInlineResult::InputBotInlineResultPhoto {
            id,
            r#type,
            photo: raw_photo,
            send_message,
        } = &raw
        else {
            panic!("photo result constructor expected");
        };
        assert_eq!(id, "cp");
        assert_eq!(r#type, "photo");
        assert_eq!(
            **raw_photo,
            RawInputPhoto::InputPhoto {
                id: 1001,
                access_hash: 2002,
                file_reference: vec![1, 2, 3],
            }
        );
        assert_eq!(media_auto_fields(send_message), (false, "cap", None, false));
        assert_eq!(photo.title.as_deref(), Some("Kept"));

        let mut sticker = InlineQueryResultCachedSticker::new(document_file_id());
        sticker.id = "cs".to_owned();
        let raw = sticker.to_raw().unwrap();
        let (id, result_type, title, description, document, send) = document_fields(&raw);
        assert_eq!(id, "cs");
        assert_eq!(result_type, "sticker");
        assert_eq!(title, None);
        assert_eq!(description, None);
        assert_document(document);
        assert_eq!(media_auto_fields(send), (false, "", None, false));

        let mut video = InlineQueryResultCachedVideo::new(document_file_id(), "Video".to_owned());
        video.id = "cv".to_owned();
        video.description = Some("Desc".to_owned());
        let raw = video.to_raw().unwrap();
        let (id, result_type, title, description, document, _) = document_fields(&raw);
        assert_eq!(id, "cv");
        assert_eq!(result_type, "video");
        assert_eq!(title, Some("Video"));
        assert_eq!(description, Some("Desc"));
        assert_document(document);

        let mut voice = InlineQueryResultCachedVoice::new(document_file_id());
        voice.id = "cvo".to_owned();
        voice.title = Some("Voice".to_owned());
        let raw = voice.to_raw().unwrap();
        let (id, result_type, title, description, document, _) = document_fields(&raw);
        assert_eq!(id, "cvo");
        assert_eq!(result_type, "voice");
        assert_eq!(title, Some("Voice"));
        assert_eq!(description, None);
        assert_document(document);
    }

    #[test]
    fn contact_write_title_is_first_name_and_thumb_is_jpg() {
        let mut result =
            InlineQueryResultContact::new("+201001234567".to_owned(), "Mahmoud".to_owned());
        result.id = "con".to_owned();
        result.last_name = "Nassar".to_owned();
        result.thumb_url = Some("https://example.com/t.jpg".to_owned());
        result.thumb_width = 64;
        result.thumb_height = 64;
        let raw = result.to_raw().unwrap();
        let (id, result_type, title, description, _, thumb, content, send) = result_fields(&raw);
        assert_eq!(id, "con");
        assert_eq!(result_type, "contact");
        assert_eq!(title, Some("Mahmoud"));
        assert_eq!(description, None);
        assert_eq!(content, None);
        let (_, _, mime, attributes) = web_document_fields(thumb.unwrap());
        assert_eq!(mime, "image/jpg");
        assert_eq!(attributes, &[Box::new(image_size(64, 64))]);
        let RawInputBotInlineMessage::InputBotInlineMessageMediaContact {
            phone_number,
            first_name,
            last_name,
            vcard,
            reply_markup,
        } = send
        else {
            panic!("contact message constructor expected");
        };
        assert_eq!(phone_number, "+201001234567");
        assert_eq!(first_name, "Mahmoud");
        assert_eq!(last_name, "Nassar");
        assert_eq!(vcard, "");
        assert_eq!(reply_markup, &None);
    }

    #[test]
    fn document_write_defaults_and_empty_description() {
        let mut result = InlineQueryResultDocument::new(
            "https://example.com/f.zip".to_owned(),
            "File".to_owned(),
        );
        result.id = "doc".to_owned();
        let raw = result.to_raw().unwrap();
        let (id, result_type, title, description, _, thumb, content, send) = result_fields(&raw);
        assert_eq!(id, "doc");
        assert_eq!(result_type, "file");
        assert_eq!(title, Some("File"));
        assert_eq!(description, Some(""));
        assert_eq!(thumb, None);
        let (url, _, mime, attributes) = web_document_fields(content.unwrap());
        assert_eq!(url, "https://example.com/f.zip");
        assert_eq!(mime, "application/zip");
        assert_eq!(attributes.len(), 0);
        assert_eq!(media_auto_fields(send), (false, "", None, false));
    }

    #[test]
    fn game_write() {
        let mut result = InlineQueryResultGame::new("mygame".to_owned());
        result.id = "game".to_owned();
        let raw = result.to_raw().unwrap();
        let RawInputBotInlineResult::InputBotInlineResultGame {
            id,
            short_name,
            send_message,
        } = &raw
        else {
            panic!("game result constructor expected");
        };
        assert_eq!(id, "game");
        assert_eq!(short_name, "mygame");
        assert!(matches!(
            **send_message,
            RawInputBotInlineMessage::InputBotInlineMessageGame { reply_markup: None }
        ));
    }

    #[test]
    fn gif_write_size_attribute_only_when_positive() {
        let mut result = InlineQueryResultGif::new(
            "https://example.com/a.gif".to_owned(),
            "https://example.com/t.jpg".to_owned(),
        );
        result.id = "gif".to_owned();
        result.gif_duration = 5;
        result.show_caption_above_media = true;
        let raw = result.to_raw().unwrap();
        let (id, result_type, title, _, _, thumb, content, send) = result_fields(&raw);
        assert_eq!(id, "gif");
        assert_eq!(result_type, "gif");
        assert_eq!(title, None);
        let (_, _, thumb_mime, thumb_attributes) = web_document_fields(thumb.unwrap());
        assert_eq!(thumb_mime, "image/jpeg");
        assert_eq!(thumb_attributes.len(), 0);
        let (_, _, mime, attributes) = web_document_fields(content.unwrap());
        assert_eq!(mime, "image/gif");
        assert_eq!(attributes.len(), 0);
        assert_eq!(media_auto_fields(send), (true, "", None, false));

        result.gif_width = 320;
        result.gif_height = 240;
        let raw = result.to_raw().unwrap();
        let (_, _, _, _, _, _, content, _) = result_fields(&raw);
        let (_, _, _, attributes) = web_document_fields(content.unwrap());
        assert_eq!(attributes, &[Box::new(image_size(320, 240))]);
    }

    #[test]
    fn location_write_sends_no_thumb_and_no_accuracy() {
        let mut result = InlineQueryResultLocation::new("Place".to_owned(), 30.05, 31.25);
        result.id = "loc".to_owned();
        result.horizontal_accuracy = Some(15.0);
        result.live_period = Some(3600);
        result.heading = Some(90);
        result.proximity_alert_radius = Some(100);
        result.thumb_url = Some("https://example.com/t.jpg".to_owned());
        let raw = result.to_raw().unwrap();
        let (id, result_type, title, _, _, thumb, content, send) = result_fields(&raw);
        assert_eq!(id, "loc");
        assert_eq!(result_type, "location");
        assert_eq!(title, Some("Place"));
        assert_eq!(thumb, None);
        assert_eq!(content, None);
        let RawInputBotInlineMessage::InputBotInlineMessageMediaGeo {
            geo_point,
            heading,
            period,
            proximity_notification_radius,
            reply_markup,
        } = send
        else {
            panic!("geo message constructor expected");
        };
        assert_eq!(
            **geo_point,
            RawInputGeoPoint::InputGeoPoint {
                lat: 30.05,
                long: 31.25,
                accuracy_radius: None,
            }
        );
        assert_eq!(heading, &Some(90));
        assert_eq!(period, &Some(3600));
        assert_eq!(proximity_notification_radius, &Some(100));
        assert_eq!(reply_markup, &None);
    }

    #[test]
    fn mpeg4_gif_write_is_gif_with_video_attribute() {
        let mut result = InlineQueryResultMpeg4Gif::new(
            "https://example.com/a.mp4".to_owned(),
            "https://example.com/t.jpg".to_owned(),
        );
        result.id = "mp4".to_owned();
        result.mpeg4_width = 320;
        result.mpeg4_height = 240;
        result.mpeg4_duration = 4;
        assert_eq!(InlineQueryResultMpeg4Gif::result_type(), "mpeg4_gif");
        let raw = result.to_raw().unwrap();
        let (id, result_type, _, _, _, thumb, content, _) = result_fields(&raw);
        assert_eq!(id, "mp4");
        assert_eq!(result_type, "gif");
        assert!(thumb.is_some());
        let (_, _, mime, attributes) = web_document_fields(content.unwrap());
        assert_eq!(mime, "video/mp4");
        assert_eq!(attributes, &[Box::new(video_attribute(320, 240, 4))]);

        result.mpeg4_width = 0;
        let raw = result.to_raw().unwrap();
        let (_, _, _, _, _, _, content, _) = result_fields(&raw);
        let (_, _, _, attributes) = web_document_fields(content.unwrap());
        assert_eq!(attributes.len(), 0);
    }

    #[test]
    fn photo_write_thumb_fallback() {
        let mut result = InlineQueryResultPhoto::new("https://example.com/p.jpg".to_owned());
        result.id = "ph".to_owned();
        result.photo_width = 800;
        result.photo_height = 600;
        result.title = Some("Title".to_owned());
        result.description = Some("Desc".to_owned());
        let raw = result.to_raw().unwrap();
        let (id, result_type, title, description, _, thumb, content, _) = result_fields(&raw);
        assert_eq!(id, "ph");
        assert_eq!(result_type, "photo");
        assert_eq!(title, Some("Title"));
        assert_eq!(description, Some("Desc"));
        assert_eq!(thumb, content);
        let (_, _, mime, attributes) = web_document_fields(content.unwrap());
        assert_eq!(mime, "image/jpeg");
        assert_eq!(attributes, &[Box::new(image_size(800, 600))]);
    }

    #[test]
    fn venue_write_provider_selection_and_no_thumb() {
        let mut result =
            InlineQueryResultVenue::new("Place".to_owned(), "Street".to_owned(), 30.05, 31.25);
        result.id = "ven".to_owned();
        result.thumb_url = Some("https://example.com/t.jpg".to_owned());

        let venue_fields = |result: &InlineQueryResultVenue| {
            let raw = result.to_raw().unwrap();
            let (id, result_type, title, _, _, thumb, content, send) = result_fields(&raw);
            assert_eq!(id, "ven");
            assert_eq!(result_type, "venue");
            assert_eq!(title, Some("Place"));
            assert_eq!(thumb, None);
            assert_eq!(content, None);
            let RawInputBotInlineMessage::InputBotInlineMessageMediaVenue {
                geo_point,
                title,
                address,
                provider,
                venue_id,
                venue_type,
                ..
            } = send
            else {
                panic!("venue message constructor expected");
            };
            assert!(matches!(
                **geo_point,
                RawInputGeoPoint::InputGeoPoint {
                    accuracy_radius: None,
                    ..
                }
            ));
            assert_eq!(title, "Place");
            assert_eq!(address, "Street");
            (provider.clone(), venue_id.clone(), venue_type.clone())
        };

        assert_eq!(
            venue_fields(&result),
            (String::new(), String::new(), String::new())
        );

        result.google_place_id = Some("g1".to_owned());
        result.google_place_type = Some("cafe".to_owned());
        assert_eq!(
            venue_fields(&result),
            ("google".to_owned(), "g1".to_owned(), "cafe".to_owned())
        );

        result.foursquare_id = Some("f1".to_owned());
        assert_eq!(
            venue_fields(&result),
            ("foursquare".to_owned(), "f1".to_owned(), "cafe".to_owned())
        );

        // Empty strings fall through, as Kurigram's `or` chain
        // does.
        result.foursquare_id = Some(String::new());
        result.foursquare_type = Some(String::new());
        assert_eq!(
            venue_fields(&result),
            ("google".to_owned(), "g1".to_owned(), "cafe".to_owned())
        );
    }

    #[test]
    fn video_and_voice_writes() {
        let mut video = InlineQueryResultVideo::new(
            "https://example.com/v.mp4".to_owned(),
            "https://example.com/t.jpg".to_owned(),
            "Video".to_owned(),
        );
        video.id = "vid".to_owned();
        video.video_width = 640;
        video.video_height = 360;
        video.video_duration = 60;
        video.description = Some("Desc".to_owned());
        let raw = video.to_raw().unwrap();
        let (id, result_type, title, description, _, thumb, content, _) = result_fields(&raw);
        assert_eq!(id, "vid");
        assert_eq!(result_type, "video");
        assert_eq!(title, Some("Video"));
        assert_eq!(description, Some("Desc"));
        let (_, _, thumb_mime, thumb_attributes) = web_document_fields(thumb.unwrap());
        assert_eq!(thumb_mime, "image/jpeg");
        assert_eq!(thumb_attributes.len(), 0);
        let (_, _, mime, attributes) = web_document_fields(content.unwrap());
        assert_eq!(mime, "video/mp4");
        assert_eq!(attributes, &[Box::new(video_attribute(640, 360, 60))]);

        let mut voice =
            InlineQueryResultVoice::new("https://example.com/v.ogg".to_owned(), "Voice".to_owned());
        voice.id = "voi".to_owned();
        voice.voice_duration = 12;
        let raw = voice.to_raw().unwrap();
        let (id, result_type, title, _, _, thumb, content, _) = result_fields(&raw);
        assert_eq!(id, "voi");
        assert_eq!(result_type, "voice");
        assert_eq!(title, Some("Voice"));
        assert_eq!(thumb, None);
        let (_, _, mime, attributes) = web_document_fields(content.unwrap());
        assert_eq!(mime, "audio/mpeg");
        assert_eq!(
            attributes,
            &[Box::new(audio_attribute(
                12,
                Some("Voice".to_owned()),
                None
            ))]
        );
    }

    #[test]
    fn input_message_content_wins_and_markup_is_carried() {
        let mut button = InlineKeyboardButton::new("Open");
        button.callback_data = Some(b"data".to_vec());
        let markup = InlineKeyboardMarkup {
            inline_keyboard: vec![vec![button]],
            force_reply: None,
        };
        let content = InputMessageContent::Text(InputTextMessageContent::new("hi".to_owned()));

        // Parsed-caption subclass: content replaces the caption
        // message and carries the keyboard.
        let mut audio =
            InlineQueryResultAudio::new("https://example.com/a.mp3".to_owned(), "Song".to_owned());
        audio.caption = "ignored".to_owned();
        audio.reply_markup = Some(markup.clone());
        audio.input_message_content = Some(Box::new(content.clone()));
        let raw = audio.to_raw().unwrap();
        let (_, _, _, _, _, _, _, send) = result_fields(&raw);
        let RawInputBotInlineMessage::InputBotInlineMessageText {
            message,
            reply_markup,
            ..
        } = send
        else {
            panic!("text message constructor expected");
        };
        assert_eq!(message, "hi");
        assert!(reply_markup.is_some());

        // Lazy-caption subclass: same outcome.
        let mut gif = InlineQueryResultGif::new(
            "https://example.com/a.gif".to_owned(),
            "https://example.com/t.jpg".to_owned(),
        );
        gif.caption = "ignored".to_owned();
        gif.reply_markup = Some(markup);
        gif.input_message_content = Some(Box::new(content));
        let raw = gif.to_raw().unwrap();
        let (_, _, _, _, _, _, _, send) = result_fields(&raw);
        assert!(matches!(
            send,
            RawInputBotInlineMessage::InputBotInlineMessageText { message, .. }
                if message == "hi"
        ));
    }

    #[test]
    fn raw_is_preserved_whole_and_other_roundtrips() {
        let received = RawInputBotInlineResult::InputBotInlineResultGame {
            id: "g1".to_owned(),
            short_name: "game".to_owned(),
            send_message: Box::new(RawInputBotInlineMessage::InputBotInlineMessageGame {
                reply_markup: None,
            }),
        };
        let other = InlineQueryResult::from_raw(received.clone());
        assert_eq!(other.id(), "g1");
        assert_eq!(other.result_type(), "game");
        assert_eq!(other.to_raw().unwrap(), received);

        let mut game = InlineQueryResultGame::new("other".to_owned());
        game.id = "changed".to_owned();
        game.raw = Some(Box::new(received.clone()));
        assert_eq!(game.to_raw().unwrap(), received);
    }

    #[test]
    fn cached_bad_file_id_is_a_named_error() {
        let result = InlineQueryResultCachedAudio::new("not-a-file-id".to_owned());
        let error = result.to_raw().unwrap_err();
        assert!(error.contains("audio_file_id"), "{error}");
    }

    #[test]
    fn enum_dispatches_id_type_and_raw() {
        let mut mpeg4 = InlineQueryResultMpeg4Gif::new(
            "https://example.com/a.mp4".to_owned(),
            "https://example.com/t.jpg".to_owned(),
        );
        mpeg4.id = "mp4".to_owned();
        let result = InlineQueryResult::Mpeg4Gif(mpeg4);
        assert_eq!(result.id(), "mp4");
        assert_eq!(result.result_type(), "mpeg4_gif");
        let raw = result.to_raw().unwrap();
        let (_, result_type, _, _, _, _, _, _) = result_fields(&raw);
        assert_eq!(result_type, "gif");
    }
}
