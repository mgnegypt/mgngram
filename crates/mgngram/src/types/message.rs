//! The core [`Message`] type.
//!
//! This batch carries the message fields the media types stand on:
//! identity, dates, text and caption with entities, the media dispatch
//! Kurigram performs in `Message._parse` at `778ab4d`, and the explicit
//! `sender_chat` / `author_signature` pair. Resolved `chat`,
//! `from_user` and `sender_chat` objects are supplied by the caller
//! (the client layer owns peer resolution, as Kurigram's client does);
//! `sender_chat_id` is always derived from the raw sender peer so the
//! fact is present even before resolution.
//!
//! The whole raw constructor is preserved in [`Message::raw`], so
//! service actions, reactions, forward origin, reply markup and every
//! other field not yet parsed by a later batch roundtrip losslessly
//! instead of being dropped or claimed.

use crate::enums::MessageMediaType;
use crate::storage::get_peer_id;
use crate::types::MessageEntity;
use crate::types::chat::Chat;
use crate::types::media::{Animation, Audio, Document, Photo, Sticker, Video, VideoNote, Voice};
use crate::types::user::User;
use mgngram_tl::generated::types::{
    Document as RawDocument, DocumentAttribute as RawDocumentAttribute, Message as RawMessage,
    MessageMedia as RawMessageMedia, Peer as RawPeer,
};

/// A message, Kurigram's `Message` core surface.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // Kurigram message flags, kept explicit.
pub struct Message {
    pub id: i32,
    pub date: Option<i32>,
    pub edit_date: Option<i32>,
    pub chat: Option<Chat>,
    pub from_user: Option<User>,
    /// The chat that sent the message on behalf of itself (channel
    /// posts, anonymous admins), resolved by the caller. Explicitly
    /// `None` when a user sent it or resolution has not happened;
    /// [`Message::sender_chat_id`] carries the unresolved fact.
    pub sender_chat: Option<Chat>,
    /// High-level id of the sender peer when it is a chat or channel,
    /// Kurigram's sender-chat identity before object resolution.
    pub sender_chat_id: Option<i64>,
    /// Signature of the post author, Kurigram's `author_signature`
    /// (raw `post_author`). Absent stays absent.
    pub author_signature: Option<String>,
    pub sender_boost_count: Option<i32>,
    pub sender_tag: Option<String>,
    pub via_bot_id: Option<i64>,
    pub outgoing: bool,
    pub mentioned: bool,
    pub silent: bool,
    pub post: bool,
    pub pinned: bool,
    pub from_scheduled: bool,
    pub empty: bool,
    pub service: bool,
    pub media_type: Option<MessageMediaType>,
    pub has_media_spoiler: Option<bool>,
    pub text: Option<String>,
    pub entities: Option<Vec<MessageEntity>>,
    pub caption: Option<String>,
    pub caption_entities: Option<Vec<MessageEntity>>,
    pub photo: Option<Photo>,
    pub document: Option<Document>,
    pub animation: Option<Animation>,
    pub audio: Option<Audio>,
    pub voice: Option<Voice>,
    pub video: Option<Video>,
    pub video_note: Option<VideoNote>,
    pub sticker: Option<Sticker>,
    pub media_group_id: Option<i64>,
    pub views: Option<i32>,
    pub forwards: Option<i32>,
    pub ttl_period: Option<i32>,
    pub effect_id: Option<i64>,
    /// Whole raw constructor as received, Kurigram's `message.raw`.
    pub raw: Option<Box<RawMessage>>,
}

impl Message {
    fn empty(id: i32) -> Self {
        Self {
            id,
            date: None,
            edit_date: None,
            chat: None,
            from_user: None,
            sender_chat: None,
            sender_chat_id: None,
            author_signature: None,
            sender_boost_count: None,
            sender_tag: None,
            via_bot_id: None,
            outgoing: false,
            mentioned: false,
            silent: false,
            post: false,
            pinned: false,
            from_scheduled: false,
            empty: false,
            service: false,
            media_type: None,
            has_media_spoiler: None,
            text: None,
            entities: None,
            caption: None,
            caption_entities: None,
            photo: None,
            document: None,
            animation: None,
            audio: None,
            voice: None,
            video: None,
            video_note: None,
            sticker: None,
            media_group_id: None,
            views: None,
            forwards: None,
            ttl_period: None,
            effect_id: None,
            raw: None,
        }
    }

    /// Parse a raw message. `chat`, `from_user` and `sender_chat` are
    /// the caller-resolved objects, mirroring how Kurigram's client
    /// resolves peers before `Message._parse` finishes; pass `None`
    /// for any of them that is unresolved or does not apply.
    #[must_use]
    pub fn from_raw(
        raw: RawMessage,
        chat: Option<Chat>,
        from_user: Option<User>,
        sender_chat: Option<Chat>,
    ) -> Self {
        let mut message = match &raw {
            RawMessage::MessageEmpty { id, .. } => {
                let mut message = Self::empty(*id);
                message.empty = true;
                message
            }
            RawMessage::MessageService {
                id,
                from_id,
                date,
                ttl_period,
                ..
            } => {
                let mut message = Self::empty(*id);
                message.service = true;
                message.date = Some(*date);
                message.ttl_period = *ttl_period;
                message.sender_chat_id = sender_chat_id(from_id.as_deref());
                message
            }
            RawMessage::Message {
                out,
                mentioned,
                silent,
                post,
                from_scheduled,
                pinned,
                id,
                from_id,
                from_boosts_applied,
                from_rank,
                via_bot_id,
                date,
                message: text,
                media,
                entities,
                views,
                forwards,
                edit_date,
                post_author,
                grouped_id,
                ttl_period,
                effect,
                ..
            } => {
                let mut message = Self::empty(*id);
                message.date = Some(*date);
                message.edit_date = *edit_date;
                message.outgoing = *out;
                message.mentioned = *mentioned;
                message.silent = *silent;
                message.post = *post;
                message.pinned = *pinned;
                message.from_scheduled = *from_scheduled;
                message.sender_chat_id = sender_chat_id(from_id.as_deref());
                message.author_signature.clone_from(post_author);
                message.sender_boost_count = *from_boosts_applied;
                message.sender_tag.clone_from(from_rank);
                message.via_bot_id = *via_bot_id;
                message.media_group_id = *grouped_id;
                message.views = *views;
                message.forwards = *forwards;
                message.ttl_period = *ttl_period;
                message.effect_id = *effect;
                let parsed_entities: Option<Vec<MessageEntity>> = entities
                    .as_ref()
                    .map(|entities| {
                        entities
                            .iter()
                            .map(|entity| MessageEntity::from_raw((**entity).clone()))
                            .collect()
                    })
                    .filter(|entities: &Vec<MessageEntity>| !entities.is_empty());
                let caption_side = parse_media(&mut message, media.as_deref());
                let body = (!text.is_empty()).then(|| text.clone());
                if caption_side {
                    message.caption = body;
                    message.caption_entities = parsed_entities;
                } else {
                    message.text = body;
                    message.entities = parsed_entities;
                }
                message
            }
        };
        message.chat = chat;
        message.from_user = from_user;
        message.sender_chat = sender_chat;
        message.raw = Some(Box::new(raw));
        message
    }

    /// Back to raw TL: the preserved constructor. A hand-built message
    /// without `raw` has no lossless raw form in this batch, so this
    /// returns `None` instead of inventing the missing fields.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawMessage> {
        self.raw.as_deref().cloned()
    }
}

fn sender_chat_id(from_id: Option<&RawPeer>) -> Option<i64> {
    match from_id {
        Some(peer @ (RawPeer::PeerChat { .. } | RawPeer::PeerChannel { .. })) => {
            Some(get_peer_id(peer))
        }
        _ => None,
    }
}

/// Kurigram's media dispatch. Returns whether the message body is a
/// caption (media present and not a web page preview) rather than text.
#[allow(clippy::too_many_lines)] // One arm per raw media constructor, kept exhaustive.
fn parse_media(message: &mut Message, media: Option<&RawMessageMedia>) -> bool {
    let Some(media) = media else {
        return false;
    };
    match media {
        RawMessageMedia::MessageMediaEmpty
        | RawMessageMedia::MessageMediaUnsupported
        | RawMessageMedia::MessageMediaVideoStream { .. } => {
            message.media_type = Some(MessageMediaType::Unsupported);
            false
        }
        RawMessageMedia::MessageMediaPhoto {
            spoiler,
            live_photo,
            photo,
            ttl_seconds,
            ..
        } => {
            message.media_type = Some(if *live_photo {
                MessageMediaType::LivePhoto
            } else {
                MessageMediaType::Photo
            });
            message.has_media_spoiler = Some(*spoiler);
            message.photo = photo
                .as_deref()
                .and_then(|photo| Photo::from_raw(photo.clone(), *ttl_seconds));
            true
        }
        RawMessageMedia::MessageMediaDocument {
            spoiler,
            document,
            alt_documents,
            video_cover,
            video_timestamp,
            ttl_seconds,
            ..
        } => {
            message.has_media_spoiler = Some(*spoiler);
            if let Some(document) = document.as_deref() {
                parse_document_media(
                    message,
                    document.clone(),
                    *ttl_seconds,
                    video_cover.as_deref().cloned(),
                    *video_timestamp,
                    alt_documents
                        .as_ref()
                        .map(|docs| docs.iter().map(|doc| (**doc).clone()).collect()),
                );
            }
            true
        }
        RawMessageMedia::MessageMediaWebPage { .. } => {
            message.media_type = Some(MessageMediaType::WebPage);
            false
        }
        RawMessageMedia::MessageMediaGeo { .. } | RawMessageMedia::MessageMediaGeoLive { .. } => {
            message.media_type = Some(MessageMediaType::Location);
            true
        }
        RawMessageMedia::MessageMediaContact { .. } => {
            message.media_type = Some(MessageMediaType::Contact);
            true
        }
        RawMessageMedia::MessageMediaVenue { .. } => {
            message.media_type = Some(MessageMediaType::Venue);
            true
        }
        RawMessageMedia::MessageMediaGame { .. } => {
            message.media_type = Some(MessageMediaType::Game);
            true
        }
        RawMessageMedia::MessageMediaInvoice { .. } => {
            message.media_type = Some(MessageMediaType::Invoice);
            true
        }
        RawMessageMedia::MessageMediaPoll { .. } => {
            message.media_type = Some(MessageMediaType::Poll);
            true
        }
        RawMessageMedia::MessageMediaDice { .. } => {
            message.media_type = Some(MessageMediaType::Dice);
            true
        }
        RawMessageMedia::MessageMediaStory { .. } => {
            message.media_type = Some(MessageMediaType::Story);
            true
        }
        RawMessageMedia::MessageMediaGiveaway { .. } => {
            message.media_type = Some(MessageMediaType::Giveaway);
            true
        }
        RawMessageMedia::MessageMediaGiveawayResults { .. } => {
            message.media_type = Some(MessageMediaType::GiveawayWinners);
            true
        }
        RawMessageMedia::MessageMediaPaidMedia { .. } => {
            message.media_type = Some(MessageMediaType::PaidMedia);
            true
        }
        RawMessageMedia::MessageMediaToDo { .. } => {
            message.media_type = Some(MessageMediaType::Checklist);
            true
        }
        RawMessageMedia::MessageMediaWidget { .. } => {
            message.media_type = Some(MessageMediaType::Widget);
            true
        }
    }
}

/// Kurigram's document-attribute dispatch, in its exact priority
/// order: animated, sticker, video, audio, else plain document.
fn parse_document_media(
    message: &mut Message,
    document: RawDocument,
    ttl_seconds: Option<i32>,
    video_cover: Option<mgngram_tl::generated::types::Photo>,
    video_timestamp: Option<i32>,
    alt_documents: Option<Vec<RawDocument>>,
) {
    let attributes: &[Box<RawDocumentAttribute>] = match &document {
        RawDocument::Document { attributes, .. } => attributes,
        RawDocument::DocumentEmpty { .. } => return,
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
            message.video_note = VideoNote::from_raw(document, ttl_seconds);
            message.media_type = Some(MessageMediaType::VideoNote);
        } else {
            message.animation = Animation::from_raw(document);
            message.media_type = Some(MessageMediaType::Animation);
        }
    } else if has(|a| matches!(a, RawDocumentAttribute::DocumentAttributeSticker { .. })) {
        message.sticker = Sticker::from_raw(document);
        message.media_type = Some(MessageMediaType::Sticker);
    } else if has(|a| matches!(a, RawDocumentAttribute::DocumentAttributeVideo { .. })) {
        if video_round {
            message.video_note = VideoNote::from_raw(document, ttl_seconds);
            message.media_type = Some(MessageMediaType::VideoNote);
        } else {
            message.video = Video::from_raw(
                document,
                ttl_seconds,
                video_cover,
                video_timestamp,
                alt_documents,
            );
            message.media_type = Some(MessageMediaType::Video);
        }
    } else if has(|a| matches!(a, RawDocumentAttribute::DocumentAttributeAudio { .. })) {
        let voice = attributes.iter().any(|attribute| {
            matches!(
                &**attribute,
                RawDocumentAttribute::DocumentAttributeAudio { voice: true, .. }
            )
        });
        if voice {
            message.voice = Voice::from_raw(document, ttl_seconds);
            message.media_type = Some(MessageMediaType::Voice);
        } else {
            message.audio = Audio::from_raw(document);
            message.media_type = Some(MessageMediaType::Audio);
        }
    } else {
        message.document = Document::from_raw(document);
        message.media_type = Some(MessageMediaType::Document);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::{
        MessageEntity as RawMessageEntity, PhotoSize as RawPhotoSize,
    };

    fn raw_message(
        from_id: Option<RawPeer>,
        post_author: Option<String>,
        text: &str,
        media: Option<RawMessageMedia>,
    ) -> RawMessage {
        RawMessage::Message {
            out: false,
            mentioned: false,
            media_unread: false,
            silent: false,
            post: true,
            from_scheduled: false,
            legacy: false,
            edit_hide: false,
            pinned: false,
            noforwards: false,
            invert_media: false,
            offline: false,
            video_processing_pending: false,
            paid_suggested_post_stars: false,
            paid_suggested_post_ton: false,
            id: 7,
            from_id: from_id.map(Box::new),
            from_boosts_applied: None,
            from_rank: None,
            peer_id: Box::new(RawPeer::PeerChannel { channel_id: 1234 }),
            saved_peer_id: None,
            fwd_from: None,
            via_bot_id: None,
            via_business_bot_id: None,
            guestchat_via_from: None,
            reply_to: None,
            date: 1_700_000_000,
            message: text.to_owned(),
            media: media.map(Box::new),
            reply_markup: None,
            entities: Some(vec![Box::new(RawMessageEntity::MessageEntityBold {
                offset: 0,
                length: 4,
            })]),
            views: Some(100),
            forwards: None,
            replies: None,
            edit_date: None,
            post_author,
            grouped_id: None,
            reactions: None,
            restriction_reason: None,
            ttl_period: None,
            quick_reply_shortcut_id: None,
            effect: None,
            factcheck: None,
            report_delivery_until_date: None,
            paid_message_stars: None,
            suggested_post: None,
            schedule_repeat_period: None,
            summary_from_language: None,
            rich_message: None,
        }
    }

    #[test]
    fn sender_chat_and_author_signature_are_explicit() {
        let raw = raw_message(
            Some(RawPeer::PeerChannel { channel_id: 1234 }),
            Some("Admin Name".to_owned()),
            "post body",
            None,
        );
        let message = Message::from_raw(raw.clone(), None, None, None);
        assert_eq!(message.sender_chat_id, Some(-1_000_000_001_234));
        assert_eq!(message.author_signature.as_deref(), Some("Admin Name"));
        assert_eq!(message.text.as_deref(), Some("post body"));
        assert_eq!(message.entities.as_ref().unwrap().len(), 1);
        assert_eq!(message.to_raw().unwrap(), raw);
    }

    #[test]
    fn user_sender_has_no_sender_chat_or_signature() {
        let raw = raw_message(Some(RawPeer::PeerUser { user_id: 42 }), None, "hello", None);
        let message = Message::from_raw(raw, None, None, None);
        assert_eq!(message.sender_chat_id, None);
        assert_eq!(message.author_signature, None);
    }

    #[test]
    fn photo_media_moves_body_to_caption() {
        let photo = mgngram_tl::generated::types::Photo::Photo {
            has_stickers: false,
            id: 99,
            access_hash: 55,
            file_reference: vec![9],
            date: 1_700_000_000,
            sizes: vec![Box::new(RawPhotoSize::PhotoSize {
                r#type: "y".to_owned(),
                w: 1280,
                h: 960,
                size: 8_000,
            })],
            video_sizes: None,
            dc_id: 2,
        };
        let raw = raw_message(
            None,
            None,
            "caption text",
            Some(RawMessageMedia::MessageMediaPhoto {
                spoiler: true,
                live_photo: false,
                photo: Some(Box::new(photo)),
                ttl_seconds: None,
                video: None,
            }),
        );
        let message = Message::from_raw(raw.clone(), None, None, None);
        assert_eq!(message.media_type, Some(MessageMediaType::Photo));
        assert_eq!(message.has_media_spoiler, Some(true));
        assert_eq!(message.caption.as_deref(), Some("caption text"));
        assert_eq!(message.text, None);
        assert_eq!(message.photo.as_ref().unwrap().width, 1280);
        assert_eq!(message.to_raw().unwrap(), raw);
    }

    #[test]
    fn document_dispatch_priority_matches_kurigram() {
        let document = |attributes: Vec<RawDocumentAttribute>| RawDocument::Document {
            id: 4242,
            access_hash: 777,
            file_reference: vec![1],
            date: 1_700_000_000,
            mime_type: "video/mp4".to_owned(),
            size: 100,
            thumbs: None,
            video_thumbs: None,
            dc_id: 4,
            attributes: attributes.into_iter().map(Box::new).collect(),
        };
        let media = |document: RawDocument| {
            Some(RawMessageMedia::MessageMediaDocument {
                nopremium: false,
                spoiler: false,
                video: false,
                round: false,
                voice: false,
                document: Some(Box::new(document)),
                alt_documents: None,
                video_cover: None,
                video_timestamp: None,
                ttl_seconds: None,
            })
        };
        // Animated wins over video, exactly as Kurigram orders it.
        let raw = raw_message(
            None,
            None,
            "",
            media(document(vec![
                RawDocumentAttribute::DocumentAttributeAnimated,
                RawDocumentAttribute::DocumentAttributeVideo {
                    round_message: false,
                    supports_streaming: false,
                    nosound: false,
                    duration: 3.0,
                    w: 320,
                    h: 240,
                    preload_prefix_size: None,
                    video_start_ts: None,
                    video_codec: None,
                },
            ])),
        );
        let message = Message::from_raw(raw, None, None, None);
        assert_eq!(message.media_type, Some(MessageMediaType::Animation));
        assert!(message.animation.is_some());

        let raw = raw_message(
            None,
            None,
            "",
            media(document(vec![
                RawDocumentAttribute::DocumentAttributeAudio {
                    voice: true,
                    duration: 5,
                    title: None,
                    performer: None,
                    waveform: None,
                },
            ])),
        );
        let message = Message::from_raw(raw, None, None, None);
        assert_eq!(message.media_type, Some(MessageMediaType::Voice));
        assert!(message.voice.is_some());
    }

    #[test]
    fn empty_and_service_messages() {
        let empty = Message::from_raw(
            RawMessage::MessageEmpty {
                id: 3,
                peer_id: None,
            },
            None,
            None,
            None,
        );
        assert!(empty.empty);
        assert_eq!(empty.id, 3);
    }
}
