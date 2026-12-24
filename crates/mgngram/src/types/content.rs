//! Widget, formatted-text and message-content types: [`Widget`],
//! [`FormattedText`] and [`MessageContent`].
//!
//! Field extraction mirrors Kurigram at `778ab4d`. The whole raw
//! constructor is preserved in each type's `raw` field where one
//! exists, so no field the server sent is dropped in either
//! direction. Absent optional fields stay absent; nothing is
//! invented.

use crate::enums::{MessageMediaType, ParseMode};
use crate::types::MessageEntity;
use crate::types::media::{Animation, Audio, Document, Photo, Sticker, Video, VideoNote, Voice};
use crate::types::media_extra::{Contact, Dice, Game, Invoice, Location, Poll, Venue, WebPage};
use crate::types::media_extra2::{Checklist, Giveaway, GiveawayWinners, PaidMediaInfo};
use crate::types::story::Story;
use mgngram_tl::generated::types::{
    Document as RawDocument, DocumentAttribute as RawDocumentAttribute,
    MessageMedia as RawMessageMedia, TextWithEntities as RawTextWithEntities,
};
use std::io::Read;

/// An HTML widget attached to a message, Kurigram's `Widget`.
#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    /// Kurigram `id`: the widget id as a string.
    pub id: Option<String>,
    /// Kurigram `html`: zlib/gzip-decompressed payload.
    pub html: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
    /// Opaque widget payload bytes exactly as received.
    pub payload: Vec<u8>,
    pub is_copy: bool,
    pub can_query: bool,
    pub background_query: bool,
    pub public_data: Option<String>,
    pub public_data_hash: Option<i64>,
    pub chat_data: Option<String>,
    pub widget_id: Option<i64>,
    /// Whole raw media constructor as received.
    pub raw: Option<Box<RawMessageMedia>>,
}

impl Widget {
    #[must_use]
    pub fn from_media(raw: &RawMessageMedia) -> Option<Self> {
        let RawMessageMedia::MessageMediaWidget {
            is_copy,
            can_query,
            background_query,
            width,
            height,
            payload,
            public_data,
            public_data_hash,
            chat_data,
            widget_id,
        } = raw
        else {
            return None;
        };
        Some(Self {
            id: widget_id.filter(|id| *id != 0).map(|id| id.to_string()),
            html: decompress_html(payload)?,
            width: (*width != 0).then_some(*width),
            height: (*height != 0).then_some(*height),
            payload: payload.clone(),
            is_copy: *is_copy,
            can_query: *can_query,
            background_query: *background_query,
            public_data: public_data.clone(),
            public_data_hash: *public_data_hash,
            chat_data: chat_data.clone(),
            widget_id: *widget_id,
            raw: Some(Box::new(raw.clone())),
        })
    }

    /// Rebuild the raw constructor. A received `raw` is returned
    /// whole; a hand-built widget rebuilds from its explicit fields.
    #[must_use]
    pub fn to_raw(&self) -> RawMessageMedia {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawMessageMedia::MessageMediaWidget {
            is_copy: self.is_copy,
            can_query: self.can_query,
            background_query: self.background_query,
            width: self.width.unwrap_or(0),
            height: self.height.unwrap_or(0),
            payload: self.payload.clone(),
            public_data: self.public_data.clone(),
            public_data_hash: self.public_data_hash,
            chat_data: self.chat_data.clone(),
            widget_id: self.widget_id,
        }
    }
}

fn decompress_html(payload: &[u8]) -> Option<String> {
    // Kurigram: zlib.decompress(payload, MAX_WBITS | 32) accepts both
    // zlib and gzip; failure or empty html makes _parse return None.
    for zlib in [true, false] {
        let mut out = Vec::new();
        let read = if zlib {
            flate2::read::ZlibDecoder::new(payload)
                .take(16 * 1024 * 1024 + 1)
                .read_to_end(&mut out)
        } else {
            flate2::read::GzDecoder::new(payload)
                .take(16 * 1024 * 1024 + 1)
                .read_to_end(&mut out)
        };
        if read.is_ok() && out.len() <= 16 * 1024 * 1024 {
            if let Ok(html) = String::from_utf8(out) {
                return (!html.is_empty()).then_some(html);
            }
            return None;
        }
    }
    None
}

/// Text with its entities, Kurigram's `FormattedText`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FormattedText {
    pub text: String,
    pub parse_mode: Option<ParseMode>,
    pub entities: Option<Vec<MessageEntity>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawTextWithEntities>>,
}

impl FormattedText {
    #[must_use]
    pub fn new(text: impl Into<String>, entities: Vec<MessageEntity>) -> Self {
        Self {
            text: text.into(),
            parse_mode: None,
            entities: (!entities.is_empty()).then_some(entities),
            raw: None,
        }
    }

    /// Kurigram `FormattedText(text, parse_mode)`: parse text through
    /// the mode into plain text plus entities.
    ///
    /// # Errors
    /// Returns the parser error for malformed markup.
    pub fn with_parse_mode(text: impl Into<String>, mode: ParseMode) -> Result<Self, String> {
        let text = text.into();
        let parsed = crate::parser::parse(&text, mode)?;
        Ok(Self {
            text,
            parse_mode: Some(mode),
            entities: parsed.entities,
            raw: None,
        })
    }

    #[must_use]
    pub fn from_raw(raw: &RawTextWithEntities) -> Self {
        let RawTextWithEntities::TextWithEntities { text, entities } = raw;
        Self {
            text: text.clone(),
            parse_mode: None,
            entities: (!entities.is_empty()).then(|| {
                entities
                    .iter()
                    .map(|entity| MessageEntity::from_raw((**entity).clone()))
                    .collect()
            }),
            raw: Some(Box::new(raw.clone())),
        }
    }

    /// Rebuild the raw constructor, preserving a received `raw`
    /// whole. Hand-built entities that cannot be named in raw TL
    /// surface the entity conversion error instead of being dropped.
    ///
    /// # Errors
    /// Returns the entity conversion error for a hand-built entity
    /// that cannot be named in raw TL.
    pub fn to_raw(&self) -> Result<RawTextWithEntities, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        // Kurigram write() parses through parse_mode when set.
        if let Some(mode) = self.parse_mode {
            let parsed = crate::parser::parse(&self.text, mode)?;
            let entities = parsed
                .entities
                .iter()
                .flatten()
                .map(|entity| entity.to_raw().map(Box::new))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(RawTextWithEntities::TextWithEntities {
                text: parsed.message,
                entities,
            });
        }
        let entities = self
            .entities
            .iter()
            .flatten()
            .map(|entity| entity.to_raw().map(Box::new))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(RawTextWithEntities::TextWithEntities {
            text: self.text.clone(),
            entities,
        })
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty() && self.entities.as_ref().is_none_or(Vec::is_empty)
    }
}

/// Kurigram's `MessageContent`: required media `type` plus every
/// media field, parsed from the raw constructor in `from_media`.
#[derive(Debug, Clone, PartialEq)]
pub struct MessageContent {
    pub media_type: MessageMediaType,
    pub photo: Option<Photo>,
    pub document: Option<Document>,
    pub animation: Option<Animation>,
    pub audio: Option<Audio>,
    pub voice: Option<Voice>,
    pub video: Option<Video>,
    pub video_note: Option<VideoNote>,
    pub sticker: Option<Sticker>,
    pub contact: Option<Contact>,
    pub location: Option<Location>,
    pub venue: Option<Venue>,
    pub game: Option<Game>,
    pub invoice: Option<Invoice>,
    pub poll: Option<Poll>,
    pub dice: Option<Dice>,
    pub web_page: Option<WebPage>,
    pub giveaway: Option<Giveaway>,
    pub giveaway_winners: Option<GiveawayWinners>,
    pub paid_media: Option<PaidMediaInfo>,
    pub checklist: Option<Checklist>,
    pub story: Option<Story>,
}

impl Default for MessageContent {
    fn default() -> Self {
        Self {
            media_type: MessageMediaType::Unsupported,
            photo: None,
            document: None,
            animation: None,
            audio: None,
            voice: None,
            video: None,
            video_note: None,
            sticker: None,
            contact: None,
            location: None,
            venue: None,
            game: None,
            invoice: None,
            poll: None,
            dice: None,
            web_page: None,
            giveaway: None,
            giveaway_winners: None,
            paid_media: None,
            checklist: None,
            story: None,
        }
    }
}

impl MessageContent {
    /// Parse every media field from the raw constructor, mirroring
    /// Kurigram's dispatch. Empty/unsupported media yields the
    /// UNSUPPORTED default with no fields.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One arm per raw media constructor.
    pub fn from_media(raw: &RawMessageMedia) -> Self {
        let mut content = Self::default();
        match raw {
            RawMessageMedia::MessageMediaEmpty
            | RawMessageMedia::MessageMediaUnsupported
            | RawMessageMedia::MessageMediaVideoStream { .. }
            | RawMessageMedia::MessageMediaWidget { .. } => {}
            RawMessageMedia::MessageMediaPhoto {
                live_photo,
                photo,
                ttl_seconds,
                ..
            } => {
                content.media_type = if *live_photo {
                    MessageMediaType::LivePhoto
                } else {
                    MessageMediaType::Photo
                };
                content.photo = photo
                    .as_deref()
                    .and_then(|photo| Photo::from_raw(photo.clone(), *ttl_seconds));
            }
            RawMessageMedia::MessageMediaDocument {
                document,
                alt_documents,
                video_cover,
                video_timestamp,
                ttl_seconds,
                ..
            } => {
                if let Some(document) = document.as_deref() {
                    content.parse_document(
                        document.clone(),
                        *ttl_seconds,
                        video_cover.as_deref().cloned(),
                        *video_timestamp,
                        alt_documents
                            .as_ref()
                            .map(|docs| docs.iter().map(|doc| (**doc).clone()).collect()),
                    );
                }
            }
            RawMessageMedia::MessageMediaWebPage { .. } => {
                content.media_type = MessageMediaType::WebPage;
                content.web_page = WebPage::from_media(raw);
            }
            RawMessageMedia::MessageMediaGeo { .. }
            | RawMessageMedia::MessageMediaGeoLive { .. } => {
                content.media_type = MessageMediaType::Location;
                content.location = Location::from_media(raw);
            }
            RawMessageMedia::MessageMediaContact { .. } => {
                content.media_type = MessageMediaType::Contact;
                content.contact = Contact::from_media(raw);
            }
            RawMessageMedia::MessageMediaVenue { .. } => {
                content.media_type = MessageMediaType::Venue;
                content.venue = Venue::from_media(raw);
            }
            RawMessageMedia::MessageMediaGame { .. } => {
                content.media_type = MessageMediaType::Game;
                content.game = Game::from_media(raw);
            }
            RawMessageMedia::MessageMediaInvoice { .. } => {
                content.media_type = MessageMediaType::Invoice;
                content.invoice = Invoice::from_media(raw);
            }
            RawMessageMedia::MessageMediaPoll { .. } => {
                content.media_type = MessageMediaType::Poll;
                content.poll = Poll::from_media(raw);
            }
            RawMessageMedia::MessageMediaDice { .. } => {
                content.media_type = MessageMediaType::Dice;
                content.dice = Dice::from_media(raw);
            }
            RawMessageMedia::MessageMediaStory { .. } => {
                content.media_type = MessageMediaType::Story;
                content.story = Story::from_media(raw);
            }
            RawMessageMedia::MessageMediaGiveaway { .. } => {
                content.media_type = MessageMediaType::Giveaway;
                content.giveaway = Giveaway::from_media(raw);
            }
            RawMessageMedia::MessageMediaGiveawayResults { .. } => {
                content.media_type = MessageMediaType::GiveawayWinners;
                content.giveaway_winners = GiveawayWinners::from_media(raw);
            }
            RawMessageMedia::MessageMediaPaidMedia { .. } => {
                content.media_type = MessageMediaType::PaidMedia;
                content.paid_media = PaidMediaInfo::from_media(raw);
            }
            RawMessageMedia::MessageMediaToDo { .. } => {
                content.media_type = MessageMediaType::Checklist;
                content.checklist = Checklist::from_media(raw);
            }
        }
        content
    }

    fn parse_document(
        &mut self,
        document: RawDocument,
        ttl_seconds: Option<i32>,
        video_cover: Option<mgngram_tl::generated::types::Photo>,
        video_timestamp: Option<i32>,
        alt_documents: Option<Vec<RawDocument>>,
    ) {
        let RawDocument::Document { attributes, .. } = &document else {
            return;
        };
        let has = |predicate: fn(&RawDocumentAttribute) -> bool| {
            attributes.iter().any(|attribute| predicate(attribute))
        };
        let video_round = attributes.iter().any(|attribute| {
            matches!(
                &**attribute,
                RawDocumentAttribute::DocumentAttributeVideo {
                    round_message: true,
                    ..
                }
            )
        });
        if has(|a| matches!(a, RawDocumentAttribute::DocumentAttributeAnimated)) {
            if video_round {
                self.video_note = VideoNote::from_raw(document, ttl_seconds);
                self.media_type = MessageMediaType::VideoNote;
            } else {
                self.animation = Animation::from_raw(document);
                self.media_type = MessageMediaType::Animation;
            }
        } else if has(|a| matches!(a, RawDocumentAttribute::DocumentAttributeSticker { .. })) {
            self.sticker = Sticker::from_raw(document);
            self.media_type = MessageMediaType::Sticker;
        } else if has(|a| matches!(a, RawDocumentAttribute::DocumentAttributeVideo { .. })) {
            if video_round {
                self.video_note = VideoNote::from_raw(document, ttl_seconds);
                self.media_type = MessageMediaType::VideoNote;
            } else {
                self.video = Video::from_raw(
                    document,
                    ttl_seconds,
                    video_cover,
                    video_timestamp,
                    alt_documents,
                );
                self.media_type = MessageMediaType::Video;
            }
        } else if has(|a| matches!(a, RawDocumentAttribute::DocumentAttributeAudio { .. })) {
            let voice = attributes.iter().any(|attribute| {
                matches!(
                    &**attribute,
                    RawDocumentAttribute::DocumentAttributeAudio { voice: true, .. }
                )
            });
            if voice {
                self.voice = Voice::from_raw(document, ttl_seconds);
                self.media_type = MessageMediaType::Voice;
            } else {
                self.audio = Audio::from_raw(document);
                self.media_type = MessageMediaType::Audio;
            }
        } else {
            self.document = Document::from_raw(document);
            self.media_type = MessageMediaType::Document;
        }
    }

    #[must_use]
    pub fn has_media(&self) -> bool {
        self.media_type != MessageMediaType::Unsupported
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widget_media() -> RawMessageMedia {
        RawMessageMedia::MessageMediaWidget {
            is_copy: true,
            can_query: true,
            background_query: false,
            width: 320,
            height: 200,
            payload: vec![1, 2, 3],
            public_data: Some("{}".to_owned()),
            public_data_hash: Some(42),
            chat_data: None,
            widget_id: Some(7),
        }
    }

    #[test]
    fn widget_roundtrips_whole_and_absent_stays_absent() {
        let media = widget_media();
        // Corrupt payload: Kurigram _parse returns None overall.
        assert!(Widget::from_media(&media).is_none());
        let mut good = media.clone();
        if let RawMessageMedia::MessageMediaWidget { payload, .. } = &mut good {
            use std::io::Write;
            let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            enc.write_all(b"<i>x</i>").unwrap();
            *payload = enc.finish().unwrap();
        }
        let widget = Widget::from_media(&good).expect("widget");
        assert_eq!(widget.width, Some(320));
        assert_eq!(widget.id.as_deref(), Some("7"));
        assert_eq!(widget.html, "<i>x</i>");
        assert!(widget.is_copy && widget.can_query && !widget.background_query);
        assert_eq!(widget.chat_data, None);
        assert_eq!(widget.raw.as_deref(), Some(&good));
        assert_eq!(widget.to_raw(), good);
        // Hand-built rebuild matches too.
        let mut hand = widget.clone();
        hand.raw = None;
        assert_eq!(hand.to_raw(), good);
    }

    #[test]
    fn widget_html_decompresses_and_zero_dims_are_none() {
        use std::io::Write;
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        enc.write_all(b"<b>hi</b>").unwrap();
        let mut media = widget_media();
        if let RawMessageMedia::MessageMediaWidget {
            payload,
            width,
            height,
            ..
        } = &mut media
        {
            *payload = enc.finish().unwrap();
            *width = 0;
            *height = 0;
        }
        let w = Widget::from_media(&media).unwrap();
        assert_eq!(w.html, "<b>hi</b>");
        assert_eq!((w.width, w.height), (None, None));
        // zlib payload decodes too; empty html and id 0 give None.
        let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        enc.write_all(b"<u>z</u>").unwrap();
        if let RawMessageMedia::MessageMediaWidget {
            payload, widget_id, ..
        } = &mut media
        {
            *payload = enc.finish().unwrap();
            *widget_id = Some(0);
        }
        let w = Widget::from_media(&media).unwrap();
        assert_eq!(w.html, "<u>z</u>");
        assert_eq!(w.id, None);
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        enc.write_all(b"").unwrap();
        if let RawMessageMedia::MessageMediaWidget { payload, .. } = &mut media {
            *payload = enc.finish().unwrap();
        }
        assert!(Widget::from_media(&media).is_none());
    }

    #[test]
    fn formatted_text_roundtrips() {
        let raw = RawTextWithEntities::TextWithEntities {
            text: "hi".to_owned(),
            entities: Vec::new(),
        };
        let formatted = FormattedText::from_raw(&raw);
        assert_eq!(formatted.text, "hi");
        assert_eq!(formatted.to_raw().unwrap(), raw);
        let hand = FormattedText::new("yo", Vec::new());
        assert_eq!(
            hand.to_raw().unwrap(),
            RawTextWithEntities::TextWithEntities {
                text: "yo".to_owned(),
                entities: Vec::new(),
            }
        );
        assert!(FormattedText::default().is_empty());
    }

    #[test]
    fn message_content_parses_fields_and_empty_is_unsupported() {
        let empty = MessageContent::from_media(&RawMessageMedia::MessageMediaEmpty);
        assert_eq!(empty.media_type, MessageMediaType::Unsupported);
        assert!(!empty.has_media());
        let dice = RawMessageMedia::MessageMediaDice {
            value: 4,
            emoticon: "🎲".to_owned(),
            game_outcome: None,
        };
        let content = MessageContent::from_media(&dice);
        assert_eq!(content.media_type, MessageMediaType::Dice);
        assert!(content.has_media());
        assert_eq!(content.dice.expect("dice").value, 4);
    }

    #[test]
    fn formatted_text_parse_mode_writes_entities() {
        let formatted = FormattedText::with_parse_mode("**hi**", ParseMode::Markdown).unwrap();
        assert_eq!(formatted.text, "**hi**");
        assert!(formatted.entities.is_some());
        let raw = formatted.to_raw().unwrap();
        let RawTextWithEntities::TextWithEntities { text, entities } = raw;
        assert_eq!(text, "hi");
        assert_eq!(entities.len(), 1);
        assert_eq!(FormattedText::new("x", Vec::new()).entities, None);
    }
}
