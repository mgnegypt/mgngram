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
use mgngram_tl::generated::types::{
    MessageMedia as RawMessageMedia, TextWithEntities as RawTextWithEntities,
};
use std::io::Read;

/// An HTML widget attached to a message, Kurigram's `Widget`.
#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    /// Kurigram `id`: the widget id as a string.
    pub id: Option<String>,
    /// Kurigram `html`: gzip-decompressed payload, `None` on failure.
    pub html: Option<String>,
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
            id: widget_id.map(|id| id.to_string()),
            html: decompress_html(payload),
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
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(payload)
        .take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut out)
        .ok()?;
    if out.len() > 16 * 1024 * 1024 {
        return None;
    }
    String::from_utf8(out).ok()
}

/// Text with its entities, Kurigram's `FormattedText`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FormattedText {
    pub text: String,
    pub parse_mode: Option<ParseMode>,
    pub entities: Vec<MessageEntity>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawTextWithEntities>>,
}

impl FormattedText {
    #[must_use]
    pub fn new(text: impl Into<String>, entities: Vec<MessageEntity>) -> Self {
        Self {
            text: text.into(),
            parse_mode: None,
            entities,
            raw: None,
        }
    }

    #[must_use]
    pub fn from_raw(raw: &RawTextWithEntities) -> Self {
        let RawTextWithEntities::TextWithEntities { text, entities } = raw;
        Self {
            text: text.clone(),
            parse_mode: None,
            entities: entities
                .iter()
                .map(|entity| MessageEntity::from_raw((**entity).clone()))
                .collect(),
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
        let entities = self
            .entities
            .iter()
            .map(|entity| entity.to_raw().map(Box::new))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(RawTextWithEntities::TextWithEntities {
            text: self.text.clone(),
            entities,
        })
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty() && self.entities.is_empty()
    }
}

/// Structured container for a message's attached content,
/// Kurigram's `MessageContent`: the classified media kind plus the
/// caption as formatted text, with the whole raw media constructor
/// preserved so unparsed media roundtrips losslessly.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MessageContent {
    pub media_type: Option<MessageMediaType>,
    pub caption: Option<FormattedText>,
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
    pub widget: Option<Widget>,
    /// Whole raw media constructor as received.
    pub raw: Option<Box<RawMessageMedia>>,
}

impl MessageContent {
    #[must_use]
    pub fn from_media(
        media_type: Option<MessageMediaType>,
        caption: Option<FormattedText>,
        raw: Option<&RawMessageMedia>,
    ) -> Self {
        Self {
            media_type,
            caption,
            widget: raw.and_then(Widget::from_media),
            raw: raw.map(|media| Box::new(media.clone())),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn has_media(&self) -> bool {
        self.raw.is_some() || self.media_type.is_some()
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
        let widget = Widget::from_media(&media).expect("widget");
        assert_eq!(widget.width, Some(320));
        assert_eq!(widget.id.as_deref(), Some("7"));
        assert_eq!(widget.html, None); // payload [1,2,3] is not gzip
        assert!(widget.is_copy && widget.can_query && !widget.background_query);
        assert_eq!(widget.chat_data, None);
        assert_eq!(widget.raw.as_deref(), Some(&media));
        assert_eq!(widget.to_raw(), media);
        // Hand-built rebuild matches too.
        let mut hand = widget.clone();
        hand.raw = None;
        assert_eq!(hand.to_raw(), media);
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
        assert_eq!(w.html.as_deref(), Some("<b>hi</b>"));
        assert_eq!((w.width, w.height), (None, None));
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
    fn message_content_carries_widget_and_raw() {
        let media = widget_media();
        let content = MessageContent::from_media(
            Some(MessageMediaType::Widget),
            Some(FormattedText::new("cap", Vec::new())),
            Some(&media),
        );
        assert!(content.has_media());
        assert_eq!(content.widget.expect("widget").id.as_deref(), Some("7"));
        assert_eq!(content.raw.as_deref(), Some(&media));
        assert!(!MessageContent::default().has_media());
    }
}
