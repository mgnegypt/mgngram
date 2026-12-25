//! Input content types, Kurigram's `InputChatPhoto`,
//! `InputChecklist`, `InputMessageContent`, and `InputPhoneContact`
//! families at `778ab4d`.
//!
//! These are write-side types in Kurigram: `write(client)` builds
//! the raw constructor, uploading photo/animation files through the
//! client and parsing text through `parse_text_entities`. Uploading
//! is client work and lands with the methods phase: here the fields
//! stay explicit, the whole raw constructor is preserved when one
//! was received, and `to_raw` returns `None` or a named error rather
//! than inventing an uploaded file. Text parsing follows Kurigram's
//! `parse_text_entities`: explicit entities win, otherwise the text
//! is parsed with the given parse mode, defaulting to
//! [`ParseMode::Default`]. Raw `InputBotInlineMessage` constructors
//! Kurigram's base class does not name here are preserved whole in
//! [`InputMessageContent::Other`] instead of being dropped.

use crate::enums::ParseMode;
use crate::file_id::{FileId, FileType};
use crate::types::{InputInvoiceMessageContent, LinkPreviewOptions, MessageEntity, ReplyMarkup};
use mgngram_tl::generated::types::{
    InputBotInlineMessage as RawInputBotInlineMessage, InputContact as RawInputContact,
    InputFile as RawInputFile, InputGeoPoint as RawInputGeoPoint, InputPhoto as RawInputPhoto,
    MessageEntity as RawMessageEntity, ReplyMarkup as RawReplyMarkup,
    TextWithEntities as RawTextWithEntities, TodoItem as RawTodoItem, TodoList as RawTodoList,
};

/// Kurigram's `parse_text_entities`: non-empty explicit entities
/// keep the text as given; otherwise parse with the mode, or
/// `Default` when none was given.
type ParsedEntities = Option<Vec<Box<RawMessageEntity>>>;

pub(crate) fn parse_text_entities(
    text: &str,
    parse_mode: Option<ParseMode>,
    entities: Option<&Vec<MessageEntity>>,
) -> Result<(String, ParsedEntities), String> {
    if let Some(entities) = entities.filter(|entities| !entities.is_empty()) {
        let raw = entities
            .iter()
            .map(|entity| entity.to_raw().map(Box::new))
            .collect::<Result<Vec<_>, _>>()?;
        return Ok((text.to_owned(), Some(raw)));
    }
    let parsed = crate::parser::parse(text, parse_mode.unwrap_or(ParseMode::Default))?;
    let raw = parsed
        .entities
        .map(|entities| {
            entities
                .iter()
                .map(|entity| entity.to_raw().map(Box::new))
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?;
    Ok((parsed.message, raw))
}

fn text_with_entities(
    text: &str,
    parse_mode: Option<ParseMode>,
    entities: Option<&Vec<MessageEntity>>,
) -> Result<RawTextWithEntities, String> {
    let (text, entities) = parse_text_entities(text, parse_mode, entities)?;
    Ok(RawTextWithEntities::TextWithEntities {
        text,
        entities: entities.unwrap_or_default(),
    })
}

fn reply_markup_raw(
    reply_markup: Option<&ReplyMarkup>,
) -> Result<Option<Box<RawReplyMarkup>>, String> {
    reply_markup
        .map(|markup| markup.to_raw().map(Box::new))
        .transpose()
}

/// A previously used profile photo, Kurigram's
/// `InputChatPhotoPrevious`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputChatPhotoPrevious {
    /// Identifier of the current user's profile photo to reuse.
    pub chat_photo_file_id: String,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputPhoto>>,
}

impl InputChatPhotoPrevious {
    #[must_use]
    pub fn new(chat_photo_file_id: String) -> Self {
        Self {
            chat_photo_file_id,
            raw: None,
        }
    }

    /// Raw `InputPhoto` decoded from the file id, exactly as
    /// Kurigram's `get_input_media_from_file_id` with the photo
    /// type expected: any other file type is rejected.
    ///
    /// # Errors
    /// A named error for an undecodable file id, a non-photo file
    /// type, or a photo id without media id/access hash.
    pub fn to_raw(&self) -> Result<RawInputPhoto, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let file_id = FileId::decode(&self.chat_photo_file_id)
            .map_err(|error| format!("invalid chat_photo_file_id: {error}"))?;
        if file_id.file_type != FileType::Photo {
            return Err(format!(
                "chat_photo_file_id is not a photo: {:?}",
                file_id.file_type
            ));
        }
        Ok(RawInputPhoto::InputPhoto {
            id: file_id
                .media_id
                .ok_or("chat_photo_file_id has no media id")?,
            access_hash: file_id
                .access_hash
                .ok_or("chat_photo_file_id has no access hash")?,
            file_reference: file_id.file_reference,
        })
    }
}

/// A static photo in JPEG format, Kurigram's
/// `InputChatPhotoStatic`. Uploading `photo` is client work.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputChatPhotoStatic {
    /// Photo path to upload and set as profile photo.
    pub photo: String,
    /// Whole raw uploaded file as received.
    pub raw: Option<Box<RawInputFile>>,
}

impl InputChatPhotoStatic {
    #[must_use]
    pub fn new(photo: String) -> Self {
        Self { photo, raw: None }
    }

    /// Raw uploaded file as received, or `None` before the client
    /// uploads it; no upload result is invented.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawInputFile> {
        self.raw.as_deref().cloned()
    }
}

/// An animation profile photo, Kurigram's
/// `InputChatPhotoAnimation`. Uploading `animation` is client work.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputChatPhotoAnimation {
    /// Animation path to upload and set as profile photo.
    pub animation: String,
    /// Timestamp of the frame used as the static chat photo.
    pub main_frame_timestamp: Option<f64>,
    /// Whole raw uploaded file as received.
    pub raw: Option<Box<RawInputFile>>,
}

impl InputChatPhotoAnimation {
    #[must_use]
    pub fn new(animation: String, main_frame_timestamp: Option<f64>) -> Self {
        Self {
            animation,
            main_frame_timestamp,
            raw: None,
        }
    }

    /// Raw uploaded file as received, or `None` before the client
    /// uploads it; no upload result is invented.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawInputFile> {
        self.raw.as_deref().cloned()
    }
}

/// A photo to set as profile or chat photo, Kurigram's
/// `InputChatPhoto` base.
#[derive(Debug, Clone, PartialEq)]
pub enum InputChatPhoto {
    Previous(InputChatPhotoPrevious),
    Static(InputChatPhotoStatic),
    Animation(InputChatPhotoAnimation),
}

/// One checklist task to create, Kurigram's `InputChecklistTask`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputChecklistTask {
    pub id: i32,
    pub text: String,
    pub parse_mode: Option<ParseMode>,
    pub entities: Option<Vec<MessageEntity>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawTodoItem>>,
}

impl InputChecklistTask {
    #[must_use]
    pub fn new(id: i32, text: String) -> Self {
        Self {
            id,
            text,
            parse_mode: None,
            entities: None,
            raw: None,
        }
    }

    /// Raw `TodoItem`, parsing the text exactly as Kurigram's
    /// `write` does.
    ///
    /// # Errors
    /// Propagates parser and entity conversion errors.
    pub fn to_raw(&self) -> Result<RawTodoItem, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        Ok(RawTodoItem::TodoItem {
            id: self.id,
            title: Box::new(text_with_entities(
                &self.text,
                self.parse_mode,
                self.entities.as_ref(),
            )?),
        })
    }
}

/// A checklist to create, Kurigram's `InputChecklist`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputChecklist {
    pub title: String,
    pub tasks: Vec<InputChecklistTask>,
    pub parse_mode: Option<ParseMode>,
    pub entities: Option<Vec<MessageEntity>>,
    pub others_can_add_tasks: Option<bool>,
    pub others_can_mark_tasks_as_done: Option<bool>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawTodoList>>,
}

impl InputChecklist {
    #[must_use]
    pub fn new(title: String, tasks: Vec<InputChecklistTask>) -> Self {
        Self {
            title,
            tasks,
            parse_mode: None,
            entities: None,
            others_can_add_tasks: None,
            others_can_mark_tasks_as_done: None,
            raw: None,
        }
    }

    /// Raw `TodoList`, parsing title and tasks exactly as
    /// Kurigram's send/edit checklist methods do.
    ///
    /// # Errors
    /// Propagates parser and entity conversion errors.
    pub fn to_raw(&self) -> Result<RawTodoList, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        Ok(RawTodoList::TodoList {
            others_can_append: self.others_can_add_tasks.unwrap_or_default(),
            others_can_complete: self.others_can_mark_tasks_as_done.unwrap_or_default(),
            title: Box::new(text_with_entities(
                &self.title,
                self.parse_mode,
                self.entities.as_ref(),
            )?),
            list: self
                .tasks
                .iter()
                .map(|task| task.to_raw().map(Box::new))
                .collect::<Result<Vec<_>, _>>()?,
        })
    }
}

/// Text inline message content, Kurigram's
/// `InputTextMessageContent`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputTextMessageContent {
    pub message_text: String,
    pub parse_mode: Option<ParseMode>,
    pub entities: Option<Vec<MessageEntity>>,
    pub link_preview_options: Option<LinkPreviewOptions>,
    /// Deprecated Kurigram alias, kept as given; `new` folds it
    /// into `link_preview_options` exactly as Kurigram does.
    pub disable_web_page_preview: Option<bool>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineMessage>>,
}

impl InputTextMessageContent {
    #[must_use]
    pub fn new(message_text: String) -> Self {
        Self {
            message_text,
            ..Self::default()
        }
    }

    /// Kurigram's deprecated `disable_web_page_preview` replaces
    /// `link_preview_options` with a disabled/enabled preview.
    #[must_use]
    pub fn with_disable_web_page_preview(mut self, disable: bool) -> Self {
        self.disable_web_page_preview = Some(disable);
        self.link_preview_options = Some(LinkPreviewOptions {
            is_disabled: Some(disable),
            url: None,
            prefer_small_media: None,
            prefer_large_media: None,
            show_above_text: None,
        });
        self
    }

    /// Raw inline message: the web-page constructor when link
    /// preview options carry a URL, the text constructor
    /// otherwise, exactly as Kurigram's `write` chooses. A
    /// client-level default link preview is methods-phase work and
    /// is never invented here.
    ///
    /// # Errors
    /// Propagates parser, entity, and reply-markup errors.
    pub fn to_raw(
        &self,
        reply_markup: Option<&ReplyMarkup>,
    ) -> Result<RawInputBotInlineMessage, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let (message, entities) =
            parse_text_entities(&self.message_text, self.parse_mode, self.entities.as_ref())?;
        let reply_markup = reply_markup_raw(reply_markup)?;
        // A directly assigned deprecated alias replaces the link
        // preview options exactly as Kurigram's constructor does.
        let folded;
        let link_preview_options = if let Some(disable) = self.disable_web_page_preview {
            folded = LinkPreviewOptions {
                is_disabled: Some(disable),
                url: None,
                prefer_small_media: None,
                prefer_large_media: None,
                show_above_text: None,
            };
            Some(&folded)
        } else {
            self.link_preview_options.as_ref()
        };
        if let Some(options) = link_preview_options
            && let Some(url) = &options.url
        {
            return Ok(
                RawInputBotInlineMessage::InputBotInlineMessageMediaWebPage {
                    invert_media: options.show_above_text.unwrap_or_default(),
                    force_large_media: options.prefer_large_media.unwrap_or_default(),
                    force_small_media: options.prefer_small_media.unwrap_or_default(),
                    optional: !message.is_empty(),
                    message,
                    entities,
                    url: url.clone(),
                    reply_markup,
                },
            );
        }
        Ok(RawInputBotInlineMessage::InputBotInlineMessageText {
            no_webpage: link_preview_options
                .and_then(|options| options.is_disabled)
                .unwrap_or_default(),
            invert_media: link_preview_options
                .and_then(|options| options.show_above_text)
                .unwrap_or_default(),
            message,
            entities,
            reply_markup,
        })
    }
}

/// Location inline message content, Kurigram's
/// `InputLocationMessageContent`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputLocationMessageContent {
    /// Absent when the received geo point was
    /// `InputGeoPointEmpty`; never invented as `(0.0, 0.0)`.
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub horizontal_accuracy: Option<f64>,
    pub live_period: Option<i32>,
    pub heading: Option<i32>,
    pub proximity_alert_radius: Option<i32>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineMessage>>,
}

impl InputLocationMessageContent {
    #[must_use]
    pub fn new(latitude: f64, longitude: f64) -> Self {
        Self {
            latitude: Some(latitude),
            longitude: Some(longitude),
            ..Self::default()
        }
    }

    /// Raw inline geo message. The TL accuracy radius is an
    /// integer; Kurigram passes its float through, here it
    /// truncates toward zero.
    ///
    /// # Errors
    /// Propagates reply-markup errors.
    #[allow(clippy::cast_possible_truncation)] // TL radius is an integer.
    pub fn to_raw(
        &self,
        reply_markup: Option<&ReplyMarkup>,
    ) -> Result<RawInputBotInlineMessage, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let geo_point = match (self.latitude, self.longitude) {
            (Some(lat), Some(long)) => RawInputGeoPoint::InputGeoPoint {
                lat,
                long,
                accuracy_radius: self.horizontal_accuracy.map(|radius| radius as i32),
            },
            (None, None) => RawInputGeoPoint::InputGeoPointEmpty,
            _ => {
                return Err("latitude and longitude must both be present or both absent".to_owned());
            }
        };
        Ok(RawInputBotInlineMessage::InputBotInlineMessageMediaGeo {
            geo_point: Box::new(geo_point),
            heading: self.heading,
            period: self.live_period,
            proximity_notification_radius: self.proximity_alert_radius,
            reply_markup: reply_markup_raw(reply_markup)?,
        })
    }
}

/// Venue inline message content, Kurigram's
/// `InputVenueMessageContent`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputVenueMessageContent {
    /// Absent when the received geo point was
    /// `InputGeoPointEmpty`; never invented as `(0.0, 0.0)`.
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub title: String,
    pub address: String,
    pub foursquare_id: Option<String>,
    pub foursquare_type: Option<String>,
    /// Kept as given; Kurigram's `write` ignores the Google
    /// fields, and so does this conversion.
    pub google_place_id: Option<String>,
    pub google_place_type: Option<String>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineMessage>>,
}

impl InputVenueMessageContent {
    #[must_use]
    pub fn new(latitude: f64, longitude: f64, title: String, address: String) -> Self {
        Self {
            latitude: Some(latitude),
            longitude: Some(longitude),
            title,
            address,
            ..Self::default()
        }
    }

    /// Raw inline venue message, with Kurigram's empty provider
    /// and foursquare id/type as venue id/type.
    ///
    /// # Errors
    /// Propagates reply-markup errors.
    pub fn to_raw(
        &self,
        reply_markup: Option<&ReplyMarkup>,
    ) -> Result<RawInputBotInlineMessage, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let geo_point = match (self.latitude, self.longitude) {
            (Some(lat), Some(long)) => RawInputGeoPoint::InputGeoPoint {
                lat,
                long,
                accuracy_radius: None,
            },
            (None, None) => RawInputGeoPoint::InputGeoPointEmpty,
            _ => {
                return Err("latitude and longitude must both be present or both absent".to_owned());
            }
        };
        Ok(RawInputBotInlineMessage::InputBotInlineMessageMediaVenue {
            geo_point: Box::new(geo_point),
            title: self.title.clone(),
            address: self.address.clone(),
            provider: String::new(),
            venue_id: self.foursquare_id.clone().unwrap_or_default(),
            venue_type: self.foursquare_type.clone().unwrap_or_default(),
            reply_markup: reply_markup_raw(reply_markup)?,
        })
    }
}

/// Contact inline message content, Kurigram's
/// `InputContactMessageContent`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputContactMessageContent {
    pub phone_number: String,
    pub first_name: String,
    pub last_name: Option<String>,
    pub vcard: Option<String>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputBotInlineMessage>>,
}

impl InputContactMessageContent {
    #[must_use]
    pub fn new(phone_number: String, first_name: String) -> Self {
        Self {
            phone_number,
            first_name,
            ..Self::default()
        }
    }

    /// Raw inline contact message; absent last name/vcard become
    /// the empty strings the TL constructor requires.
    ///
    /// # Errors
    /// Propagates reply-markup errors.
    pub fn to_raw(
        &self,
        reply_markup: Option<&ReplyMarkup>,
    ) -> Result<RawInputBotInlineMessage, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        Ok(
            RawInputBotInlineMessage::InputBotInlineMessageMediaContact {
                phone_number: self.phone_number.clone(),
                first_name: self.first_name.clone(),
                last_name: self.last_name.clone().unwrap_or_default(),
                vcard: self.vcard.clone().unwrap_or_default(),
                reply_markup: reply_markup_raw(reply_markup)?,
            },
        )
    }
}

/// Inline message content, Kurigram's `InputMessageContent` base.
/// Constructors this slice does not name are preserved whole in
/// `Other`.
#[derive(Debug, Clone, PartialEq)]
pub enum InputMessageContent {
    Text(InputTextMessageContent),
    Location(InputLocationMessageContent),
    Venue(InputVenueMessageContent),
    Contact(InputContactMessageContent),
    Invoice(InputInvoiceMessageContent),
    Other(Box<RawInputBotInlineMessage>),
}

impl InputMessageContent {
    /// Convert a raw inline message, preserving it whole in the
    /// matching variant's `raw`.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One arm per raw constructor.
    pub fn from_raw(raw: RawInputBotInlineMessage) -> Self {
        use RawInputBotInlineMessage as R;
        match &raw {
            R::InputBotInlineMessageText {
                no_webpage,
                invert_media,
                message,
                entities,
                ..
            } => Self::Text(InputTextMessageContent {
                message_text: message.clone(),
                parse_mode: None,
                entities: entities.as_ref().map(|entities| {
                    entities
                        .iter()
                        .map(|entity| MessageEntity::from_raw((**entity).clone()))
                        .collect()
                }),
                link_preview_options: Some(LinkPreviewOptions {
                    is_disabled: Some(*no_webpage),
                    url: None,
                    prefer_small_media: None,
                    prefer_large_media: None,
                    show_above_text: Some(*invert_media),
                }),
                disable_web_page_preview: None,
                raw: Some(Box::new(raw)),
            }),
            R::InputBotInlineMessageMediaWebPage {
                invert_media,
                force_large_media,
                force_small_media,
                message,
                entities,
                url,
                ..
            } => Self::Text(InputTextMessageContent {
                message_text: message.clone(),
                parse_mode: None,
                entities: entities.as_ref().map(|entities| {
                    entities
                        .iter()
                        .map(|entity| MessageEntity::from_raw((**entity).clone()))
                        .collect()
                }),
                link_preview_options: Some(LinkPreviewOptions {
                    is_disabled: Some(false),
                    url: Some(url.clone()),
                    prefer_small_media: Some(*force_small_media),
                    prefer_large_media: Some(*force_large_media),
                    show_above_text: Some(*invert_media),
                }),
                disable_web_page_preview: None,
                raw: Some(Box::new(raw)),
            }),
            R::InputBotInlineMessageMediaGeo {
                geo_point,
                heading,
                period,
                proximity_notification_radius,
                ..
            } => {
                let (latitude, longitude, horizontal_accuracy) = match &**geo_point {
                    RawInputGeoPoint::InputGeoPoint {
                        lat,
                        long,
                        accuracy_radius,
                    } => (Some(*lat), Some(*long), accuracy_radius.map(f64::from)),
                    RawInputGeoPoint::InputGeoPointEmpty => (None, None, None),
                };
                Self::Location(InputLocationMessageContent {
                    latitude,
                    longitude,
                    horizontal_accuracy,
                    live_period: *period,
                    heading: *heading,
                    proximity_alert_radius: *proximity_notification_radius,
                    raw: Some(Box::new(raw)),
                })
            }
            R::InputBotInlineMessageMediaVenue {
                geo_point,
                title,
                address,
                venue_id,
                venue_type,
                ..
            } => {
                let (latitude, longitude) = match &**geo_point {
                    RawInputGeoPoint::InputGeoPoint { lat, long, .. } => (Some(*lat), Some(*long)),
                    RawInputGeoPoint::InputGeoPointEmpty => (None, None),
                };
                Self::Venue(InputVenueMessageContent {
                    latitude,
                    longitude,
                    title: title.clone(),
                    address: address.clone(),
                    foursquare_id: (!venue_id.is_empty()).then(|| venue_id.clone()),
                    foursquare_type: (!venue_type.is_empty()).then(|| venue_type.clone()),
                    google_place_id: None,
                    google_place_type: None,
                    raw: Some(Box::new(raw)),
                })
            }
            R::InputBotInlineMessageMediaContact {
                phone_number,
                first_name,
                last_name,
                vcard,
                ..
            } => Self::Contact(InputContactMessageContent {
                phone_number: phone_number.clone(),
                first_name: first_name.clone(),
                last_name: (!last_name.is_empty()).then(|| last_name.clone()),
                vcard: (!vcard.is_empty()).then(|| vcard.clone()),
                raw: Some(Box::new(raw)),
            }),
            // Invoice and other unnamed constructors are preserved
            // whole in `Other`.
            _ => Self::Other(Box::new(raw)),
        }
    }

    /// Raw inline message for the given reply markup.
    ///
    /// # Errors
    /// Propagates parser, entity, and reply-markup errors.
    pub fn to_raw(
        &self,
        reply_markup: Option<&ReplyMarkup>,
    ) -> Result<RawInputBotInlineMessage, String> {
        match self {
            Self::Text(content) => content.to_raw(reply_markup),
            Self::Location(content) => content.to_raw(reply_markup),
            Self::Venue(content) => content.to_raw(reply_markup),
            Self::Contact(content) => content.to_raw(reply_markup),
            Self::Invoice(content) => content.to_raw(false, reply_markup),
            Self::Other(raw) => Ok((**raw).clone()),
        }
    }
}

/// A phone contact to import, Kurigram's `InputPhoneContact`.
/// Kurigram builds the raw constructor in `__new__` with a
/// client-generated `client_id`; here the id stays explicit and
/// is supplied to [`InputPhoneContact::to_raw`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputPhoneContact {
    pub phone: String,
    pub first_name: String,
    pub last_name: String,
    /// Client id as received; hand-built contacts supply it to
    /// `to_raw` instead of inventing one here.
    pub client_id: Option<i64>,
    /// Whole raw constructor as received, including any note.
    pub raw: Option<Box<RawInputContact>>,
}

impl InputPhoneContact {
    #[must_use]
    pub fn new(phone: String, first_name: String, last_name: String) -> Self {
        Self {
            phone,
            first_name,
            last_name,
            client_id: None,
            raw: None,
        }
    }

    #[must_use]
    pub fn from_raw(raw: RawInputContact) -> Self {
        let RawInputContact::InputPhoneContact {
            client_id,
            phone,
            first_name,
            last_name,
            ..
        } = &raw;
        Self {
            phone: phone.clone(),
            first_name: first_name.clone(),
            last_name: last_name.clone(),
            client_id: Some(*client_id),
            raw: Some(Box::new(raw)),
        }
    }

    /// Raw constructor with Kurigram's phone normalization:
    /// `"+"` plus the number stripped of surrounding `+` signs.
    /// A received raw constructor is preserved whole, note and
    /// all, and its own client id wins.
    #[must_use]
    pub fn to_raw(&self, client_id: i64) -> RawInputContact {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawInputContact::InputPhoneContact {
            client_id: self.client_id.unwrap_or(client_id),
            phone: format!("+{}", self.phone.trim_matches('+')),
            first_name: self.first_name.clone(),
            last_name: self.last_name.clone(),
            note: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checklist_parses_title_and_tasks() {
        let checklist = InputChecklist {
            others_can_add_tasks: Some(true),
            ..InputChecklist::new(
                "**To do**".to_owned(),
                vec![InputChecklistTask::new(1, "Task 1".to_owned())],
            )
        };
        let RawTodoList::TodoList {
            others_can_append,
            others_can_complete,
            title,
            list,
        } = checklist.to_raw().unwrap();
        assert!(others_can_append);
        assert!(!others_can_complete);
        let RawTextWithEntities::TextWithEntities { text, entities } = *title;
        assert_eq!(text, "To do");
        assert_eq!(entities.len(), 1);
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn text_content_chooses_webpage_only_with_url() {
        let plain = InputTextMessageContent::new("hello".to_owned())
            .with_disable_web_page_preview(true)
            .to_raw(None)
            .unwrap();
        assert!(matches!(
            plain,
            RawInputBotInlineMessage::InputBotInlineMessageText {
                no_webpage: true,
                ..
            }
        ));
        let mut linked = InputTextMessageContent::new("hello".to_owned());
        linked.link_preview_options = Some(LinkPreviewOptions {
            is_disabled: None,
            url: Some("https://example.com".to_owned()),
            prefer_small_media: None,
            prefer_large_media: Some(true),
            show_above_text: None,
        });
        let raw = linked.to_raw(None).unwrap();
        assert!(matches!(
            raw,
            RawInputBotInlineMessage::InputBotInlineMessageMediaWebPage {
                force_large_media: true,
                optional: true,
                ..
            }
        ));
        assert_eq!(
            InputMessageContent::from_raw(raw.clone())
                .to_raw(None)
                .unwrap(),
            raw
        );
    }

    #[test]
    fn location_venue_contact_raw_and_roundtrip() {
        let mut location = InputLocationMessageContent::new(30.0, 31.0);
        location.horizontal_accuracy = Some(15.9);
        location.live_period = Some(3600);
        let raw = location.to_raw(None).unwrap();
        assert_eq!(
            InputMessageContent::from_raw(raw.clone())
                .to_raw(None)
                .unwrap(),
            raw
        );

        let mut venue =
            InputVenueMessageContent::new(30.0, 31.0, "Place".to_owned(), "Street".to_owned());
        venue.google_place_id = Some("ignored".to_owned());
        let raw = venue.to_raw(None).unwrap();
        let RawInputBotInlineMessage::InputBotInlineMessageMediaVenue {
            provider, venue_id, ..
        } = &raw
        else {
            panic!("venue constructor expected");
        };
        assert_eq!(provider, "");
        assert_eq!(venue_id, "");
        assert_eq!(
            InputMessageContent::from_raw(raw.clone())
                .to_raw(None)
                .unwrap(),
            raw
        );

        let contact = InputContactMessageContent::new("+20100".to_owned(), "A".to_owned());
        let raw = contact.to_raw(None).unwrap();
        assert_eq!(
            InputMessageContent::from_raw(raw.clone())
                .to_raw(None)
                .unwrap(),
            raw
        );
    }

    #[test]
    fn unnamed_inline_constructor_is_preserved_whole() {
        let raw = RawInputBotInlineMessage::InputBotInlineMessageGame { reply_markup: None };
        let content = InputMessageContent::from_raw(raw.clone());
        assert!(matches!(content, InputMessageContent::Other(_)));
        assert_eq!(content.to_raw(None).unwrap(), raw);
    }

    #[test]
    fn phone_contact_normalizes_like_kurigram() {
        let contact =
            InputPhoneContact::new("++201001234567+".to_owned(), "A".to_owned(), String::new());
        let RawInputContact::InputPhoneContact {
            client_id, phone, ..
        } = contact.to_raw(42);
        assert_eq!(client_id, 42);
        assert_eq!(phone, "+201001234567");
        let received = InputPhoneContact::from_raw(contact.to_raw(42));
        assert_eq!(received.to_raw(7), contact.to_raw(42));
    }

    #[test]
    fn chat_photo_previous_rejects_non_photo_and_static_invents_nothing() {
        let mut photo = FileId::new(FileType::Photo, 2);
        photo.media_id = Some(1001);
        photo.access_hash = Some(2002);
        photo.file_reference = vec![1, 2, 3];
        photo.volume_id = Some(777);
        photo.local_id = Some(888);
        photo.thumbnail_source = Some(crate::file_id::ThumbnailSource::Legacy);
        photo.secret = Some(999);
        let previous = InputChatPhotoPrevious::new(photo.encode().unwrap());
        assert_eq!(
            previous.to_raw().unwrap(),
            RawInputPhoto::InputPhoto {
                id: 1001,
                access_hash: 2002,
                file_reference: vec![1, 2, 3],
            }
        );
        let mut document = FileId::new(FileType::Document, 2);
        document.media_id = Some(1001);
        document.access_hash = Some(2002);
        let rejected = InputChatPhotoPrevious::new(document.encode().unwrap());
        assert!(rejected.to_raw().is_err());
        assert_eq!(
            InputChatPhotoStatic::new("photo.jpg".to_owned()).to_raw(),
            None
        );
        assert_eq!(
            InputChatPhotoAnimation::new("anim.mp4".to_owned(), Some(1.5)).to_raw(),
            None
        );
    }
    #[test]
    fn empty_geo_point_stays_absent_not_zero() {
        let location_raw = RawInputBotInlineMessage::InputBotInlineMessageMediaGeo {
            geo_point: Box::new(RawInputGeoPoint::InputGeoPointEmpty),
            heading: None,
            period: None,
            proximity_notification_radius: None,
            reply_markup: None,
        };
        let InputMessageContent::Location(location) =
            InputMessageContent::from_raw(location_raw.clone())
        else {
            panic!("location expected");
        };
        assert_eq!(location.latitude, None);
        assert_eq!(location.longitude, None);
        // Even without the preserved raw, absence round-trips.
        let mut bare = location.clone();
        bare.raw = None;
        assert_eq!(bare.to_raw(None).unwrap(), location_raw);

        let venue_raw = RawInputBotInlineMessage::InputBotInlineMessageMediaVenue {
            geo_point: Box::new(RawInputGeoPoint::InputGeoPointEmpty),
            title: "Place".to_owned(),
            address: "Street".to_owned(),
            provider: String::new(),
            venue_id: String::new(),
            venue_type: String::new(),
            reply_markup: None,
        };
        let InputMessageContent::Venue(venue) = InputMessageContent::from_raw(venue_raw.clone())
        else {
            panic!("venue expected");
        };
        assert_eq!(venue.latitude, None);
        assert_eq!(venue.longitude, None);
        let mut bare = venue.clone();
        bare.raw = None;
        assert_eq!(bare.to_raw(None).unwrap(), venue_raw);
    }

    #[test]
    fn directly_assigned_disable_web_page_preview_is_honored() {
        let mut content = InputTextMessageContent::new("hello".to_owned());
        content.disable_web_page_preview = Some(true);
        let raw = content.to_raw(None).unwrap();
        assert!(matches!(
            raw,
            RawInputBotInlineMessage::InputBotInlineMessageText {
                no_webpage: true,
                ..
            }
        ));
    }
}
