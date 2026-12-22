//! Message interaction types: forward origin, reactions, reply
//! parameters, quotes, external replies and reply markup keyboards.
//!
//! Field extraction mirrors Kurigram at `778ab4d`. Resolved chat/user
//! objects are supplied by the caller (the client layer owns peer
//! resolution); ids are always derived from the raw peer so the fact is
//! present before resolution. Absent stays absent and nothing is
//! invented: where Kurigram's write path needs client resolution
//! (login-url bot, user-profile button) this layer returns a named
//! error instead of fabricating an access hash, unless the button was
//! parsed from raw and its raw form is preserved whole.

use crate::enums::{ButtonStyle, MessageMediaType, MessageOriginType, ParseMode};
use crate::storage::get_peer_id;
use crate::types::MessageEntity;
use crate::types::chat::ChatAdministratorRights;
use crate::types::media::{Animation, Audio, Document, Photo, Sticker, Video, VideoNote, Voice};
use mgngram_tl::generated::types::{
    ButtonType as RawButtonType, InlineButtonType as RawInlineButtonType,
    KeyboardButton as RawKeyboardButton, KeyboardButtonRow as RawKeyboardButtonRow,
    KeyboardButtonStyle as RawKeyboardButtonStyle, KeyboardInlineButton as RawKeyboardInlineButton,
    KeyboardInlineButtonRow as RawKeyboardInlineButtonRow, MessageFwdHeader as RawMessageFwdHeader,
    MessageMedia as RawMessageMedia, MessageReactions as RawMessageReactions,
    MessageReactor as RawMessageReactor, MessageReplyHeader as RawMessageReplyHeader,
    Peer as RawPeer, Reaction as RawReaction, ReactionCount as RawReactionCount,
    ReplyMarkup as RawReplyMarkup, RequestPeerType as RawRequestPeerType,
};

fn peer_from_id(id: i64) -> Option<RawPeer> {
    if id > 0 {
        Some(RawPeer::PeerUser { user_id: id })
    } else if id <= -1_000_000_000_000 {
        Some(RawPeer::PeerChannel {
            channel_id: -1_000_000_000_000 - id,
        })
    } else if id < 0 {
        Some(RawPeer::PeerChat { chat_id: -id })
    } else {
        None
    }
}

/// Origin of a forwarded message, Kurigram's `MessageOrigin` family
/// flattened with the subclass fields explicit.
#[derive(Debug, Clone, PartialEq)]
pub struct MessageOrigin {
    pub origin_type: MessageOriginType,
    /// Forward date, unix seconds.
    pub date: Option<i32>,
    /// Sender user id for `User` origin.
    pub sender_user_id: Option<i64>,
    /// Sender chat id for `Chat` origin.
    pub sender_chat_id: Option<i64>,
    /// Channel chat id for `Channel` origin.
    pub chat_id: Option<i64>,
    /// Original message id for `Channel` origin.
    pub message_id: Option<i32>,
    pub author_signature: Option<String>,
    /// Sender name for `HiddenUser` and `Import` origins.
    pub sender_user_name: Option<String>,
    /// Whole raw header as received, so saved-from and PSA fields
    /// Kurigram does not surface still roundtrip.
    pub raw: Option<Box<RawMessageFwdHeader>>,
}

impl MessageOrigin {
    /// Parse a raw forward header, Kurigram `MessageOrigin._parse`
    /// order: sender peer first, then hidden name, then import.
    /// Returns `None` when the header names no origin at all, exactly
    /// where Kurigram falls through.
    #[must_use]
    pub fn from_raw(raw: RawMessageFwdHeader) -> Option<Self> {
        let RawMessageFwdHeader::MessageFwdHeader {
            imported,
            from_id,
            from_name,
            date,
            channel_post,
            post_author,
            ..
        } = &raw;
        let mut origin = Self {
            origin_type: MessageOriginType::User,
            date: Some(*date),
            sender_user_id: None,
            sender_chat_id: None,
            chat_id: None,
            message_id: None,
            author_signature: None,
            sender_user_name: None,
            raw: None,
        };
        if let Some(peer) = from_id.as_deref() {
            match peer {
                RawPeer::PeerUser { user_id } => {
                    origin.origin_type = MessageOriginType::User;
                    origin.sender_user_id = Some(*user_id);
                }
                RawPeer::PeerChat { .. } | RawPeer::PeerChannel { .. } => {
                    if let Some(post) = channel_post {
                        origin.origin_type = MessageOriginType::Channel;
                        origin.chat_id = Some(get_peer_id(peer));
                        origin.message_id = Some(*post);
                    } else {
                        origin.origin_type = MessageOriginType::Chat;
                        origin.sender_chat_id = Some(get_peer_id(peer));
                    }
                    origin.author_signature.clone_from(post_author);
                }
            }
        } else if let Some(name) = from_name {
            origin.origin_type = MessageOriginType::HiddenUser;
            origin.sender_user_name = Some(name.clone());
        } else if *imported {
            origin.origin_type = MessageOriginType::Import;
            origin.sender_user_name.clone_from(post_author);
        } else {
            return None;
        }
        origin.raw = Some(Box::new(raw));
        Some(origin)
    }

    /// Back to the raw header: the preserved constructor when parsed,
    /// otherwise rebuilt from the explicit fields.
    #[must_use]
    pub fn to_raw(&self) -> RawMessageFwdHeader {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        let (from_id, from_name, channel_post, post_author, imported) = match self.origin_type {
            MessageOriginType::User => (
                self.sender_user_id.and_then(peer_from_id),
                None,
                None,
                None,
                false,
            ),
            MessageOriginType::Chat => (
                self.sender_chat_id.and_then(peer_from_id),
                None,
                None,
                self.author_signature.clone(),
                false,
            ),
            MessageOriginType::Channel => (
                self.chat_id.and_then(peer_from_id),
                None,
                self.message_id,
                self.author_signature.clone(),
                false,
            ),
            MessageOriginType::HiddenUser => {
                (None, self.sender_user_name.clone(), None, None, false)
            }
            MessageOriginType::Import => (None, None, None, self.sender_user_name.clone(), true),
        };
        RawMessageFwdHeader::MessageFwdHeader {
            imported,
            saved_out: false,
            from_id: from_id.map(Box::new),
            from_name,
            date: self.date.unwrap_or_default(),
            channel_post,
            post_author,
            saved_from_peer: None,
            saved_from_msg_id: None,
            saved_from_id: None,
            saved_from_name: None,
            saved_date: None,
            psa_type: None,
        }
    }
}

/// One reaction, Kurigram's `Reaction`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reaction {
    pub emoji: Option<String>,
    /// Custom emoji document id as a string, as Kurigram exposes it.
    pub custom_emoji_id: Option<String>,
    pub count: Option<i32>,
    pub chosen_order: Option<i32>,
    pub is_paid: Option<bool>,
}

impl Reaction {
    /// Parse a raw reaction. `ReactionEmpty` means no reaction.
    #[must_use]
    pub fn from_raw(raw: &RawReaction) -> Option<Self> {
        match raw {
            RawReaction::ReactionEmpty => None,
            RawReaction::ReactionEmoji { emoticon } => Some(Self {
                emoji: Some(emoticon.clone()),
                ..Self::default()
            }),
            RawReaction::ReactionCustomEmoji { document_id } => Some(Self {
                custom_emoji_id: Some(document_id.to_string()),
                ..Self::default()
            }),
            RawReaction::ReactionPaid => Some(Self {
                is_paid: Some(true),
                ..Self::default()
            }),
        }
    }

    /// Parse a reaction count. Kurigram raises when the count carries
    /// no concrete reaction; here that is a named error, not a panic.
    ///
    /// # Errors
    /// Returns an error when the count wraps `ReactionEmpty` or the
    /// custom emoji id is not numeric on the way back.
    pub fn from_count(raw: &RawReactionCount) -> Result<Self, String> {
        let RawReactionCount::ReactionCount {
            chosen_order,
            reaction,
            count,
        } = raw;
        let mut parsed = Self::from_raw(reaction)
            .ok_or_else(|| "The reaction count carries no reaction".to_owned())?;
        parsed.count = Some(*count);
        parsed.chosen_order = *chosen_order;
        Ok(parsed)
    }

    /// Back to raw. A reaction naming nothing is `ReactionEmpty`.
    ///
    /// # Errors
    /// Returns an error when `custom_emoji_id` is not a number.
    pub fn to_raw(&self) -> Result<RawReaction, String> {
        if let Some(emoji) = &self.emoji {
            return Ok(RawReaction::ReactionEmoji {
                emoticon: emoji.clone(),
            });
        }
        if let Some(id) = &self.custom_emoji_id {
            let document_id = id
                .parse::<i64>()
                .map_err(|_| format!("custom_emoji_id is not a number: {id}"))?;
            return Ok(RawReaction::ReactionCustomEmoji { document_id });
        }
        if self.is_paid == Some(true) {
            return Ok(RawReaction::ReactionPaid);
        }
        Ok(RawReaction::ReactionEmpty)
    }
}

/// One top paid reactor, Kurigram's `PaidReactor`. The resolved
/// sender object is the caller's; `sender_id` is the raw fact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaidReactor {
    pub sender_id: Option<i64>,
    pub star_count: Option<i32>,
    pub is_top: Option<bool>,
    pub is_me: Option<bool>,
    pub is_anonymous: Option<bool>,
}

impl PaidReactor {
    #[must_use]
    pub fn from_raw(raw: &RawMessageReactor) -> Self {
        let RawMessageReactor::MessageReactor {
            top,
            my,
            anonymous,
            peer_id,
            count,
        } = raw;
        Self {
            sender_id: peer_id.as_deref().map(get_peer_id),
            star_count: Some(*count),
            is_top: Some(*top),
            is_me: Some(*my),
            is_anonymous: Some(*anonymous),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawMessageReactor {
        RawMessageReactor::MessageReactor {
            top: self.is_top.unwrap_or_default(),
            my: self.is_me.unwrap_or_default(),
            anonymous: self.is_anonymous.unwrap_or_default(),
            peer_id: self.sender_id.and_then(peer_from_id).map(Box::new),
            count: self.star_count.unwrap_or_default(),
        }
    }
}

/// Reactions on a message, Kurigram's `MessageReactions`. The raw
/// constructor is preserved so `min` and recent reactions, which
/// Kurigram does not surface, still roundtrip.
#[derive(Debug, Clone, PartialEq)]
pub struct MessageReactions {
    pub reactions: Vec<Reaction>,
    pub are_tags: Option<bool>,
    pub paid_reactors: Option<Vec<PaidReactor>>,
    pub can_get_added_reactions: Option<bool>,
    pub raw: Option<Box<RawMessageReactions>>,
}

impl MessageReactions {
    /// # Errors
    /// Returns an error when a reaction count carries no reaction.
    pub fn from_raw(raw: RawMessageReactions) -> Result<Self, String> {
        let RawMessageReactions::MessageReactions {
            can_see_list,
            reactions_as_tags,
            results,
            top_reactors,
            ..
        } = &raw;
        let reactions = results
            .iter()
            .map(|count| Reaction::from_count(count))
            .collect::<Result<Vec<_>, _>>()?;
        let paid_reactors = top_reactors.as_ref().and_then(|reactors| {
            (!reactors.is_empty()).then(|| {
                reactors
                    .iter()
                    .map(|reactor| PaidReactor::from_raw(reactor))
                    .collect()
            })
        });
        Ok(Self {
            reactions,
            are_tags: Some(*reactions_as_tags),
            paid_reactors,
            can_get_added_reactions: Some(*can_see_list),
            raw: Some(Box::new(raw)),
        })
    }

    /// Back to raw: preserved constructor when parsed, otherwise
    /// rebuilt from the explicit fields.
    ///
    /// # Errors
    /// Returns an error when a custom emoji id is not a number.
    pub fn to_raw(&self) -> Result<RawMessageReactions, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let results = self
            .reactions
            .iter()
            .map(|reaction| {
                Ok(Box::new(RawReactionCount::ReactionCount {
                    chosen_order: reaction.chosen_order,
                    reaction: Box::new(reaction.to_raw()?),
                    count: reaction.count.unwrap_or_default(),
                }))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(RawMessageReactions::MessageReactions {
            min: false,
            can_see_list: self.can_get_added_reactions.unwrap_or_default(),
            reactions_as_tags: self.are_tags.unwrap_or_default(),
            results,
            recent_reactions: None,
            top_reactors: self.paid_reactors.as_ref().map(|reactors| {
                reactors
                    .iter()
                    .map(|reactor| Box::new(reactor.to_raw()))
                    .collect()
            }),
        })
    }
}

/// A chosen quote from the replied message, Kurigram's `TextQuote`.
/// Rich quote texts stay raw until the rich-message batch; they are
/// preserved, never dropped.
#[derive(Debug, Clone, PartialEq)]
pub struct TextQuote {
    pub text: Option<String>,
    pub entities: Option<Vec<MessageEntity>>,
    pub rich_texts_raw: Option<Vec<Box<mgngram_tl::generated::types::RichText>>>,
    /// Position in UTF-16 code units. Kurigram defaults a missing
    /// offset to 0; that default is named here, not hidden.
    pub position: Option<i32>,
    pub is_manual: Option<bool>,
}

impl TextQuote {
    #[must_use]
    pub fn from_reply_header(raw: &RawMessageReplyHeader) -> Option<Self> {
        let RawMessageReplyHeader::MessageReplyHeader {
            quote,
            quote_text,
            quote_entities,
            quote_offset,
            quote_rich,
            ..
        } = raw
        else {
            return None;
        };
        if !quote && quote_rich.is_none() {
            return None;
        }
        let entities: Option<Vec<MessageEntity>> = quote_entities
            .as_ref()
            .map(|entities| {
                entities
                    .iter()
                    .map(|entity| MessageEntity::from_raw((**entity).clone()))
                    .collect()
            })
            .filter(|entities: &Vec<MessageEntity>| !entities.is_empty());
        Some(Self {
            text: quote_text.clone().filter(|text| !text.is_empty()),
            entities,
            rich_texts_raw: quote_rich.clone(),
            position: Some(quote_offset.unwrap_or_default()),
            is_manual: Some(*quote),
        })
    }
}

/// Link preview options, Kurigram's `LinkPreviewOptions`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LinkPreviewOptions {
    pub is_disabled: Option<bool>,
    pub url: Option<String>,
    pub prefer_small_media: Option<bool>,
    pub prefer_large_media: Option<bool>,
    pub show_above_text: Option<bool>,
}

impl LinkPreviewOptions {
    /// Kurigram `_parse`: a web page preview means enabled with its
    /// URL and size flags; a bare URL in text means disabled.
    #[must_use]
    pub fn from_media(
        media: Option<&RawMessageMedia>,
        url: Option<String>,
        invert_media: Option<bool>,
    ) -> Option<Self> {
        if let Some(RawMessageMedia::MessageMediaWebPage {
            force_small_media,
            force_large_media,
            webpage,
            ..
        }) = media
            && let mgngram_tl::generated::types::WebPage::WebPage { url, .. } = &**webpage
        {
            return Some(Self {
                is_disabled: Some(false),
                url: Some(url.clone()),
                prefer_small_media: Some(*force_small_media),
                prefer_large_media: Some(*force_large_media),
                show_above_text: invert_media,
            });
        }
        url.map(|url| Self {
            is_disabled: Some(true),
            url: Some(url),
            show_above_text: invert_media,
            ..Self::default()
        })
    }
}

/// External reply information, Kurigram's `ExternalReplyInfo` core:
/// origin, chat id, message id, link preview and the media dispatch
/// reusing the batch 2 media types. Media kinds from later batches
/// keep their type named and the raw header preserved whole.
#[derive(Debug, Clone, PartialEq)]
pub struct ExternalReplyInfo {
    pub origin: Option<MessageOrigin>,
    /// Chat the replied message belongs to, unresolved id form.
    pub chat_id: Option<i64>,
    pub message_id: Option<i32>,
    pub link_preview_options: Option<LinkPreviewOptions>,
    pub media_type: Option<MessageMediaType>,
    pub has_media_spoiler: Option<bool>,
    pub photo: Option<Photo>,
    pub document: Option<Document>,
    pub animation: Option<Animation>,
    pub audio: Option<Audio>,
    pub voice: Option<Voice>,
    pub video: Option<Video>,
    pub video_note: Option<VideoNote>,
    pub sticker: Option<Sticker>,
    pub raw: Option<Box<RawMessageReplyHeader>>,
}

impl ExternalReplyInfo {
    #[must_use]
    pub fn from_reply_header(raw: &RawMessageReplyHeader) -> Option<Self> {
        let RawMessageReplyHeader::MessageReplyHeader {
            reply_to_msg_id,
            reply_to_peer_id,
            reply_from,
            reply_media,
            ..
        } = raw
        else {
            return None;
        };
        let reply_from = reply_from.as_deref()?;
        let mut info = Self {
            origin: MessageOrigin::from_raw(reply_from.clone()),
            chat_id: reply_to_peer_id.as_deref().map(get_peer_id),
            message_id: *reply_to_msg_id,
            link_preview_options: LinkPreviewOptions::from_media(
                reply_media.as_deref(),
                None,
                None,
            ),
            media_type: None,
            has_media_spoiler: None,
            photo: None,
            document: None,
            animation: None,
            audio: None,
            voice: None,
            video: None,
            video_note: None,
            sticker: None,
            raw: Some(Box::new(raw.clone())),
        };
        if let Some(media) = reply_media.as_deref() {
            crate::types::message::parse_external_media(&mut info, media);
        }
        Some(info)
    }
}

/// Chat reference in reply parameters: id or username, as Kurigram
/// accepts both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatReference {
    Id(i64),
    Username(String),
}

/// Reply parameters for a message being sent, Kurigram's
/// `ReplyParameters`, including the ephemeral reply id.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReplyParameters {
    pub message_id: Option<i32>,
    pub story_id: Option<i32>,
    pub chat_id: Option<ChatReference>,
    /// Identifier of the ephemeral message being replied to. A reply
    /// to an ephemeral message must itself be ephemeral.
    pub ephemeral_message_id: Option<i32>,
    pub quote: Option<String>,
    pub quote_parse_mode: Option<ParseMode>,
    pub quote_entities: Option<Vec<MessageEntity>>,
    /// Rich quote texts stay raw until the rich-message batch.
    pub quote_rich_texts_raw: Option<Vec<Box<mgngram_tl::generated::types::RichText>>>,
    pub quote_position: Option<i32>,
    pub checklist_task_id: Option<i32>,
    pub poll_option_id: Option<String>,
}

/// Receiver reference for an ephemeral message: id or username.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EphemeralReceiver {
    Id(i64),
    Username(String),
}

/// Parameters for sending an ephemeral message, Kurigram's
/// `EphemeralMessageParameters`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EphemeralMessageParameters {
    pub receiver_user_id: EphemeralReceiver,
    pub callback_query_id: Option<String>,
    pub replace_callback_query_message: Option<bool>,
}

/// Web app description, Kurigram's `WebAppInfo`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebAppInfo {
    pub url: String,
}

/// Login URL button data, Kurigram's `LoginUrl`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoginUrl {
    pub url: String,
    pub forward_text: Option<String>,
    pub bot_username: Option<String>,
    pub request_write_access: Option<bool>,
    pub button_id: Option<i32>,
}

/// Switch-inline chosen-chat data, Kurigram's
/// `SwitchInlineQueryChosenChat`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SwitchInlineQueryChosenChat {
    pub query: String,
    pub allow_user_chats: Option<bool>,
    pub allow_bot_chats: Option<bool>,
    pub allow_group_chats: Option<bool>,
    pub allow_channel_chats: Option<bool>,
}

/// Callback game marker, Kurigram's `CallbackGame`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CallbackGame;

/// Disabled button marker, Kurigram's `DisabledButton`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DisabledButton;

/// Copy-text button data, Kurigram's `CopyTextButton`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyTextButton {
    pub text: String,
}

fn parse_button_style(style: Option<&RawKeyboardButtonStyle>) -> (ButtonStyle, Option<String>) {
    let Some(RawKeyboardButtonStyle::KeyboardButtonStyle {
        bg_primary,
        bg_danger,
        bg_success,
        icon,
    }) = style
    else {
        return (ButtonStyle::Default, None);
    };
    // Kurigram priority: primary, then danger, then success.
    let button_style = if *bg_primary {
        ButtonStyle::Primary
    } else if *bg_danger {
        ButtonStyle::Danger
    } else if *bg_success {
        ButtonStyle::Success
    } else {
        ButtonStyle::Default
    };
    (button_style, icon.map(|icon| icon.to_string()))
}

fn write_button_style(
    style: ButtonStyle,
    icon_custom_emoji_id: Option<&str>,
) -> Result<Option<Box<RawKeyboardButtonStyle>>, String> {
    if style == ButtonStyle::Link {
        // keyboardButtonStyle carries no link flag, so the style
        // would go out empty. Kurigram raises; so do we.
        return Err("ButtonStyle::Link is only available on RichMessageButton".to_owned());
    }
    if style == ButtonStyle::Default && icon_custom_emoji_id.is_none() {
        return Ok(None);
    }
    let icon = icon_custom_emoji_id
        .map(|id| {
            id.parse::<i64>()
                .map_err(|_| format!("icon_custom_emoji_id is not a number: {id}"))
        })
        .transpose()?;
    Ok(Some(Box::new(
        RawKeyboardButtonStyle::KeyboardButtonStyle {
            bg_primary: style == ButtonStyle::Primary,
            bg_danger: style == ButtonStyle::Danger,
            bg_success: style == ButtonStyle::Success,
            icon,
        },
    )))
}

/// One inline keyboard button, Kurigram's `InlineKeyboardButton`,
/// including the coloured `style` and custom emoji icon.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // Kurigram button flags, kept explicit.
pub struct InlineKeyboardButton {
    pub text: String,
    pub icon_custom_emoji_id: Option<String>,
    pub style: ButtonStyle,
    pub url: Option<String>,
    pub callback_data: Option<Vec<u8>>,
    pub requires_password: bool,
    pub web_app: Option<WebAppInfo>,
    pub login_url: Option<LoginUrl>,
    pub user_id: Option<i64>,
    pub switch_inline_query: Option<String>,
    pub switch_inline_query_current_chat: Option<String>,
    pub switch_inline_query_chosen_chat: Option<SwitchInlineQueryChosenChat>,
    pub copy_text: Option<CopyTextButton>,
    pub callback_game: Option<CallbackGame>,
    pub pay: bool,
    pub disabled: Option<DisabledButton>,
    /// Raw button as received, for input variants whose write path
    /// needs client resolution.
    pub raw: Option<Box<RawKeyboardInlineButton>>,
}

impl InlineKeyboardButton {
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            icon_custom_emoji_id: None,
            style: ButtonStyle::Default,
            url: None,
            callback_data: None,
            requires_password: false,
            web_app: None,
            login_url: None,
            user_id: None,
            switch_inline_query: None,
            switch_inline_query_current_chat: None,
            switch_inline_query_chosen_chat: None,
            copy_text: None,
            callback_game: None,
            pay: false,
            disabled: None,
            raw: None,
        }
    }

    #[must_use]
    pub fn from_raw(raw: RawKeyboardInlineButton) -> Self {
        let RawKeyboardInlineButton::KeyboardInlineButton {
            style,
            text,
            r#type,
        } = &raw;
        let (button_style, icon) = parse_button_style(style.as_deref());
        let mut button = Self::new(text.clone());
        button.style = button_style;
        button.icon_custom_emoji_id = icon;
        match &**r#type {
            RawInlineButtonType::InlineButtonTypeBuy => button.pay = true,
            RawInlineButtonType::InlineButtonTypeCallback {
                requires_password,
                data,
            } => {
                button.callback_data = Some(data.clone());
                button.requires_password = *requires_password;
            }
            RawInlineButtonType::InlineButtonTypeCopy { copy_text } => {
                button.copy_text = Some(CopyTextButton {
                    text: copy_text.clone(),
                });
            }
            RawInlineButtonType::InlineButtonTypeDisabled => button.disabled = Some(DisabledButton),
            RawInlineButtonType::InlineButtonTypeGame => button.callback_game = Some(CallbackGame),
            RawInlineButtonType::InlineButtonTypeSwitchInline {
                same_peer,
                query,
                peer_types,
            } => {
                if let Some(peer_types) = peer_types {
                    use mgngram_tl::generated::types::InlineQueryPeerType as P;
                    let has = |kind: &P| peer_types.iter().any(|peer| &**peer == kind);
                    button.switch_inline_query_chosen_chat = Some(SwitchInlineQueryChosenChat {
                        query: query.clone(),
                        allow_user_chats: Some(has(&P::InlineQueryPeerTypePM)),
                        allow_bot_chats: Some(
                            has(&P::InlineQueryPeerTypeBotPM)
                                || has(&P::InlineQueryPeerTypeSameBotPM),
                        ),
                        allow_group_chats: Some(
                            has(&P::InlineQueryPeerTypeChat)
                                || has(&P::InlineQueryPeerTypeMegagroup),
                        ),
                        allow_channel_chats: Some(has(&P::InlineQueryPeerTypeBroadcast)),
                    });
                } else if *same_peer {
                    button.switch_inline_query_current_chat = Some(query.clone());
                } else {
                    button.switch_inline_query = Some(query.clone());
                }
            }
            RawInlineButtonType::InlineButtonTypeUrl { url } => button.url = Some(url.clone()),
            RawInlineButtonType::InlineButtonTypeUrlAuth {
                fwd_text,
                url,
                button_id,
            } => {
                button.login_url = Some(LoginUrl {
                    url: url.clone(),
                    forward_text: fwd_text.clone(),
                    bot_username: None,
                    request_write_access: None,
                    button_id: Some(*button_id),
                });
            }
            RawInlineButtonType::InlineButtonTypeUserProfile { user_id } => {
                button.user_id = Some(*user_id);
            }
            RawInlineButtonType::InlineButtonTypeWebView { url } => {
                button.web_app = Some(WebAppInfo { url: url.clone() });
            }
            RawInlineButtonType::InputInlineButtonTypeUrlAuth {
                request_write_access,
                fwd_text,
                url,
                ..
            } => {
                button.login_url = Some(LoginUrl {
                    url: url.clone(),
                    forward_text: fwd_text.clone(),
                    bot_username: None,
                    request_write_access: Some(*request_write_access),
                    button_id: None,
                });
            }
            RawInlineButtonType::InputInlineButtonTypeUserProfile { user_id } => {
                if let mgngram_tl::generated::types::InputUser::InputUser { user_id, .. } =
                    &**user_id
                {
                    button.user_id = Some(*user_id);
                }
            }
        }
        button.raw = Some(Box::new(raw));
        button
    }

    /// Back to raw, Kurigram `write` field priority. Login-url and
    /// user-profile buttons need client resolution on write, so a
    /// hand-built one is a named error, never an invented hash.
    ///
    /// # Errors
    /// Returns an error for `ButtonStyle::Link`, a non-numeric icon
    /// id, an unresolved login-url/user-profile button, or a button
    /// naming no action at all.
    pub fn to_raw(&self) -> Result<RawKeyboardInlineButton, String> {
        let style = write_button_style(self.style, self.icon_custom_emoji_id.as_deref())?;
        let mut button_type: Option<RawInlineButtonType> = None;
        if self.pay {
            button_type = Some(RawInlineButtonType::InlineButtonTypeBuy);
        }
        if let Some(data) = &self.callback_data {
            button_type = Some(RawInlineButtonType::InlineButtonTypeCallback {
                requires_password: self.requires_password,
                data: data.clone(),
            });
        }
        if let Some(copy_text) = &self.copy_text {
            button_type = Some(RawInlineButtonType::InlineButtonTypeCopy {
                copy_text: copy_text.text.clone(),
            });
        }
        if self.disabled.is_some() {
            button_type = Some(RawInlineButtonType::InlineButtonTypeDisabled);
        }
        if self.callback_game.is_some() {
            button_type = Some(RawInlineButtonType::InlineButtonTypeGame);
        }
        if let Some(query) = &self.switch_inline_query {
            button_type = Some(RawInlineButtonType::InlineButtonTypeSwitchInline {
                same_peer: false,
                query: query.clone(),
                peer_types: None,
            });
        }
        if let Some(chosen) = &self.switch_inline_query_chosen_chat {
            use mgngram_tl::generated::types::InlineQueryPeerType as P;
            let mut peer_types = Vec::new();
            if chosen.allow_user_chats == Some(true) {
                peer_types.push(Box::new(P::InlineQueryPeerTypePM));
            }
            if chosen.allow_bot_chats == Some(true) {
                peer_types.push(Box::new(P::InlineQueryPeerTypeBotPM));
                peer_types.push(Box::new(P::InlineQueryPeerTypeSameBotPM));
            }
            if chosen.allow_group_chats == Some(true) {
                peer_types.push(Box::new(P::InlineQueryPeerTypeChat));
                peer_types.push(Box::new(P::InlineQueryPeerTypeMegagroup));
            }
            if chosen.allow_channel_chats == Some(true) {
                peer_types.push(Box::new(P::InlineQueryPeerTypeBroadcast));
            }
            button_type = Some(RawInlineButtonType::InlineButtonTypeSwitchInline {
                same_peer: false,
                query: chosen.query.clone(),
                peer_types: Some(peer_types),
            });
        }
        if let Some(query) = &self.switch_inline_query_current_chat {
            button_type = Some(RawInlineButtonType::InlineButtonTypeSwitchInline {
                same_peer: true,
                query: query.clone(),
                peer_types: None,
            });
        }
        if let Some(url) = &self.url {
            button_type = Some(RawInlineButtonType::InlineButtonTypeUrl { url: url.clone() });
        }
        if self.login_url.is_some() || self.user_id.is_some() {
            // Kurigram resolves the bot/user through the client here.
            if let Some(raw) = &self.raw {
                return Ok((**raw).clone());
            }
            return Err(
                "login_url and user_id buttons need client resolution before write".to_owned(),
            );
        }
        if let Some(web_app) = &self.web_app {
            button_type = Some(RawInlineButtonType::InlineButtonTypeWebView {
                url: web_app.url.clone(),
            });
        }
        let button_type =
            button_type.ok_or_else(|| "inline keyboard button names no action".to_owned())?;
        Ok(RawKeyboardInlineButton::KeyboardInlineButton {
            style,
            text: self.text.clone(),
            r#type: Box::new(button_type),
        })
    }
}

/// Inline keyboard markup, Kurigram's `InlineKeyboardMarkup`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineKeyboardMarkup {
    pub inline_keyboard: Vec<Vec<InlineKeyboardButton>>,
    pub force_reply: Option<bool>,
}

impl InlineKeyboardMarkup {
    /// # Errors
    /// Propagates button write errors.
    pub fn to_raw(&self) -> Result<RawReplyMarkup, String> {
        let rows = self
            .inline_keyboard
            .iter()
            .map(|row| {
                Ok(Box::new(
                    RawKeyboardInlineButtonRow::KeyboardInlineButtonRow {
                        buttons: row
                            .iter()
                            .map(|button| button.to_raw().map(Box::new))
                            .collect::<Result<Vec<_>, String>>()?,
                    },
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(RawReplyMarkup::ReplyInlineMarkup {
            force_reply: self.force_reply.unwrap_or_default(),
            rows,
        })
    }
}

/// Poll request button data, Kurigram's `KeyboardButtonPollType`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeyboardButtonPollType {
    pub is_quiz: Option<bool>,
}

/// Request-users button data, Kurigram's
/// `KeyboardButtonRequestUsers`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeyboardButtonRequestUsers {
    pub button_id: i32,
    pub user_is_bot: Option<bool>,
    pub user_is_premium: Option<bool>,
    pub max_quantity: i32,
    pub request_name: Option<bool>,
    pub request_username: Option<bool>,
    pub request_photo: Option<bool>,
}

/// Request-chat button data, Kurigram's `KeyboardButtonRequestChat`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeyboardButtonRequestChat {
    pub button_id: i32,
    pub chat_is_channel: bool,
    pub chat_is_created: Option<bool>,
    pub bot_is_member: Option<bool>,
    pub chat_has_username: Option<bool>,
    pub chat_is_forum: Option<bool>,
    pub user_administrator_rights: Option<ChatAdministratorRights>,
    pub bot_administrator_rights: Option<ChatAdministratorRights>,
    pub request_title: Option<bool>,
    pub request_username: Option<bool>,
    pub request_photo: Option<bool>,
    pub max_quantity: i32,
}

/// Request-managed-bot button data, Kurigram's
/// `KeyboardButtonRequestManagedBot`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeyboardButtonRequestManagedBot {
    pub button_id: i32,
    pub suggested_name: Option<String>,
    pub suggested_username: Option<String>,
}

/// One reply keyboard button, Kurigram's `KeyboardButton`, including
/// the coloured `style` and custom emoji icon.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyboardButton {
    pub text: String,
    pub icon_custom_emoji_id: Option<String>,
    pub style: ButtonStyle,
    pub request_contact: bool,
    pub request_location: bool,
    pub request_poll: Option<KeyboardButtonPollType>,
    pub request_users: Option<KeyboardButtonRequestUsers>,
    pub request_chat: Option<KeyboardButtonRequestChat>,
    pub request_managed_bot: Option<KeyboardButtonRequestManagedBot>,
    pub web_app: Option<WebAppInfo>,
    pub raw: Option<Box<RawKeyboardButton>>,
}

impl KeyboardButton {
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            icon_custom_emoji_id: None,
            style: ButtonStyle::Default,
            request_contact: false,
            request_location: false,
            request_poll: None,
            request_users: None,
            request_chat: None,
            request_managed_bot: None,
            web_app: None,
            raw: None,
        }
    }

    #[must_use]
    pub fn from_raw(raw: RawKeyboardButton) -> Self {
        let RawKeyboardButton::KeyboardButton {
            style,
            text,
            r#type,
        } = &raw;
        let (button_style, icon) = parse_button_style(style.as_deref());
        let mut button = Self::new(text.clone());
        button.style = button_style;
        button.icon_custom_emoji_id = icon;
        match &**r#type {
            RawButtonType::ButtonTypeDefault => {}
            RawButtonType::ButtonTypeRequestPhone => button.request_contact = true,
            RawButtonType::ButtonTypeRequestGeoLocation => button.request_location = true,
            RawButtonType::ButtonTypeRequestPoll { quiz } => {
                button.request_poll = Some(KeyboardButtonPollType { is_quiz: *quiz });
            }
            RawButtonType::ButtonTypeSimpleWebView { url } => {
                button.web_app = Some(WebAppInfo { url: url.clone() });
            }
            RawButtonType::ButtonTypeRequestPeer {
                button_id,
                peer_type,
                max_quantity,
            } => {
                parse_request_peer(&mut button, *button_id, peer_type, *max_quantity, None);
            }
            RawButtonType::InputButtonTypeRequestPeer {
                name_requested,
                username_requested,
                photo_requested,
                button_id,
                peer_type,
                max_quantity,
            } => {
                parse_request_peer(
                    &mut button,
                    *button_id,
                    peer_type,
                    *max_quantity,
                    Some((*name_requested, *username_requested, *photo_requested)),
                );
            }
        }
        button.raw = Some(Box::new(raw));
        button
    }

    /// Back to raw, Kurigram `write` field priority.
    ///
    /// # Errors
    /// Returns an error for `ButtonStyle::Link` or a non-numeric
    /// icon id.
    pub fn to_raw(&self) -> Result<RawKeyboardButton, String> {
        let style = write_button_style(self.style, self.icon_custom_emoji_id.as_deref())?;
        let mut button_type = RawButtonType::ButtonTypeDefault;
        if self.request_contact {
            button_type = RawButtonType::ButtonTypeRequestPhone;
        } else if self.request_location {
            button_type = RawButtonType::ButtonTypeRequestGeoLocation;
        } else if let Some(poll) = &self.request_poll {
            button_type = RawButtonType::ButtonTypeRequestPoll { quiz: poll.is_quiz };
        } else if let Some(chat) = &self.request_chat {
            let peer_type = if chat.chat_is_channel {
                RawRequestPeerType::RequestPeerTypeBroadcast {
                    creator: chat.chat_is_created.unwrap_or_default(),
                    has_username: chat.chat_has_username,
                    user_admin_rights: chat
                        .user_administrator_rights
                        .as_ref()
                        .map(|rights| Box::new(rights.to_raw())),
                    bot_admin_rights: chat
                        .bot_administrator_rights
                        .as_ref()
                        .map(|rights| Box::new(rights.to_raw())),
                }
            } else {
                RawRequestPeerType::RequestPeerTypeChat {
                    creator: chat.chat_is_created.unwrap_or_default(),
                    bot_participant: chat.bot_is_member.unwrap_or_default(),
                    has_username: chat.chat_has_username,
                    forum: chat.chat_is_forum,
                    user_admin_rights: chat
                        .user_administrator_rights
                        .as_ref()
                        .map(|rights| Box::new(rights.to_raw())),
                    bot_admin_rights: chat
                        .bot_administrator_rights
                        .as_ref()
                        .map(|rights| Box::new(rights.to_raw())),
                }
            };
            button_type = RawButtonType::InputButtonTypeRequestPeer {
                name_requested: chat.request_title.unwrap_or_default(),
                username_requested: chat.request_username.unwrap_or_default(),
                photo_requested: chat.request_photo.unwrap_or_default(),
                button_id: chat.button_id,
                peer_type: Box::new(peer_type),
                max_quantity: chat.max_quantity,
            };
        } else if let Some(users) = &self.request_users {
            button_type = RawButtonType::InputButtonTypeRequestPeer {
                name_requested: users.request_name.unwrap_or_default(),
                username_requested: users.request_username.unwrap_or_default(),
                photo_requested: users.request_photo.unwrap_or_default(),
                button_id: users.button_id,
                peer_type: Box::new(RawRequestPeerType::RequestPeerTypeUser {
                    bot: users.user_is_bot,
                    premium: users.user_is_premium,
                }),
                max_quantity: users.max_quantity,
            };
        } else if let Some(managed) = &self.request_managed_bot {
            button_type = RawButtonType::InputButtonTypeRequestPeer {
                name_requested: false,
                username_requested: false,
                photo_requested: false,
                button_id: managed.button_id,
                peer_type: Box::new(RawRequestPeerType::RequestPeerTypeCreateBot {
                    bot_managed: true,
                    suggested_name: managed.suggested_name.clone(),
                    suggested_username: managed.suggested_username.clone(),
                }),
                max_quantity: 1,
            };
        } else if let Some(web_app) = &self.web_app {
            button_type = RawButtonType::ButtonTypeSimpleWebView {
                url: web_app.url.clone(),
            };
        }
        // A parsed request-peer button keeps its received constructor;
        // Kurigram's write path emits the input variant, which would
        // not roundtrip the received form.
        if matches!(
            button_type,
            RawButtonType::InputButtonTypeRequestPeer { .. }
        ) && let Some(raw) = &self.raw
        {
            return Ok((**raw).clone());
        }
        Ok(RawKeyboardButton::KeyboardButton {
            style,
            text: self.text.clone(),
            r#type: Box::new(button_type),
        })
    }
}

fn parse_request_peer(
    button: &mut KeyboardButton,
    button_id: i32,
    peer_type: &RawRequestPeerType,
    max_quantity: i32,
    requested: Option<(bool, bool, bool)>,
) {
    let (name, username, photo) =
        requested.map_or((None, None, None), |(n, u, p)| (Some(n), Some(u), Some(p)));
    match peer_type {
        RawRequestPeerType::RequestPeerTypeUser { bot, premium } => {
            button.request_users = Some(KeyboardButtonRequestUsers {
                button_id,
                user_is_bot: *bot,
                user_is_premium: *premium,
                max_quantity,
                request_name: name,
                request_username: username,
                request_photo: photo,
            });
        }
        RawRequestPeerType::RequestPeerTypeChat {
            creator,
            bot_participant,
            has_username,
            forum,
            user_admin_rights,
            bot_admin_rights,
        } => {
            button.request_chat = Some(KeyboardButtonRequestChat {
                button_id,
                chat_is_channel: false,
                chat_is_created: Some(*creator),
                bot_is_member: Some(*bot_participant),
                chat_has_username: *has_username,
                chat_is_forum: *forum,
                user_administrator_rights: user_admin_rights
                    .as_deref()
                    .map(ChatAdministratorRights::from_raw),
                bot_administrator_rights: bot_admin_rights
                    .as_deref()
                    .map(ChatAdministratorRights::from_raw),
                request_title: name,
                request_username: username,
                request_photo: photo,
                max_quantity,
            });
        }
        RawRequestPeerType::RequestPeerTypeBroadcast {
            creator,
            has_username,
            user_admin_rights,
            bot_admin_rights,
        } => {
            button.request_chat = Some(KeyboardButtonRequestChat {
                button_id,
                chat_is_channel: true,
                chat_is_created: Some(*creator),
                bot_is_member: None,
                chat_has_username: *has_username,
                chat_is_forum: None,
                user_administrator_rights: user_admin_rights
                    .as_deref()
                    .map(ChatAdministratorRights::from_raw),
                bot_administrator_rights: bot_admin_rights
                    .as_deref()
                    .map(ChatAdministratorRights::from_raw),
                request_title: name,
                request_username: username,
                request_photo: photo,
                max_quantity,
            });
        }
        RawRequestPeerType::RequestPeerTypeCreateBot {
            suggested_name,
            suggested_username,
            ..
        } => {
            button.request_managed_bot = Some(KeyboardButtonRequestManagedBot {
                button_id,
                suggested_name: suggested_name.clone(),
                suggested_username: suggested_username.clone(),
            });
        }
    }
}

/// Reply keyboard markup, Kurigram's `ReplyKeyboardMarkup`.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplyKeyboardMarkup {
    pub keyboard: Vec<Vec<KeyboardButton>>,
    pub is_persistent: Option<bool>,
    pub resize_keyboard: Option<bool>,
    pub one_time_keyboard: Option<bool>,
    pub selective: Option<bool>,
    pub placeholder: Option<String>,
    pub force_reply: Option<bool>,
}

impl ReplyKeyboardMarkup {
    /// # Errors
    /// Propagates button write errors.
    pub fn to_raw(&self) -> Result<RawReplyMarkup, String> {
        let rows = self
            .keyboard
            .iter()
            .map(|row| {
                Ok(Box::new(RawKeyboardButtonRow::KeyboardButtonRow {
                    buttons: row
                        .iter()
                        .map(|button| button.to_raw().map(Box::new))
                        .collect::<Result<Vec<_>, String>>()?,
                }))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(RawReplyMarkup::ReplyKeyboardMarkup {
            resize: self.resize_keyboard.unwrap_or_default(),
            single_use: self.one_time_keyboard.unwrap_or_default(),
            selective: self.selective.unwrap_or_default(),
            persistent: self.is_persistent.unwrap_or_default(),
            force_reply: self.force_reply.unwrap_or_default(),
            rows,
            placeholder: self.placeholder.clone().filter(|text| !text.is_empty()),
        })
    }
}

/// Remove-keyboard markup, Kurigram's `ReplyKeyboardRemove`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReplyKeyboardRemove {
    pub selective: Option<bool>,
}

/// Force-reply markup, Kurigram's `ForceReply`. `single_use` is
/// explicit here so the received form roundtrips; Kurigram's write
/// always sends it true.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForceReply {
    pub selective: Option<bool>,
    pub placeholder: Option<String>,
    pub single_use: bool,
}

impl Default for ForceReply {
    fn default() -> Self {
        Self {
            selective: None,
            placeholder: None,
            single_use: true,
        }
    }
}

/// Reply markup on a message, Kurigram's four markup kinds.
#[derive(Debug, Clone, PartialEq)]
pub enum ReplyMarkup {
    Inline(InlineKeyboardMarkup),
    Reply(ReplyKeyboardMarkup),
    Remove(ReplyKeyboardRemove),
    ForceReply(ForceReply),
}

impl ReplyMarkup {
    #[must_use]
    pub fn from_raw(raw: RawReplyMarkup) -> Self {
        match raw {
            RawReplyMarkup::ReplyKeyboardHide { selective } => Self::Remove(ReplyKeyboardRemove {
                selective: Some(selective),
            }),
            RawReplyMarkup::ReplyKeyboardForceReply {
                single_use,
                selective,
                placeholder,
            } => Self::ForceReply(ForceReply {
                selective: Some(selective),
                placeholder,
                single_use,
            }),
            RawReplyMarkup::ReplyKeyboardMarkup {
                resize,
                single_use,
                selective,
                persistent,
                force_reply,
                rows,
                placeholder,
            } => Self::Reply(ReplyKeyboardMarkup {
                keyboard: rows
                    .into_iter()
                    .map(|row| {
                        let RawKeyboardButtonRow::KeyboardButtonRow { buttons } = *row;
                        buttons
                            .into_iter()
                            .map(|button| KeyboardButton::from_raw(*button))
                            .collect()
                    })
                    .collect(),
                is_persistent: Some(persistent),
                resize_keyboard: Some(resize),
                one_time_keyboard: Some(single_use),
                selective: Some(selective),
                placeholder,
                force_reply: Some(force_reply),
            }),
            RawReplyMarkup::ReplyInlineMarkup { force_reply, rows } => {
                Self::Inline(InlineKeyboardMarkup {
                    inline_keyboard: rows
                        .into_iter()
                        .map(|row| {
                            let RawKeyboardInlineButtonRow::KeyboardInlineButtonRow { buttons } =
                                *row;
                            buttons
                                .into_iter()
                                .map(|button| InlineKeyboardButton::from_raw(*button))
                                .collect()
                        })
                        .collect(),
                    force_reply: Some(force_reply),
                })
            }
        }
    }

    /// # Errors
    /// Propagates button write errors.
    pub fn to_raw(&self) -> Result<RawReplyMarkup, String> {
        match self {
            Self::Inline(markup) => markup.to_raw(),
            Self::Reply(markup) => markup.to_raw(),
            Self::Remove(remove) => Ok(RawReplyMarkup::ReplyKeyboardHide {
                selective: remove.selective.unwrap_or_default(),
            }),
            Self::ForceReply(force) => Ok(RawReplyMarkup::ReplyKeyboardForceReply {
                single_use: force.single_use,
                selective: force.selective.unwrap_or_default(),
                placeholder: force.placeholder.clone().filter(|text| !text.is_empty()),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fwd_header(
        from_id: Option<RawPeer>,
        from_name: Option<&str>,
        imported: bool,
        channel_post: Option<i32>,
    ) -> RawMessageFwdHeader {
        RawMessageFwdHeader::MessageFwdHeader {
            imported,
            saved_out: false,
            from_id: from_id.map(Box::new),
            from_name: from_name.map(str::to_owned),
            date: 1_700_000_000,
            channel_post,
            post_author: Some("Signer".to_owned()),
            saved_from_peer: None,
            saved_from_msg_id: None,
            saved_from_id: None,
            saved_from_name: None,
            saved_date: None,
            psa_type: None,
        }
    }

    #[test]
    fn origin_kinds_match_kurigram_order() {
        let user = MessageOrigin::from_raw(fwd_header(
            Some(RawPeer::PeerUser { user_id: 42 }),
            None,
            false,
            None,
        ))
        .unwrap();
        assert_eq!(user.origin_type, MessageOriginType::User);
        assert_eq!(user.sender_user_id, Some(42));

        let channel = MessageOrigin::from_raw(fwd_header(
            Some(RawPeer::PeerChannel { channel_id: 1234 }),
            None,
            false,
            Some(77),
        ))
        .unwrap();
        assert_eq!(channel.origin_type, MessageOriginType::Channel);
        assert_eq!(channel.chat_id, Some(-1_000_000_001_234));
        assert_eq!(channel.message_id, Some(77));
        assert_eq!(channel.author_signature.as_deref(), Some("Signer"));

        let chat = MessageOrigin::from_raw(fwd_header(
            Some(RawPeer::PeerChat { chat_id: 55 }),
            None,
            false,
            None,
        ))
        .unwrap();
        assert_eq!(chat.origin_type, MessageOriginType::Chat);
        assert_eq!(chat.sender_chat_id, Some(-55));

        let hidden =
            MessageOrigin::from_raw(fwd_header(None, Some("Hidden Name"), false, None)).unwrap();
        assert_eq!(hidden.origin_type, MessageOriginType::HiddenUser);
        assert_eq!(hidden.sender_user_name.as_deref(), Some("Hidden Name"));

        let import = MessageOrigin::from_raw(fwd_header(None, None, true, None)).unwrap();
        assert_eq!(import.origin_type, MessageOriginType::Import);
        assert_eq!(import.sender_user_name.as_deref(), Some("Signer"));

        // No sender, no name, not imported: Kurigram falls through.
        assert!(MessageOrigin::from_raw(fwd_header(None, None, false, None)).is_none());
    }

    #[test]
    fn reactions_parse_and_roundtrip() {
        let raw = RawMessageReactions::MessageReactions {
            min: false,
            can_see_list: true,
            reactions_as_tags: false,
            results: vec![
                Box::new(RawReactionCount::ReactionCount {
                    chosen_order: Some(0),
                    reaction: Box::new(RawReaction::ReactionEmoji {
                        emoticon: "fire".to_owned(),
                    }),
                    count: 3,
                }),
                Box::new(RawReactionCount::ReactionCount {
                    chosen_order: None,
                    reaction: Box::new(RawReaction::ReactionPaid),
                    count: 10,
                }),
            ],
            recent_reactions: None,
            top_reactors: Some(vec![Box::new(RawMessageReactor::MessageReactor {
                top: true,
                my: false,
                anonymous: false,
                peer_id: Some(Box::new(RawPeer::PeerUser { user_id: 42 })),
                count: 10,
            })]),
        };
        let parsed = MessageReactions::from_raw(raw.clone()).unwrap();
        assert_eq!(parsed.reactions[0].emoji.as_deref(), Some("fire"));
        assert_eq!(parsed.reactions[0].count, Some(3));
        assert_eq!(parsed.reactions[1].is_paid, Some(true));
        assert_eq!(
            parsed.paid_reactors.as_ref().unwrap()[0].sender_id,
            Some(42)
        );
        assert_eq!(parsed.to_raw().unwrap(), raw);

        let empty_count = RawReactionCount::ReactionCount {
            chosen_order: None,
            reaction: Box::new(RawReaction::ReactionEmpty),
            count: 1,
        };
        assert!(Reaction::from_count(&empty_count).is_err());
    }

    #[test]
    fn coloured_buttons_roundtrip_both_keyboards() {
        for (style, primary, danger, success) in [
            (ButtonStyle::Primary, true, false, false),
            (ButtonStyle::Danger, false, true, false),
            (ButtonStyle::Success, false, false, true),
        ] {
            let mut inline = InlineKeyboardButton::new("Go");
            inline.style = style;
            inline.icon_custom_emoji_id = Some("123456".to_owned());
            inline.callback_data = Some(b"go".to_vec());
            let raw = inline.to_raw().unwrap();
            let RawKeyboardInlineButton::KeyboardInlineButton {
                style: raw_style, ..
            } = &raw;
            let Some(RawKeyboardButtonStyle::KeyboardButtonStyle {
                bg_primary,
                bg_danger,
                bg_success,
                icon,
            }) = raw_style.as_deref()
            else {
                panic!("coloured button must carry a style");
            };
            assert_eq!(
                (*bg_primary, *bg_danger, *bg_success),
                (primary, danger, success)
            );
            assert_eq!(*icon, Some(123_456));
            let back = InlineKeyboardButton::from_raw(raw);
            assert_eq!(back.style, style);
            assert_eq!(back.icon_custom_emoji_id.as_deref(), Some("123456"));

            let mut reply = KeyboardButton::new("Go");
            reply.style = style;
            let raw = reply.to_raw().unwrap();
            let back = KeyboardButton::from_raw(raw);
            assert_eq!(back.style, style);
        }

        // Default style with no icon writes no style at all.
        let mut plain = InlineKeyboardButton::new("Plain");
        plain.url = Some("https://example.com".to_owned());
        let RawKeyboardInlineButton::KeyboardInlineButton { style, .. } = plain.to_raw().unwrap();
        assert!(style.is_none());

        // Link style cannot go out empty; Kurigram raises.
        let mut link = InlineKeyboardButton::new("Link");
        link.style = ButtonStyle::Link;
        link.url = Some("https://example.com".to_owned());
        assert!(link.to_raw().is_err());
        let mut link_reply = KeyboardButton::new("Link");
        link_reply.style = ButtonStyle::Link;
        assert!(link_reply.to_raw().is_err());
    }

    #[test]
    fn reply_markup_kinds_roundtrip() {
        let mut button = InlineKeyboardButton::new("Open");
        button.style = ButtonStyle::Primary;
        button.callback_data = Some(vec![0xff, 0x00]);
        button.requires_password = true;
        let markup = ReplyMarkup::Inline(InlineKeyboardMarkup {
            inline_keyboard: vec![vec![button]],
            force_reply: Some(false),
        });
        let raw = markup.to_raw().unwrap();
        let back = ReplyMarkup::from_raw(raw.clone());
        assert_eq!(back.to_raw().unwrap(), raw);
        let ReplyMarkup::Inline(parsed) = back else {
            panic!("inline markup expected");
        };
        assert_eq!(
            parsed.inline_keyboard[0][0].callback_data.as_deref(),
            Some(&[0xff, 0x00][..])
        );
        assert!(parsed.inline_keyboard[0][0].requires_password);

        let force = ReplyMarkup::ForceReply(ForceReply {
            selective: Some(true),
            placeholder: Some("Type here".to_owned()),
            single_use: true,
        });
        let raw = force.to_raw().unwrap();
        assert_eq!(ReplyMarkup::from_raw(raw.clone()).to_raw().unwrap(), raw);

        let remove = ReplyMarkup::Remove(ReplyKeyboardRemove {
            selective: Some(false),
        });
        let raw = remove.to_raw().unwrap();
        assert_eq!(ReplyMarkup::from_raw(raw.clone()).to_raw().unwrap(), raw);
    }

    #[test]
    fn ephemeral_parameters_are_explicit() {
        let params = EphemeralMessageParameters {
            receiver_user_id: EphemeralReceiver::Id(42),
            callback_query_id: Some("cb-1".to_owned()),
            replace_callback_query_message: Some(false),
        };
        assert_eq!(params.receiver_user_id, EphemeralReceiver::Id(42));
        let reply = ReplyParameters {
            ephemeral_message_id: Some(9),
            ..ReplyParameters::default()
        };
        assert_eq!(reply.ephemeral_message_id, Some(9));
        assert_eq!(reply.message_id, None);
    }
}
