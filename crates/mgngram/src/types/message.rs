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
//! The interaction surface (forward origin, reply header, quote,
//! external reply, reactions, reply markup), ephemeral messages,
//! and service actions are parsed explicitly. The whole raw
//! constructor is preserved in [`Message::raw`], so nested service
//! types and remaining media not yet parsed by a later batch
//! roundtrip losslessly instead of being dropped or claimed.

use crate::enums::{MessageMediaType, MessageServiceType};
use crate::storage::get_peer_id;
use crate::types::MessageEntity;
use crate::types::chat::Chat;
use crate::types::content::{FormattedText, MessageContent, Widget};
use crate::types::interaction::{
    ExternalReplyInfo, LinkPreviewOptions, MessageOrigin, MessageReactions, ReplyMarkup, TextQuote,
};
use crate::types::media::{Animation, Audio, Document, Photo, Sticker, Video, VideoNote, Voice};
use crate::types::media_extra::{Contact, Dice, Game, Invoice, Location, Poll, Venue, WebPage};
use crate::types::media_extra2::{Checklist, Giveaway, GiveawayWinners, PaidMediaInfo};
use crate::types::service::ServiceAction;
use crate::types::user::User;
use mgngram_tl::generated::types::{
    Document as RawDocument, DocumentAttribute as RawDocumentAttribute,
    EphemeralMessage as RawEphemeralMessage, Message as RawMessage,
    MessageMedia as RawMessageMedia, MessageReplyHeader as RawMessageReplyHeader, Peer as RawPeer,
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
    /// Kurigram's `service` enumeration for service messages.
    pub service_type: Option<MessageServiceType>,
    /// Parsed service action with its explicit core fields.
    pub service_action: Option<ServiceAction>,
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
    pub media_content: Option<MessageContent>,
    pub media_group_id: Option<i64>,
    pub views: Option<i32>,
    pub forwards: Option<i32>,
    pub ttl_period: Option<i32>,
    pub effect_id: Option<i64>,
    pub forward_origin: Option<MessageOrigin>,
    pub automatic_forward: bool,
    pub from_offline: bool,
    pub show_caption_above_media: bool,
    pub edit_hidden: bool,
    pub has_protected_content: bool,
    pub legacy: bool,
    pub unread_media: bool,
    pub topic_message: bool,
    pub message_thread_id: Option<i32>,
    pub reply_to_message_id: Option<i32>,
    pub reply_to_top_message_id: Option<i32>,
    pub reply_to_story_id: Option<i32>,
    pub reply_to_story_user_id: Option<i64>,
    pub reply_to_poll_option_id: Option<String>,
    pub reply_to_checklist_task_id: Option<i32>,
    pub quote: Option<TextQuote>,
    pub external_reply: Option<ExternalReplyInfo>,
    pub link_preview_options: Option<LinkPreviewOptions>,
    pub reactions: Option<MessageReactions>,
    pub reply_markup: Option<ReplyMarkup>,
    /// Ephemeral message identifier; `id` stays 0 for ephemeral
    /// messages, exactly as Kurigram parses them.
    pub ephemeral_message_id: Option<i32>,
    pub receiver_user: Option<User>,
    pub receiver_user_id: Option<i64>,
    /// Whole raw constructor as received, Kurigram's `message.raw`.
    pub raw: Option<Box<RawMessage>>,
    /// Whole raw ephemeral constructor as received.
    pub raw_ephemeral: Option<Box<RawEphemeralMessage>>,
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
            service_type: None,
            service_action: None,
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
            widget: None,
            media_content: None,
            media_group_id: None,
            views: None,
            forwards: None,
            ttl_period: None,
            effect_id: None,
            forward_origin: None,
            automatic_forward: false,
            from_offline: false,
            show_caption_above_media: false,
            edit_hidden: false,
            has_protected_content: false,
            legacy: false,
            unread_media: false,
            topic_message: false,
            message_thread_id: None,
            reply_to_message_id: None,
            reply_to_top_message_id: None,
            reply_to_story_id: None,
            reply_to_story_user_id: None,
            reply_to_poll_option_id: None,
            reply_to_checklist_task_id: None,
            quote: None,
            external_reply: None,
            link_preview_options: None,
            reactions: None,
            reply_markup: None,
            ephemeral_message_id: None,
            receiver_user: None,
            receiver_user_id: None,
            raw: None,
            raw_ephemeral: None,
        }
    }

    /// Parse a raw message. `chat`, `from_user` and `sender_chat` are
    /// the caller-resolved objects, mirroring how Kurigram's client
    /// resolves peers before `Message._parse` finishes; pass `None`
    /// for any of them that is unresolved or does not apply.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One arm per raw constructor, kept exhaustive.
    pub fn from_raw(
        raw: RawMessage,
        chat: Option<Chat>,
        from_user: Option<User>,
        sender_chat: Option<Chat>,
    ) -> Self {
        let chat_type = chat.as_ref().map(|chat| chat.chat_type);
        let mut message = match &raw {
            RawMessage::MessageEmpty { id, .. } => {
                let mut message = Self::empty(*id);
                message.empty = true;
                message
            }
            RawMessage::MessageService {
                out,
                mentioned,
                media_unread,
                silent,
                post,
                legacy,
                id,
                from_id,
                reply_to,
                date,
                action,
                reactions,
                ttl_period,
                ..
            } => {
                let mut message = Self::empty(*id);
                message.service = true;
                let from_user_id = match from_id.as_deref() {
                    Some(RawPeer::PeerUser { user_id }) => Some(*user_id),
                    _ => None,
                };
                let service_action =
                    ServiceAction::from_raw((**action).clone(), chat_type, from_user_id);
                message.service_type = Some(service_action.service_type);
                if let Some(text) = &service_action.custom_action_text {
                    message.text = Some(text.clone());
                }
                message.service_action = Some(service_action);
                message.date = Some(*date);
                message.ttl_period = *ttl_period;
                message.outgoing = *out;
                message.mentioned = *mentioned;
                message.unread_media = *media_unread;
                message.silent = *silent;
                message.post = *post;
                message.legacy = *legacy;
                message.sender_chat_id = sender_chat_id(from_id.as_deref());
                if let Some(reply_to) = reply_to.as_deref() {
                    parse_reply_header(&mut message, reply_to);
                }
                message.reactions = reactions
                    .as_deref()
                    .and_then(|reactions| MessageReactions::from_raw(reactions.clone()).ok());
                message
            }
            RawMessage::Message {
                out,
                mentioned,
                media_unread,
                silent,
                post,
                from_scheduled,
                legacy,
                edit_hide,
                pinned,
                noforwards,
                invert_media,
                offline,
                id,
                from_id,
                from_boosts_applied,
                from_rank,
                fwd_from,
                via_bot_id,
                reply_to,
                date,
                message: text,
                media,
                reply_markup,
                entities,
                views,
                forwards,
                edit_date,
                post_author,
                grouped_id,
                reactions,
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
                message.unread_media = *media_unread;
                message.legacy = *legacy;
                message.edit_hidden = *edit_hide;
                message.has_protected_content = *noforwards;
                message.show_caption_above_media = *invert_media;
                message.from_offline = *offline;
                if let Some(fwd_from) = fwd_from.as_deref() {
                    message.forward_origin = MessageOrigin::from_raw(fwd_from.clone());
                    // Kurigram marks automatic_forward only when the
                    // saved-from chat is a non-megagroup channel; that
                    // needs the resolved chat, so the raw fact stays in
                    // forward_origin.raw and the flag is set by the
                    // client layer, never guessed here.
                }
                if let Some(reply_to) = reply_to.as_deref() {
                    parse_reply_header(&mut message, reply_to);
                }
                message.reactions = reactions
                    .as_deref()
                    .and_then(|reactions| MessageReactions::from_raw(reactions.clone()).ok());
                message.reply_markup = reply_markup
                    .as_deref()
                    .map(|markup| ReplyMarkup::from_raw(markup.clone()));
                message.link_preview_options = LinkPreviewOptions::from_media(
                    media.as_deref(),
                    first_url(text),
                    Some(*invert_media),
                );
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
                let raw_media = media.as_deref().cloned();
                let body = (!text.is_empty()).then(|| text.clone());
                if caption_side {
                    message.caption = body;
                    message.caption_entities = parsed_entities;
                } else {
                    message.text = body;
                    message.entities = parsed_entities;
                }
                if raw_media.is_some() {
                    let caption = message.caption.clone().map(|text| {
                        FormattedText::new(
                            text,
                            message.caption_entities.clone().unwrap_or_default(),
                        )
                    });
                    message.media_content =
                        Some(content_from_message(&message, caption, raw_media.as_ref()));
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

    /// Parse a raw ephemeral message, Kurigram
    /// `_parse_ephemeral_message`: `id` is 0, the real identifier is
    /// `ephemeral_message_id`, and the receiver is explicit.
    #[must_use]
    pub fn from_ephemeral_raw(
        raw: RawEphemeralMessage,
        chat: Option<Chat>,
        from_user: Option<User>,
        sender_chat: Option<Chat>,
        receiver_user: Option<User>,
    ) -> Self {
        let RawEphemeralMessage::EphemeralMessage {
            out,
            invert_media,
            noforwards,
            id,
            from_id,
            receiver_id,
            top_msg_id,
            date,
            message: text,
            entities,
            media,
            reply_markup,
            reply_to,
            ..
        } = &raw;
        let mut message = Self::empty(0);
        message.ephemeral_message_id = Some(*id);
        message.date = Some(*date);
        message.outgoing = *out;
        message.show_caption_above_media = *invert_media;
        message.has_protected_content = *noforwards;
        message.sender_chat_id = sender_chat_id(Some(from_id));
        message.receiver_user_id = Some(*receiver_id);
        message.message_thread_id = *top_msg_id;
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
        let raw_media = media.as_deref().cloned();
        let body = (!text.is_empty()).then(|| text.clone());
        if caption_side {
            message.caption = body;
            message.caption_entities = parsed_entities;
        } else {
            message.text = body;
            message.entities = parsed_entities;
        }
        if raw_media.is_some() {
            let caption = message.caption.clone().map(|text| {
                FormattedText::new(text, message.caption_entities.clone().unwrap_or_default())
            });
            message.media_content =
                Some(content_from_message(&message, caption, raw_media.as_ref()));
        }
        message.link_preview_options =
            LinkPreviewOptions::from_media(media.as_deref(), first_url(text), None);
        message.reply_markup = reply_markup
            .as_deref()
            .map(|markup| ReplyMarkup::from_raw(markup.clone()));
        if let Some(reply_to) = reply_to.as_deref() {
            parse_reply_header(&mut message, reply_to);
        }
        message.chat = chat;
        message.from_user = from_user;
        message.sender_chat = sender_chat;
        message.receiver_user = receiver_user;
        message.raw_ephemeral = Some(Box::new(raw));
        message
    }

    /// Back to the raw ephemeral constructor, when parsed from one.
    #[must_use]
    pub fn to_ephemeral_raw(&self) -> Option<RawEphemeralMessage> {
        self.raw_ephemeral.as_deref().cloned()
    }
}

/// Kurigram `__parse_reply`: reply ids, forum thread derivation,
/// quote and external reply from the reply header.
fn parse_reply_header(message: &mut Message, reply_to: &RawMessageReplyHeader) {
    match reply_to {
        RawMessageReplyHeader::MessageReplyHeader {
            forum_topic,
            reply_to_msg_id,
            reply_to_top_id,
            todo_item_id,
            poll_option,
            ..
        } => {
            message.reply_to_message_id = *reply_to_msg_id;
            message.reply_to_top_message_id = *reply_to_top_id;
            message.reply_to_checklist_task_id = *todo_item_id;
            // Kurigram decodes strictly; invalid UTF-8 stays absent
            // here and preserved whole in the raw constructor.
            message.reply_to_poll_option_id = poll_option
                .as_ref()
                .and_then(|bytes| String::from_utf8(bytes.clone()).ok());
            if *forum_topic {
                message.topic_message = true;
                message.message_thread_id = Some(
                    reply_to_top_id
                        .filter(|id| *id != 0)
                        .or_else(|| reply_to_msg_id.filter(|id| *id != 0))
                        .unwrap_or(1),
                );
            }
            message.quote = TextQuote::from_reply_header(reply_to);
            message.external_reply = ExternalReplyInfo::from_reply_header(reply_to);
        }
        RawMessageReplyHeader::MessageReplyStoryHeader { peer, story_id } => {
            message.reply_to_story_id = Some(*story_id);
            message.reply_to_story_user_id = Some(get_peer_id(peer));
        }
    }
}

/// First URL in text, Kurigram `get_first_url` shape: scheme, dotted
/// host, then path characters.
fn first_url(text: &str) -> Option<String> {
    for scheme in ["https://", "http://"] {
        let mut start = 0;
        while let Some(found) = text[start..].find(scheme) {
            let begin = start + found;
            let rest = &text[begin + scheme.len()..];
            let host_len = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.'))
                .unwrap_or(rest.len());
            let host = &rest[..host_len];
            if host.contains('.') && !host.starts_with('.') && !host.ends_with('.') {
                let tail = &rest[host_len..];
                let tail_len = tail
                    .find(|c: char| {
                        !(c.is_ascii_alphanumeric()
                            || matches!(
                                c,
                                '.' | ','
                                    | '@'
                                    | '?'
                                    | '^'
                                    | '='
                                    | '%'
                                    | '&'
                                    | ':'
                                    | '/'
                                    | '~'
                                    | '+'
                                    | '#'
                                    | '-'
                            ))
                    })
                    .unwrap_or(tail.len());
                let mut url = format!("{scheme}{host}{}", &tail[..tail_len]);
                while url.ends_with(['.', ',']) {
                    url.pop();
                }
                return Some(url);
            }
            start = begin + scheme.len();
        }
    }
    None
}

/// Media dispatch for external replies, reusing the message media
/// classification and the batch 2 media types.
pub(crate) fn parse_external_media(info: &mut ExternalReplyInfo, media: &RawMessageMedia) {
    let mut probe = Message::empty(0);
    parse_media(&mut probe, Some(media));
    info.media_type = probe.media_type;
    info.has_media_spoiler = probe.has_media_spoiler;
    info.photo = probe.photo;
    info.document = probe.document;
    info.animation = probe.animation;
    info.audio = probe.audio;
    info.voice = probe.voice;
    info.video = probe.video;
    info.video_note = probe.video_note;
    info.sticker = probe.sticker;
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
            message.web_page = WebPage::from_media(media);
            false
        }
        RawMessageMedia::MessageMediaGeo { .. } | RawMessageMedia::MessageMediaGeoLive { .. } => {
            message.media_type = Some(MessageMediaType::Location);
            message.location = Location::from_media(media);
            true
        }
        RawMessageMedia::MessageMediaContact { .. } => {
            message.media_type = Some(MessageMediaType::Contact);
            message.contact = Contact::from_media(media);
            true
        }
        RawMessageMedia::MessageMediaVenue { .. } => {
            message.media_type = Some(MessageMediaType::Venue);
            message.venue = Venue::from_media(media);
            true
        }
        RawMessageMedia::MessageMediaGame { .. } => {
            message.media_type = Some(MessageMediaType::Game);
            message.game = Game::from_media(media);
            true
        }
        RawMessageMedia::MessageMediaInvoice { .. } => {
            message.media_type = Some(MessageMediaType::Invoice);
            message.invoice = Invoice::from_media(media);
            true
        }
        RawMessageMedia::MessageMediaPoll { .. } => {
            message.media_type = Some(MessageMediaType::Poll);
            message.poll = Poll::from_media(media);
            true
        }
        RawMessageMedia::MessageMediaDice { .. } => {
            message.media_type = Some(MessageMediaType::Dice);
            message.dice = Dice::from_media(media);
            true
        }
        RawMessageMedia::MessageMediaStory { .. } => {
            message.media_type = Some(MessageMediaType::Story);
            true
        }
        RawMessageMedia::MessageMediaGiveaway { .. } => {
            message.media_type = Some(MessageMediaType::Giveaway);
            message.giveaway = Giveaway::from_media(media);
            true
        }
        RawMessageMedia::MessageMediaGiveawayResults { .. } => {
            message.media_type = Some(MessageMediaType::GiveawayWinners);
            message.giveaway_winners = GiveawayWinners::from_media(media);
            true
        }
        RawMessageMedia::MessageMediaPaidMedia { .. } => {
            message.media_type = Some(MessageMediaType::PaidMedia);
            message.paid_media = PaidMediaInfo::from_media(media);
            true
        }
        RawMessageMedia::MessageMediaToDo { .. } => {
            message.media_type = Some(MessageMediaType::Checklist);
            message.checklist = Checklist::from_media(media);
            true
        }
        RawMessageMedia::MessageMediaWidget { .. } => {
            message.media_type = Some(MessageMediaType::Widget);
            message.widget = Widget::from_media(media);
            true
        }
    }
}

fn content_from_message(
    message: &Message,
    caption: Option<FormattedText>,
    raw: Option<&RawMessageMedia>,
) -> MessageContent {
    let mut content = MessageContent::from_media(message.media_type, caption, raw);
    content.photo.clone_from(&message.photo);
    content.document.clone_from(&message.document);
    content.animation.clone_from(&message.animation);
    content.audio.clone_from(&message.audio);
    content.voice.clone_from(&message.voice);
    content.video.clone_from(&message.video);
    content.video_note.clone_from(&message.video_note);
    content.sticker.clone_from(&message.sticker);
    content.contact.clone_from(&message.contact);
    content.location.clone_from(&message.location);
    content.venue.clone_from(&message.venue);
    content.game.clone_from(&message.game);
    content.invoice.clone_from(&message.invoice);
    content.poll.clone_from(&message.poll);
    content.dice.clone_from(&message.dice);
    content.web_page.clone_from(&message.web_page);
    content.giveaway.clone_from(&message.giveaway);
    content
        .giveaway_winners
        .clone_from(&message.giveaway_winners);
    content.paid_media.clone_from(&message.paid_media);
    content.checklist.clone_from(&message.checklist);
    content.widget.clone_from(&message.widget);
    content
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
        MessageAction as RawMessageAction, MessageEntity as RawMessageEntity,
        PhotoSize as RawPhotoSize,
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
    #[allow(clippy::too_many_lines)] // One raw fixture covering the whole surface.
    fn interaction_surface_parses_from_raw() {
        use mgngram_tl::generated::types::{
            InlineButtonType as RawInlineButtonType, KeyboardButtonStyle as RawStyle,
            KeyboardInlineButton as RawInlineButton, KeyboardInlineButtonRow as RawInlineRow,
            MessageFwdHeader as RawFwd, MessageReactions as RawReactions,
            MessageReplyHeader as RawReply, Reaction as RawReaction, ReactionCount as RawCount,
            ReplyMarkup as RawMarkup,
        };
        let mut raw = raw_message(None, None, "see https://example.com/path.", None);
        let RawMessage::Message {
            fwd_from,
            reply_to,
            reactions,
            reply_markup,
            invert_media,
            noforwards,
            ..
        } = &mut raw
        else {
            panic!("message expected");
        };
        *invert_media = true;
        *noforwards = true;
        *fwd_from = Some(Box::new(RawFwd::MessageFwdHeader {
            imported: false,
            saved_out: false,
            from_id: Some(Box::new(RawPeer::PeerChannel { channel_id: 1234 })),
            from_name: None,
            date: 1_699_000_000,
            channel_post: Some(77),
            post_author: Some("Signer".to_owned()),
            saved_from_peer: None,
            saved_from_msg_id: None,
            saved_from_id: None,
            saved_from_name: None,
            saved_date: None,
            psa_type: None,
        }));
        *reply_to = Some(Box::new(RawReply::MessageReplyHeader {
            reply_to_scheduled: false,
            forum_topic: true,
            quote: true,
            reply_to_ephemeral: false,
            reply_to_msg_id: Some(50),
            reply_to_peer_id: Some(Box::new(RawPeer::PeerChannel { channel_id: 1234 })),
            reply_from: Some(Box::new(RawFwd::MessageFwdHeader {
                imported: false,
                saved_out: false,
                from_id: Some(Box::new(RawPeer::PeerUser { user_id: 42 })),
                from_name: None,
                date: 1_699_000_000,
                channel_post: None,
                post_author: None,
                saved_from_peer: None,
                saved_from_msg_id: None,
                saved_from_id: None,
                saved_from_name: None,
                saved_date: None,
                psa_type: None,
            })),
            reply_media: None,
            reply_to_top_id: Some(10),
            quote_text: Some("quoted".to_owned()),
            quote_entities: None,
            quote_offset: Some(4),
            todo_item_id: Some(2),
            poll_option: Some(b"opt-1".to_vec()),
            quote_rich: None,
        }));
        *reactions = Some(Box::new(RawReactions::MessageReactions {
            min: false,
            can_see_list: true,
            reactions_as_tags: true,
            results: vec![Box::new(RawCount::ReactionCount {
                chosen_order: Some(0),
                reaction: Box::new(RawReaction::ReactionEmoji {
                    emoticon: "fire".to_owned(),
                }),
                count: 5,
            })],
            recent_reactions: None,
            top_reactors: None,
        }));
        *reply_markup = Some(Box::new(RawMarkup::ReplyInlineMarkup {
            force_reply: false,
            rows: vec![Box::new(RawInlineRow::KeyboardInlineButtonRow {
                buttons: vec![Box::new(RawInlineButton::KeyboardInlineButton {
                    style: Some(Box::new(RawStyle::KeyboardButtonStyle {
                        bg_primary: true,
                        bg_danger: false,
                        bg_success: false,
                        icon: None,
                    })),
                    text: "Go".to_owned(),
                    r#type: Box::new(RawInlineButtonType::InlineButtonTypeCallback {
                        requires_password: false,
                        data: b"go".to_vec(),
                    }),
                })],
            })],
        }));
        let message = Message::from_raw(raw.clone(), None, None, None);
        let origin = message.forward_origin.as_ref().unwrap();
        assert_eq!(origin.message_id, Some(77));
        assert_eq!(message.reply_to_message_id, Some(50));
        assert_eq!(message.reply_to_top_message_id, Some(10));
        assert_eq!(message.message_thread_id, Some(10));
        assert!(message.topic_message);
        assert_eq!(message.reply_to_poll_option_id.as_deref(), Some("opt-1"));
        assert_eq!(message.reply_to_checklist_task_id, Some(2));
        let quote = message.quote.as_ref().unwrap();
        assert_eq!(quote.text.as_deref(), Some("quoted"));
        assert_eq!(quote.position, Some(4));
        assert_eq!(quote.is_manual, Some(true));
        let external = message.external_reply.as_ref().unwrap();
        assert_eq!(external.chat_id, Some(-1_000_000_001_234));
        assert_eq!(external.message_id, Some(50));
        assert_eq!(external.origin.as_ref().unwrap().sender_user_id, Some(42));
        assert_eq!(
            message.reactions.as_ref().unwrap().reactions[0].count,
            Some(5)
        );
        assert!(message.has_protected_content);
        assert!(message.show_caption_above_media);
        let preview = message.link_preview_options.as_ref().unwrap();
        assert_eq!(preview.is_disabled, Some(true));
        assert_eq!(preview.url.as_deref(), Some("https://example.com/path"));
        let Some(crate::types::ReplyMarkup::Inline(markup)) = &message.reply_markup else {
            panic!("inline markup expected");
        };
        assert_eq!(
            markup.inline_keyboard[0][0].style,
            crate::enums::ButtonStyle::Primary
        );
        assert_eq!(message.to_raw().unwrap(), raw);
    }

    #[test]
    fn story_reply_and_ephemeral_message_are_explicit() {
        use mgngram_tl::generated::types::MessageReplyHeader as RawReply;
        let mut raw = raw_message(None, None, "reply", None);
        let RawMessage::Message { reply_to, .. } = &mut raw else {
            panic!("message expected");
        };
        *reply_to = Some(Box::new(RawReply::MessageReplyStoryHeader {
            peer: Box::new(RawPeer::PeerUser { user_id: 42 }),
            story_id: 9,
        }));
        let message = Message::from_raw(raw, None, None, None);
        assert_eq!(message.reply_to_story_id, Some(9));
        assert_eq!(message.reply_to_story_user_id, Some(42));

        let ephemeral = RawEphemeralMessage::EphemeralMessage {
            out: true,
            welcome_template: false,
            invert_media: false,
            noforwards: true,
            id: 31,
            from_id: Box::new(RawPeer::PeerUser { user_id: 7 }),
            peer_id: Some(Box::new(RawPeer::PeerChat { chat_id: 55 })),
            receiver_id: 42,
            top_msg_id: None,
            date: 1_700_000_000,
            message: "secret".to_owned(),
            entities: None,
            media: None,
            reply_markup: None,
            reply_to: None,
            rich_message: None,
            chat_instance: None,
            anchor_msg_id: None,
        };
        let parsed = Message::from_ephemeral_raw(ephemeral.clone(), None, None, None, None);
        assert_eq!(parsed.id, 0);
        assert_eq!(parsed.ephemeral_message_id, Some(31));
        assert_eq!(parsed.receiver_user_id, Some(42));
        assert_eq!(parsed.text.as_deref(), Some("secret"));
        assert!(parsed.has_protected_content);
        assert_eq!(parsed.to_ephemeral_raw().unwrap(), ephemeral);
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

    #[test]
    fn service_message_carries_type_and_action() {
        let raw = RawMessage::MessageService {
            out: false,
            mentioned: false,
            media_unread: false,
            reactions_are_possible: false,
            silent: false,
            post: false,
            legacy: false,
            id: 9,
            from_id: Some(Box::new(RawPeer::PeerUser { user_id: 42 })),
            peer_id: Box::new(RawPeer::PeerChat { chat_id: 55 }),
            saved_peer_id: None,
            reply_to: None,
            date: 1_700_000_000,
            action: Box::new(RawMessageAction::MessageActionChatJoinedByLink { inviter_id: 7 }),
            reactions: None,
            ttl_period: None,
        };
        let message = Message::from_raw(raw.clone(), None, None, None);
        assert!(message.service);
        assert_eq!(
            message.service_type,
            Some(MessageServiceType::NewChatMembers)
        );
        let action = message.service_action.as_ref().expect("service action");
        assert_eq!(action.new_chat_member_ids, Some(vec![42]));
        assert_eq!(message.to_raw(), Some(raw));
    }
}
