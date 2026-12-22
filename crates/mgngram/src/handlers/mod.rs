// Handlers, mirroring Kurigram's `pyrogram.handlers` package: one handler
// kind per file there (33 in all), each carrying a callback and an optional
// filter. Until the phase-5 types land, message events carry a
// [`MessageView`] extracted from the raw TL message; every other event
// carries its raw TL update.

use mgngram_tl::generated::types::{Message as TlMessage, MessageMedia, Peer, ReplyMarkup, Update};

use crate::filters::Filter;
use crate::storage::get_peer_id;

/// Whether dispatching continues to the next handler/group after a callback,
/// mirroring Kurigram's `ContinuePropagation` / `StopPropagation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Propagation {
    /// Normal return: this group is done, move to the next group.
    #[default]
    NextGroup,
    /// Kurigram `ContinuePropagation`: keep dispatching to the next
    /// matching handler inside the same group.
    Continue,
    /// Kurigram `StopPropagation`: stop dispatching this update entirely.
    Stop,
}

/// The 33 handler kinds, one per Kurigram handler class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HandlerKind {
    /// Any update. This is a Rust-side extension: Kurigram's base
    /// `Handler` never matches in its dispatcher, so `Any` is defined here
    /// to run exactly once per update, in group order, receiving the
    /// classified event when one exists and the raw update otherwise.
    Any,
    /// New message.
    Message,
    /// Edited message.
    EditedMessage,
    /// Deleted messages.
    DeletedMessages,
    /// Callback query.
    CallbackQuery,
    /// Inline query.
    InlineQuery,
    /// Chosen inline result.
    ChosenInlineResult,
    /// Chat member updated.
    ChatMemberUpdated,
    /// Chat join request.
    ChatJoinRequest,
    /// User status.
    UserStatus,
    /// Poll.
    Poll,
    /// Pre-checkout query.
    PreCheckoutQuery,
    /// Shipping query.
    ShippingQuery,
    /// Message reaction.
    MessageReaction,
    /// Message reaction count.
    MessageReactionCount,
    /// Chat boost.
    ChatBoost,
    /// Purchased paid media.
    PurchasedPaidMedia,
    /// Business connection.
    BusinessConnection,
    /// Business message.
    BusinessMessage,
    /// Edited business message.
    EditedBusinessMessage,
    /// Deleted business messages.
    DeletedBusinessMessages,
    /// Managed bot updated.
    ManagedBotUpdated,
    /// Guest message.
    GuestMessage,
    /// Widget query.
    WidgetQuery,
    /// Shared widget query.
    SharedWidgetQuery,
    /// Story.
    Story,
    /// Stopped message generation.
    StoppedMessageGeneration,
    /// Raw update, before any parsing.
    RawUpdate,
    /// Client connected.
    Connect,
    /// Client disconnected.
    Disconnect,
    /// Client started.
    Start,
    /// Client stopped.
    Stop,
    /// Handler error.
    Error,
}

/// Media classification of a message, for the media filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    /// Photo.
    Photo,
    /// Video.
    Video,
    /// Animation (GIF).
    Animation,
    /// Audio file.
    Audio,
    /// Voice note.
    Voice,
    /// Video note.
    VideoNote,
    /// Sticker.
    Sticker,
    /// Document.
    Document,
    /// Contact.
    Contact,
    /// Location.
    Location,
    /// Live location.
    LiveLocation,
    /// Venue.
    Venue,
    /// Web page preview.
    WebPage,
    /// Poll.
    Poll,
    /// Dice.
    Dice,
    /// Game.
    Game,
    /// Giveaway.
    Giveaway,
    /// Giveaway winners.
    GiveawayWinners,
    /// Paid media.
    PaidMedia,
    /// Story.
    Story,
    /// Invoice / successful payment.
    Invoice,
    /// Checklist.
    Checklist,
    /// Widget.
    Widget,
    /// Anything else.
    Other,
}

/// What a filter and a message callback see of a message, extracted from the
/// raw TL message. Phase 5 replaces this with the full `Message` type.
#[derive(Debug, Clone, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct MessageView {
    /// Message id.
    pub id: i32,
    /// High-level chat id.
    pub chat_id: i64,
    /// Sender user id, when the sender is a user.
    pub from_id: Option<i64>,
    /// Sender chat id, when sent as a chat/channel.
    pub sender_chat_id: Option<i64>,
    /// Outgoing message.
    pub out: bool,
    /// The account was mentioned.
    pub mentioned: bool,
    /// Text, or the media caption.
    pub text: String,
    /// Media classification, when the message carries media.
    pub media: Option<MediaKind>,
    /// Service action name (`chat_add_user`, `pin_message`, ...), when this
    /// is a service message.
    pub service_action: Option<&'static str>,
    /// Id of the message this replies to.
    pub reply_to_id: Option<i32>,
    /// The reply carries a quote.
    pub has_quote: bool,
    /// Forwarded from somewhere.
    pub forwarded: bool,
    /// Sent via an inline bot.
    pub via_bot_id: Option<i64>,
    /// Album group id.
    pub grouped_id: Option<i64>,
    /// Send date.
    pub date: i32,
    /// Edit date, when edited.
    pub edit_date: Option<i32>,
    /// Pinned.
    pub pinned: bool,
    /// Sent from the scheduled queue.
    pub from_scheduled: bool,
    /// Scheduled (not yet sent).
    pub scheduled: bool,
    /// Paid message (stars).
    pub paid: bool,
    /// Self-destruct timer, when set.
    pub ttl_period: Option<i32>,
    /// Has an inline keyboard.
    pub inline_keyboard: bool,
    /// Has a reply keyboard.
    pub reply_keyboard: bool,
    /// Business connection id, for business messages.
    pub business_connection_id: Option<String>,
    /// Ephemeral message.
    pub ephemeral: bool,
    /// Media carries a spoiler.
    pub media_spoiler: bool,
}

fn media_kind(media: &MessageMedia) -> MediaKind {
    use mgngram_tl::generated::types::DocumentAttribute;
    match media {
        MessageMedia::MessageMediaPhoto { .. } => MediaKind::Photo,
        MessageMedia::MessageMediaGeo { .. } => MediaKind::Location,
        MessageMedia::MessageMediaGeoLive { .. } => MediaKind::LiveLocation,
        MessageMedia::MessageMediaContact { .. } => MediaKind::Contact,
        MessageMedia::MessageMediaWebPage { .. } => MediaKind::WebPage,
        MessageMedia::MessageMediaVenue { .. } => MediaKind::Venue,
        MessageMedia::MessageMediaGame { .. } => MediaKind::Game,
        MessageMedia::MessageMediaInvoice { .. } => MediaKind::Invoice,
        MessageMedia::MessageMediaPoll { .. } => MediaKind::Poll,
        MessageMedia::MessageMediaDice { .. } => MediaKind::Dice,
        MessageMedia::MessageMediaStory { .. } => MediaKind::Story,
        MessageMedia::MessageMediaGiveaway { .. } => MediaKind::Giveaway,
        MessageMedia::MessageMediaGiveawayResults { .. } => MediaKind::GiveawayWinners,
        MessageMedia::MessageMediaPaidMedia { .. } => MediaKind::PaidMedia,
        MessageMedia::MessageMediaToDo { .. } => MediaKind::Checklist,
        MessageMedia::MessageMediaWidget { .. } => MediaKind::Widget,
        MessageMedia::MessageMediaDocument { document, .. } => {
            use mgngram_tl::generated::types::Document;
            if let Document::Document {
                mime_type,
                attributes,
                ..
            } = document
                .as_deref()
                .unwrap_or(&Document::DocumentEmpty { id: 0 })
            {
                for attribute in attributes {
                    match &**attribute {
                        DocumentAttribute::DocumentAttributeSticker { .. } => {
                            return MediaKind::Sticker;
                        }
                        DocumentAttribute::DocumentAttributeAnimated => {
                            return MediaKind::Animation;
                        }
                        DocumentAttribute::DocumentAttributeAudio { voice, .. } => {
                            return if *voice {
                                MediaKind::Voice
                            } else {
                                MediaKind::Audio
                            };
                        }
                        DocumentAttribute::DocumentAttributeVideo { round_message, .. } => {
                            return if *round_message {
                                MediaKind::VideoNote
                            } else {
                                MediaKind::Video
                            };
                        }
                        _ => {}
                    }
                }
                if mime_type.starts_with("video/") {
                    return MediaKind::Video;
                }
                if mime_type.starts_with("audio/") {
                    return MediaKind::Audio;
                }
            }
            MediaKind::Document
        }
        _ => MediaKind::Other,
    }
}

fn service_action_name(action: &mgngram_tl::generated::types::MessageAction) -> &'static str {
    use mgngram_tl::generated::types::MessageAction as A;
    match action {
        A::MessageActionChatCreate { .. } => "group_chat_created",
        A::MessageActionChatEditTitle { .. } => "new_chat_title",
        A::MessageActionChatEditPhoto { .. } => "new_chat_photo",
        A::MessageActionChatDeletePhoto => "delete_chat_photo",
        A::MessageActionChatAddUser { .. }
        | A::MessageActionChatJoinedByLink { .. }
        | A::MessageActionChatJoinedByRequest
        | A::MessageActionChatJoinedViaCommunity { .. } => "new_chat_members",
        A::MessageActionChatDeleteUser { .. } => "left_chat_member",
        // Channel vs supergroup creation cannot be told apart from the
        // action alone; Kurigram reads the chat type from the chats map.
        // The view records channel creation and the supergroup filter
        // additionally requires the chat to be a known supergroup.
        A::MessageActionChannelCreate { .. } => "channel_chat_created",
        A::MessageActionChatMigrateTo { .. } => "migrate_to_chat_id",
        A::MessageActionChannelMigrateFrom { .. } => "migrate_from_chat_id",
        A::MessageActionPinMessage => "pinned_message",
        A::MessageActionGameScore { .. } => "game_high_score",
        A::MessageActionPaymentSent { .. } | A::MessageActionPaymentSentMe { .. } => {
            "successful_payment"
        }
        A::MessageActionGroupCall { duration, .. } => {
            if duration.is_some() {
                "video_chat_ended"
            } else {
                "video_chat_started"
            }
        }
        A::MessageActionInviteToGroupCall { .. } => "video_chat_members_invited",
        A::MessageActionGiftCode { .. } => "gift_code",
        A::MessageActionStarGift { .. } | A::MessageActionStarGiftUnique { .. } => "gift",
        A::MessageActionRequestedPeer { peers, .. } => {
            if peers
                .iter()
                .any(|peer| !matches!(&**peer, Peer::PeerUser { .. }))
            {
                "chat_shared"
            } else {
                "users_shared"
            }
        }
        A::MessageActionRequestedPeerSentMe { peers, .. } => {
            use mgngram_tl::generated::types::RequestedPeer;
            if peers.iter().any(|peer| {
                matches!(
                    &**peer,
                    RequestedPeer::RequestedPeerChat { .. }
                        | RequestedPeer::RequestedPeerChannel { .. }
                )
            }) {
                "chat_shared"
            } else {
                "users_shared"
            }
        }
        A::MessageActionStarGiftPurchaseOffer {
            accepted, declined, ..
        } => {
            if *accepted {
                "gift_offer_accepted"
            } else if *declined {
                "gift_offer_rejected"
            } else {
                "gift_offer"
            }
        }
        A::MessageActionStarGiftPurchaseOfferDeclined { .. } => "gift_offer_rejected",
        _ => "service",
    }
}

fn media_has_spoiler(media: &MessageMedia) -> bool {
    match media {
        MessageMedia::MessageMediaPhoto { spoiler, .. }
        | MessageMedia::MessageMediaDocument { spoiler, .. } => *spoiler,
        _ => false,
    }
}

impl MessageView {
    /// Extracts the view from a raw TL message, or `None` for an empty one.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn from_tl(message: &TlMessage) -> Option<Self> {
        match message {
            TlMessage::MessageEmpty { .. } => None,
            TlMessage::Message {
                out,
                mentioned,
                pinned,
                from_scheduled,
                id,
                from_id,
                peer_id,
                fwd_from,
                via_bot_id,
                reply_to,
                date,
                message,
                media,
                reply_markup,
                edit_date,
                grouped_id,
                ttl_period,
                paid_message_stars,
                ..
            } => {
                let (from_id, sender_chat_id) = match from_id.as_deref() {
                    Some(Peer::PeerUser { user_id }) => (Some(*user_id), None),
                    Some(peer) => (None, Some(get_peer_id(peer))),
                    None => (None, None),
                };
                let (reply_to_id, has_quote) = match reply_to.as_deref() {
                    Some(
                        mgngram_tl::generated::types::MessageReplyHeader::MessageReplyHeader {
                            reply_to_msg_id,
                            quote_text,
                            ..
                        },
                    ) => (*reply_to_msg_id, quote_text.is_some()),
                    _ => (None, false),
                };
                let (inline_keyboard, reply_keyboard) = match reply_markup.as_deref() {
                    Some(ReplyMarkup::ReplyInlineMarkup { .. }) => (true, false),
                    Some(
                        ReplyMarkup::ReplyKeyboardMarkup { .. }
                        | ReplyMarkup::ReplyKeyboardForceReply { .. },
                    ) => (false, true),
                    _ => (false, false),
                };
                Some(Self {
                    id: *id,
                    chat_id: get_peer_id(peer_id),
                    from_id,
                    sender_chat_id,
                    out: *out,
                    mentioned: *mentioned,
                    text: message.clone(),
                    media: media.as_deref().map(media_kind),
                    service_action: None,
                    reply_to_id,
                    has_quote,
                    forwarded: fwd_from.is_some(),
                    via_bot_id: *via_bot_id,
                    grouped_id: *grouped_id,
                    date: *date,
                    edit_date: *edit_date,
                    pinned: *pinned,
                    from_scheduled: *from_scheduled,
                    scheduled: false,
                    paid: paid_message_stars.is_some(),
                    ttl_period: *ttl_period,
                    inline_keyboard,
                    reply_keyboard,
                    business_connection_id: None,
                    ephemeral: false,
                    media_spoiler: media.as_deref().is_some_and(media_has_spoiler),
                })
            }
            TlMessage::MessageService {
                out,
                mentioned,
                id,
                from_id,
                peer_id,
                reply_to,
                date,
                action,
                ..
            } => {
                let (from_id, sender_chat_id) = match from_id.as_deref() {
                    Some(Peer::PeerUser { user_id }) => (Some(*user_id), None),
                    Some(peer) => (None, Some(get_peer_id(peer))),
                    None => (None, None),
                };
                Some(Self {
                    id: *id,
                    chat_id: get_peer_id(peer_id),
                    from_id,
                    sender_chat_id,
                    out: *out,
                    mentioned: *mentioned,
                    text: String::new(),
                    media: None,
                    service_action: Some(service_action_name(action)),
                    reply_to_id: match reply_to.as_deref() {
                        Some(
                            mgngram_tl::generated::types::MessageReplyHeader::MessageReplyHeader {
                                reply_to_msg_id,
                                ..
                            },
                        ) => *reply_to_msg_id,
                        _ => None,
                    },
                    date: *date,
                    ..Self::default()
                })
            }
        }
    }
}

/// A chat member change, extracted from `UpdateChatParticipant` /
/// `UpdateChannelParticipant`: who changed, who caused it, and the old and
/// new participant states by name (`member`, `admin`, `creator`, `banned`,
/// `left`), with absence kept explicit when Telegram sends no state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMemberView {
    /// High-level chat id.
    pub chat_id: i64,
    /// User whose membership changed.
    pub user_id: i64,
    /// User who caused the change.
    pub actor_id: i64,
    /// Change date.
    pub date: i32,
    /// Participant state before, when sent.
    pub old_status: Option<&'static str>,
    /// Participant state after, when sent.
    pub new_status: Option<&'static str>,
    /// Joined via a chatlist folder (channel participants only).
    pub via_chatlist: bool,
}

fn chat_participant_status(
    participant: &mgngram_tl::generated::types::ChatParticipant,
) -> &'static str {
    use mgngram_tl::generated::types::ChatParticipant as P;
    match participant {
        P::ChatParticipant { .. } => "member",
        P::ChatParticipantCreator { .. } => "creator",
        P::ChatParticipantAdmin { .. } => "admin",
    }
}

fn channel_participant_status(
    participant: &mgngram_tl::generated::types::ChannelParticipant,
) -> &'static str {
    use mgngram_tl::generated::types::ChannelParticipant as P;
    match participant {
        P::ChannelParticipant { .. } | P::ChannelParticipantSelf { .. } => "member",
        P::ChannelParticipantCreator { .. } => "creator",
        P::ChannelParticipantAdmin { .. } => "admin",
        P::ChannelParticipantBanned { left, .. } => {
            if *left {
                "left"
            } else {
                "banned"
            }
        }
        P::ChannelParticipantLeft { .. } => "left",
    }
}

/// Extracts the chat member view from a participant update, when it is one.
#[must_use]
pub fn chat_member_view_of(update: &Update) -> Option<ChatMemberView> {
    match update {
        Update::UpdateChatParticipant {
            chat_id,
            date,
            actor_id,
            user_id,
            prev_participant,
            new_participant,
            ..
        } => Some(ChatMemberView {
            chat_id: -*chat_id,
            user_id: *user_id,
            actor_id: *actor_id,
            date: *date,
            old_status: prev_participant.as_deref().map(chat_participant_status),
            new_status: new_participant.as_deref().map(chat_participant_status),
            via_chatlist: false,
        }),
        Update::UpdateChannelParticipant {
            via_chatlist,
            channel_id,
            date,
            actor_id,
            user_id,
            prev_participant,
            new_participant,
            ..
        } => Some(ChatMemberView {
            chat_id: crate::storage::ZERO_CHANNEL_ID - channel_id,
            user_id: *user_id,
            actor_id: *actor_id,
            date: *date,
            old_status: prev_participant.as_deref().map(channel_participant_status),
            new_status: new_participant.as_deref().map(channel_participant_status),
            via_chatlist: *via_chatlist,
        }),
        _ => None,
    }
}

/// One event handed to handlers.
#[derive(Debug, Clone)]
pub enum Event {
    /// A message-carrying event with its extracted view.
    Message(MessageView),
    /// A chat member change with its extracted view.
    ChatMember(ChatMemberView),
    /// Any other event, carrying its raw TL update.
    Raw(Box<Update>),
    /// A lifecycle event (connect/start/stop/disconnect/error) with no update.
    Lifecycle,
}

impl Event {
    /// The message view, when this event carries one.
    #[must_use]
    pub fn message(&self) -> Option<&MessageView> {
        match self {
            Event::Message(view) => Some(view),
            _ => None,
        }
    }
}

/// Classifies a raw TL update into its handler kind, following Kurigram's
/// dispatcher update tuples exactly. Unmapped updates return `None` and are
/// only seen by raw handlers.
#[must_use]
pub fn classify(update: &Update) -> Option<HandlerKind> {
    use HandlerKind as K;
    Some(match update {
        Update::UpdateNewMessage { .. }
        | Update::UpdateNewChannelMessage { .. }
        | Update::UpdateNewScheduledMessage { .. }
        | Update::UpdateNewEphemeralMessage { .. } => K::Message,
        Update::UpdateEditMessage { .. }
        | Update::UpdateEditChannelMessage { .. }
        | Update::UpdateEditEphemeralMessage { .. } => K::EditedMessage,
        Update::UpdateDeleteMessages { .. }
        | Update::UpdateDeleteChannelMessages { .. }
        | Update::UpdateDeleteScheduledMessages { .. }
        | Update::UpdateDeleteEphemeralMessages { .. } => K::DeletedMessages,
        Update::UpdateBotCallbackQuery { .. }
        | Update::UpdateInlineBotCallbackQuery { .. }
        | Update::UpdateBusinessBotCallbackQuery { .. }
        | Update::UpdateEphemeralBotCallbackQuery { .. } => K::CallbackQuery,
        Update::UpdateChatParticipant { .. } | Update::UpdateChannelParticipant { .. } => {
            K::ChatMemberUpdated
        }
        Update::UpdateUserStatus { .. } => K::UserStatus,
        Update::UpdateBotInlineQuery { .. } => K::InlineQuery,
        Update::UpdateBotWidgetQuery { .. } | Update::UpdateInlineBotWidgetQuery { .. } => {
            K::WidgetQuery
        }
        Update::UpdateBotWidgetCopyQuery { .. } => K::SharedWidgetQuery,
        Update::UpdateMessagePoll { .. } | Update::UpdateMessagePollVote { .. } => K::Poll,
        Update::UpdateBotInlineSend { .. } => K::ChosenInlineResult,
        Update::UpdateBotChatInviteRequester { .. } => K::ChatJoinRequest,
        Update::UpdateStory { .. } => K::Story,
        Update::UpdateBotPrecheckoutQuery { .. } => K::PreCheckoutQuery,
        Update::UpdateBotShippingQuery { .. } => K::ShippingQuery,
        Update::UpdateBotMessageReaction { .. } => K::MessageReaction,
        Update::UpdateBotMessageReactions { .. } => K::MessageReactionCount,
        Update::UpdateBotChatBoost { .. } => K::ChatBoost,
        Update::UpdateBotPurchasedPaidMedia { .. } => K::PurchasedPaidMedia,
        Update::UpdateBotBusinessConnect { .. } => K::BusinessConnection,
        Update::UpdateBotNewBusinessMessage { .. } => K::BusinessMessage,
        Update::UpdateBotEditBusinessMessage { .. } => K::EditedBusinessMessage,
        Update::UpdateBotDeleteBusinessMessage { .. } => K::DeletedBusinessMessages,
        Update::UpdateManagedBot { .. } => K::ManagedBotUpdated,
        Update::UpdateBotGuestChatQuery { .. } => K::GuestMessage,
        Update::UpdateUserTyping { action, .. }
        | Update::UpdateChatUserTyping { action, .. }
        | Update::UpdateChannelUserTyping { action, .. }
            if matches!(
                &**action,
                mgngram_tl::generated::types::SendMessageAction::SendMessageStopDraftAction { .. }
            ) =>
        {
            K::StoppedMessageGeneration
        }
        _ => return None,
    })
}

/// Extracts the message view from a message-carrying update, when it has one.
#[must_use]
pub fn message_view_of(update: &Update) -> Option<MessageView> {
    if let Update::UpdateNewEphemeralMessage { message }
    | Update::UpdateEditEphemeralMessage { message } = update
    {
        let mgngram_tl::generated::types::EphemeralMessage::EphemeralMessage {
            out,
            id,
            from_id,
            peer_id,
            date,
            message: text,
            media,
            reply_markup,
            reply_to,
            ..
        } = &**message;
        let (from_user, sender_chat_id) = match &**from_id {
            Peer::PeerUser { user_id } => (Some(*user_id), None),
            peer => (None, Some(get_peer_id(peer))),
        };
        return Some(MessageView {
            id: *id,
            chat_id: peer_id.as_deref().map_or(0, get_peer_id),
            from_id: from_user,
            sender_chat_id,
            out: *out,
            text: text.clone(),
            media: media.as_deref().map(media_kind),
            media_spoiler: media.as_deref().is_some_and(media_has_spoiler),
            reply_to_id: match reply_to.as_deref() {
                Some(mgngram_tl::generated::types::MessageReplyHeader::MessageReplyHeader {
                    reply_to_msg_id,
                    ..
                }) => *reply_to_msg_id,
                _ => None,
            },
            date: *date,
            inline_keyboard: matches!(
                reply_markup.as_deref(),
                Some(ReplyMarkup::ReplyInlineMarkup { .. })
            ),
            ephemeral: true,
            ..MessageView::default()
        });
    }
    let (message, scheduled, business_connection_id, ephemeral) = match update {
        Update::UpdateNewMessage { message, .. }
        | Update::UpdateNewChannelMessage { message, .. }
        | Update::UpdateEditMessage { message, .. }
        | Update::UpdateEditChannelMessage { message, .. } => (message, false, None, false),
        Update::UpdateNewScheduledMessage { message, .. } => (message, true, None, false),
        Update::UpdateBotNewBusinessMessage {
            message,
            connection_id,
            ..
        }
        | Update::UpdateBotEditBusinessMessage {
            message,
            connection_id,
            ..
        } => (message, false, Some(connection_id.clone()), false),
        Update::UpdateBotGuestChatQuery { message, .. } => {
            // Guest messages parse like new messages; the query id is not
            // part of the view yet.
            (message, false, None, false)
        }
        _ => return None,
    };
    let mut view = MessageView::from_tl(message)?;
    view.scheduled = scheduled;
    view.business_connection_id = business_connection_id;
    view.ephemeral = ephemeral;
    Some(view)
}

/// A registered handler: kind, optional filter, and callback.
pub struct Handler {
    /// Which events this handler receives.
    pub kind: HandlerKind,
    /// Filter that must pass, when set.
    pub filter: Option<Filter>,
    /// The callback.
    pub callback: Box<dyn FnMut(&Event) -> Propagation + Send>,
}

impl Handler {
    /// Creates a handler without a filter.
    pub fn new(
        kind: HandlerKind,
        callback: impl FnMut(&Event) -> Propagation + Send + 'static,
    ) -> Self {
        Self {
            kind,
            filter: None,
            callback: Box::new(callback),
        }
    }

    /// Creates a handler with a filter.
    pub fn with_filter(
        kind: HandlerKind,
        filter: Filter,
        callback: impl FnMut(&Event) -> Propagation + Send + 'static,
    ) -> Self {
        Self {
            kind,
            filter: Some(filter),
            callback: Box::new(callback),
        }
    }

    /// A message handler, Kurigram's `MessageHandler`.
    pub fn message(callback: impl FnMut(&MessageView) -> Propagation + Send + 'static) -> Self {
        Self::message_with(None, callback)
    }

    /// A filtered message handler.
    pub fn message_filtered(
        filter: Filter,
        callback: impl FnMut(&MessageView) -> Propagation + Send + 'static,
    ) -> Self {
        Self::message_with(Some(filter), callback)
    }

    fn message_with(
        filter: Option<Filter>,
        mut callback: impl FnMut(&MessageView) -> Propagation + Send + 'static,
    ) -> Self {
        Self {
            kind: HandlerKind::Message,
            filter,
            callback: Box::new(move |event| match event.message() {
                Some(view) => callback(view),
                None => Propagation::Continue,
            }),
        }
    }
}
