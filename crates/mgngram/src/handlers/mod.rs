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
    /// This replies to a story (no message id is carried for it).
    pub reply_to_story: bool,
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
    /// Message retention timer, when set. Not the media timer.
    pub ttl_period: Option<i32>,
    /// Media self-destruct timer (`ttl_seconds`), when set.
    pub media_ttl_seconds: Option<i32>,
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

fn media_kind(media: &MessageMedia) -> Option<MediaKind> {
    use mgngram_tl::generated::types::DocumentAttribute;
    match media {
        // Empty media is no media: a plain text message must not
        // classify as MediaKind::Other (issue #26 item 11).
        MessageMedia::MessageMediaEmpty => None,
        MessageMedia::MessageMediaPhoto { .. } => Some(MediaKind::Photo),
        MessageMedia::MessageMediaGeo { .. } => Some(MediaKind::Location),
        MessageMedia::MessageMediaGeoLive { .. } => Some(MediaKind::LiveLocation),
        MessageMedia::MessageMediaContact { .. } => Some(MediaKind::Contact),
        MessageMedia::MessageMediaWebPage { .. } => Some(MediaKind::WebPage),
        MessageMedia::MessageMediaVenue { .. } => Some(MediaKind::Venue),
        MessageMedia::MessageMediaGame { .. } => Some(MediaKind::Game),
        MessageMedia::MessageMediaInvoice { .. } => Some(MediaKind::Invoice),
        MessageMedia::MessageMediaPoll { .. } => Some(MediaKind::Poll),
        MessageMedia::MessageMediaDice { .. } => Some(MediaKind::Dice),
        MessageMedia::MessageMediaStory { .. } => Some(MediaKind::Story),
        MessageMedia::MessageMediaGiveaway { .. } => Some(MediaKind::Giveaway),
        MessageMedia::MessageMediaGiveawayResults { .. } => Some(MediaKind::GiveawayWinners),
        MessageMedia::MessageMediaPaidMedia { .. } => Some(MediaKind::PaidMedia),
        MessageMedia::MessageMediaToDo { .. } => Some(MediaKind::Checklist),
        MessageMedia::MessageMediaWidget { .. } => Some(MediaKind::Widget),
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
                // Collect first, then apply Kurigram's precedence, so the
                // classification never depends on attribute order:
                // animated (round video stays a video note), sticker,
                // video, audio.
                let mut animated = false;
                let mut sticker = false;
                let mut video_round = None;
                let mut audio_voice = None;
                for attribute in attributes {
                    match &**attribute {
                        DocumentAttribute::DocumentAttributeAnimated => animated = true,
                        DocumentAttribute::DocumentAttributeSticker { .. } => sticker = true,
                        DocumentAttribute::DocumentAttributeVideo { round_message, .. } => {
                            video_round = Some(*round_message);
                        }
                        DocumentAttribute::DocumentAttributeAudio { voice, .. } => {
                            audio_voice = Some(*voice);
                        }
                        _ => {}
                    }
                }
                if animated {
                    return Some(if video_round == Some(true) {
                        MediaKind::VideoNote
                    } else {
                        MediaKind::Animation
                    });
                }
                if sticker {
                    return Some(MediaKind::Sticker);
                }
                if let Some(round_message) = video_round {
                    return Some(if round_message {
                        MediaKind::VideoNote
                    } else {
                        MediaKind::Video
                    });
                }
                if let Some(voice) = audio_voice {
                    return Some(if voice {
                        MediaKind::Voice
                    } else {
                        MediaKind::Audio
                    });
                }
                if mime_type.starts_with("video/") {
                    return Some(MediaKind::Video);
                }
                if mime_type.starts_with("audio/") {
                    return Some(MediaKind::Audio);
                }
            }
            Some(MediaKind::Document)
        }
        _ => Some(MediaKind::Other),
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

/// The media self-destruct timer, when the media carries one.
fn media_ttl_seconds(media: &MessageMedia) -> Option<i32> {
    match media {
        MessageMedia::MessageMediaPhoto { ttl_seconds, .. }
        | MessageMedia::MessageMediaDocument { ttl_seconds, .. } => *ttl_seconds,
        _ => None,
    }
}

/// Reply fields shared by every extraction path: message id, quote
/// presence, story-reply presence. A story id never lands in the
/// message-id field.
fn reply_fields(
    reply_to: Option<&mgngram_tl::generated::types::MessageReplyHeader>,
) -> (Option<i32>, bool, bool) {
    use mgngram_tl::generated::types::MessageReplyHeader as R;
    match reply_to {
        Some(R::MessageReplyHeader {
            reply_to_msg_id,
            quote_text,
            ..
        }) => (*reply_to_msg_id, quote_text.is_some(), false),
        Some(R::MessageReplyStoryHeader { .. }) => (None, false, true),
        None => (None, false, false),
    }
}

/// Sender fields shared by every extraction path. An incoming private
/// message with no explicit sender was sent by the peer itself; the
/// remote peer is never inferred as the sender of an outgoing message.
fn sender_fields(from_id: Option<&Peer>, peer_id: &Peer, out: bool) -> (Option<i64>, Option<i64>) {
    match from_id {
        Some(Peer::PeerUser { user_id }) => (Some(*user_id), None),
        Some(peer) => (None, Some(get_peer_id(peer))),
        None if !out => match peer_id {
            Peer::PeerUser { user_id } => (Some(*user_id), None),
            _ => (None, None),
        },
        None => (None, None),
    }
}

/// Keyboard fields shared by every extraction path: inline markup is an
/// inline keyboard, reply markup is a reply keyboard, and force-reply
/// markup is neither.
fn keyboard_fields(reply_markup: Option<&ReplyMarkup>) -> (bool, bool) {
    match reply_markup {
        Some(ReplyMarkup::ReplyInlineMarkup { .. }) => (true, false),
        Some(ReplyMarkup::ReplyKeyboardMarkup { .. }) => (false, true),
        _ => (false, false),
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
                let (from_id, sender_chat_id) = sender_fields(from_id.as_deref(), peer_id, *out);
                let (reply_to_id, has_quote, reply_to_story) = reply_fields(reply_to.as_deref());
                let (inline_keyboard, reply_keyboard) = keyboard_fields(reply_markup.as_deref());
                Some(Self {
                    id: *id,
                    chat_id: get_peer_id(peer_id),
                    from_id,
                    sender_chat_id,
                    out: *out,
                    mentioned: *mentioned,
                    text: message.clone(),
                    media: media.as_deref().and_then(media_kind),
                    service_action: None,
                    reply_to_id,
                    reply_to_story,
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
                    media_ttl_seconds: media.as_deref().and_then(media_ttl_seconds),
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
                let (from_id, sender_chat_id) = sender_fields(from_id.as_deref(), peer_id, *out);
                let (reply_to_id, has_quote, reply_to_story) = reply_fields(reply_to.as_deref());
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
                    reply_to_id,
                    reply_to_story,
                    has_quote,
                    date: *date,
                    ..Self::default()
                })
            }
        }
    }
}

/// A chat member change, extracted from `UpdateChatParticipant` /
/// `UpdateChannelParticipant`: who changed, who caused it, and the old and
/// new participant states by name (`member`, `admin`, `creator`,
/// `restricted`, `banned`, `left`), with absence kept explicit when
/// Telegram sends no state. A restricted participant is Kurigram's
/// `ChannelParticipantBanned` without `view_messages` denied; `banned`
/// requires that denial. Rank, membership, send permission and the
/// restriction end date are carried exactly as the participant object
/// proves them, never reconstructed from the status name alone.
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
    /// The update's qts, the common-stream position confirming it.
    pub qts: i32,
    /// Participant state before, when sent.
    pub old_status: Option<&'static str>,
    /// Participant state after, when sent.
    pub new_status: Option<&'static str>,
    /// Rank/tag before, when the participant object carries one.
    pub old_rank: Option<String>,
    /// Rank/tag after, when the participant object carries one.
    pub new_rank: Option<String>,
    /// Whether the user was still a member before, when sent.
    pub old_is_member: Option<bool>,
    /// Whether the user is still a member after, when sent.
    pub new_is_member: Option<bool>,
    /// Whether sending was explicitly denied before. `None` when the
    /// participant object carries no banned rights to prove either way.
    pub old_can_send_messages: Option<bool>,
    /// Whether sending is explicitly denied after, on the same terms.
    pub new_can_send_messages: Option<bool>,
    /// Restriction/ban end date before, when banned rights carry one.
    pub old_restricted_until_date: Option<i32>,
    /// Restriction/ban end date after, when banned rights carry one.
    pub new_restricted_until_date: Option<i32>,
    /// Joined via a chatlist folder (channel participants only).
    pub via_chatlist: bool,
}

/// The facts one participant object proves, extracted without inventing
/// the fields it does not carry.
#[derive(Default)]
struct ParticipantFacts {
    status: Option<&'static str>,
    rank: Option<String>,
    is_member: Option<bool>,
    can_send_messages: Option<bool>,
    restricted_until_date: Option<i32>,
}

fn chat_participant_facts(
    participant: Option<&mgngram_tl::generated::types::ChatParticipant>,
) -> ParticipantFacts {
    use mgngram_tl::generated::types::ChatParticipant as P;
    let Some(participant) = participant else {
        return ParticipantFacts::default();
    };
    let (status, rank) = match participant {
        P::ChatParticipant { rank, .. } => ("member", rank),
        P::ChatParticipantCreator { rank, .. } => ("creator", rank),
        P::ChatParticipantAdmin { rank, .. } => ("admin", rank),
    };
    ParticipantFacts {
        status: Some(status),
        rank: rank.clone(),
        is_member: Some(true),
        can_send_messages: None,
        restricted_until_date: None,
    }
}

fn channel_participant_facts(
    participant: Option<&mgngram_tl::generated::types::ChannelParticipant>,
) -> ParticipantFacts {
    use mgngram_tl::generated::types::ChannelParticipant as P;
    let Some(participant) = participant else {
        return ParticipantFacts::default();
    };
    match participant {
        P::ChannelParticipant { rank, .. } | P::ChannelParticipantSelf { rank, .. } => {
            ParticipantFacts {
                status: Some("member"),
                rank: rank.clone(),
                is_member: Some(true),
                ..ParticipantFacts::default()
            }
        }
        P::ChannelParticipantCreator { rank, .. } => ParticipantFacts {
            status: Some("creator"),
            rank: rank.clone(),
            is_member: Some(true),
            ..ParticipantFacts::default()
        },
        P::ChannelParticipantAdmin { rank, .. } => ParticipantFacts {
            status: Some("admin"),
            rank: rank.clone(),
            is_member: Some(true),
            ..ParticipantFacts::default()
        },
        P::ChannelParticipantBanned {
            left,
            banned_rights,
            rank,
            ..
        } => {
            let mgngram_tl::generated::types::ChatBannedRights::ChatBannedRights {
                view_messages,
                send_messages,
                until_date,
                ..
            } = &**banned_rights;
            ParticipantFacts {
                // Kurigram's rule: banned only when viewing is denied;
                // every other banned-rights participant is restricted
                // (muted), whether or not they already left.
                status: Some(if *view_messages {
                    "banned"
                } else {
                    "restricted"
                }),
                rank: rank.clone(),
                is_member: Some(!*left),
                can_send_messages: Some(!*send_messages),
                restricted_until_date: Some(*until_date),
            }
        }
        P::ChannelParticipantLeft { .. } => ParticipantFacts {
            status: Some("left"),
            rank: None,
            is_member: Some(false),
            ..ParticipantFacts::default()
        },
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
            qts,
            ..
        } => {
            let old = chat_participant_facts(prev_participant.as_deref());
            let new = chat_participant_facts(new_participant.as_deref());
            Some(ChatMemberView {
                chat_id: chat_id.saturating_neg(),
                user_id: *user_id,
                actor_id: *actor_id,
                date: *date,
                qts: *qts,
                old_status: old.status,
                new_status: new.status,
                old_rank: old.rank,
                new_rank: new.rank,
                old_is_member: old.is_member,
                new_is_member: new.is_member,
                old_can_send_messages: old.can_send_messages,
                new_can_send_messages: new.can_send_messages,
                old_restricted_until_date: old.restricted_until_date,
                new_restricted_until_date: new.restricted_until_date,
                via_chatlist: false,
            })
        }
        Update::UpdateChannelParticipant {
            via_chatlist,
            channel_id,
            date,
            actor_id,
            user_id,
            prev_participant,
            new_participant,
            qts,
            ..
        } => {
            let old = channel_participant_facts(prev_participant.as_deref());
            let new = channel_participant_facts(new_participant.as_deref());
            Some(ChatMemberView {
                chat_id: crate::storage::ZERO_CHANNEL_ID.saturating_sub(*channel_id),
                user_id: *user_id,
                actor_id: *actor_id,
                date: *date,
                qts: *qts,
                old_status: old.status,
                new_status: new.status,
                old_rank: old.rank,
                new_rank: new.rank,
                old_is_member: old.is_member,
                new_is_member: new.is_member,
                old_can_send_messages: old.can_send_messages,
                new_can_send_messages: new.can_send_messages,
                old_restricted_until_date: old.restricted_until_date,
                new_restricted_until_date: new.restricted_until_date,
                via_chatlist: *via_chatlist,
            })
        }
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
        let (reply_to_id, has_quote, reply_to_story) = reply_fields(reply_to.as_deref());
        let (inline_keyboard, reply_keyboard) = keyboard_fields(reply_markup.as_deref());
        return Some(MessageView {
            id: *id,
            chat_id: peer_id.as_deref().map_or(0, get_peer_id),
            from_id: from_user,
            sender_chat_id,
            out: *out,
            text: text.clone(),
            media: media.as_deref().and_then(media_kind),
            media_spoiler: media.as_deref().is_some_and(media_has_spoiler),
            media_ttl_seconds: media.as_deref().and_then(media_ttl_seconds),
            reply_to_id,
            reply_to_story,
            has_quote,
            date: *date,
            inline_keyboard,
            reply_keyboard,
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

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::{
        Document, DocumentAttribute, EphemeralMessage, MessageAction, MessageMedia,
        MessageReplyHeader,
    };

    fn document_media(attributes: Vec<DocumentAttribute>) -> MessageMedia {
        MessageMedia::MessageMediaDocument {
            nopremium: false,
            spoiler: false,
            video: false,
            round: false,
            voice: false,
            document: Some(Box::new(Document::Document {
                id: 1,
                access_hash: 2,
                file_reference: vec![],
                date: 0,
                mime_type: "video/mp4".to_string(),
                size: 10,
                thumbs: None,
                video_thumbs: None,
                dc_id: 2,
                attributes: attributes.into_iter().map(Box::new).collect(),
            })),
            alt_documents: None,
            video_cover: None,
            video_timestamp: None,
            ttl_seconds: Some(15),
        }
    }

    fn video_attr(round_message: bool) -> DocumentAttribute {
        DocumentAttribute::DocumentAttributeVideo {
            round_message,
            supports_streaming: false,
            nosound: false,
            duration: 1.0,
            w: 10,
            h: 10,
            preload_prefix_size: None,
            video_start_ts: None,
            video_codec: None,
        }
    }

    #[test]
    fn document_attribute_precedence_is_order_independent() {
        let animated = DocumentAttribute::DocumentAttributeAnimated;
        assert_eq!(
            media_kind(&document_media(vec![video_attr(false), animated.clone()])),
            Some(MediaKind::Animation)
        );
        assert_eq!(
            media_kind(&document_media(vec![animated.clone(), video_attr(false)])),
            Some(MediaKind::Animation)
        );
        assert_eq!(
            media_kind(&document_media(vec![video_attr(true), animated])),
            Some(MediaKind::VideoNote)
        );
        assert_eq!(
            media_kind(&document_media(vec![video_attr(false)])),
            Some(MediaKind::Video)
        );
        assert_eq!(media_ttl_seconds(&document_media(vec![])), Some(15));
    }

    fn quote_reply() -> MessageReplyHeader {
        MessageReplyHeader::MessageReplyHeader {
            reply_to_scheduled: false,
            forum_topic: false,
            quote: true,
            reply_to_ephemeral: false,
            reply_to_msg_id: Some(5),
            reply_to_peer_id: None,
            reply_from: None,
            reply_media: None,
            reply_to_top_id: None,
            quote_text: Some("quoted".to_string()),
            quote_entities: None,
            quote_offset: None,
            todo_item_id: None,
            poll_option: None,
            quote_rich: None,
        }
    }

    #[test]
    fn ephemeral_extraction_keeps_keyboard_quote_and_story() {
        let update = Update::UpdateNewEphemeralMessage {
            message: Box::new(EphemeralMessage::EphemeralMessage {
                out: false,
                welcome_template: false,
                invert_media: false,
                noforwards: false,
                id: 3,
                from_id: Box::new(Peer::PeerUser { user_id: 7 }),
                peer_id: Some(Box::new(Peer::PeerUser { user_id: 7 })),
                receiver_id: 1,
                top_msg_id: None,
                date: 0,
                message: "hi".to_string(),
                entities: None,
                media: None,
                reply_markup: Some(Box::new(ReplyMarkup::ReplyKeyboardMarkup {
                    resize: false,
                    single_use: false,
                    selective: false,
                    persistent: false,
                    force_reply: false,
                    rows: vec![],
                    placeholder: None,
                })),
                reply_to: Some(Box::new(quote_reply())),
                rich_message: None,
                chat_instance: None,
                anchor_msg_id: None,
            }),
        };
        let view = message_view_of(&update).unwrap();
        assert!(view.reply_keyboard);
        assert!(view.has_quote);
        assert_eq!(view.reply_to_id, Some(5));

        let story = Update::UpdateNewEphemeralMessage {
            message: Box::new(EphemeralMessage::EphemeralMessage {
                out: false,
                welcome_template: false,
                invert_media: false,
                noforwards: false,
                id: 4,
                from_id: Box::new(Peer::PeerUser { user_id: 7 }),
                peer_id: Some(Box::new(Peer::PeerUser { user_id: 7 })),
                receiver_id: 1,
                top_msg_id: None,
                date: 0,
                message: "hi".to_string(),
                entities: None,
                media: None,
                reply_markup: Some(Box::new(ReplyMarkup::ReplyKeyboardForceReply {
                    single_use: false,
                    selective: false,
                    placeholder: None,
                })),
                reply_to: Some(Box::new(MessageReplyHeader::MessageReplyStoryHeader {
                    peer: Box::new(Peer::PeerUser { user_id: 7 }),
                    story_id: 9,
                })),
                rich_message: None,
                chat_instance: None,
                anchor_msg_id: None,
            }),
        };
        let view = message_view_of(&story).unwrap();
        assert!(!view.reply_keyboard);
        assert!(view.reply_to_story);
        assert_eq!(view.reply_to_id, None);
    }

    #[test]
    fn service_extraction_keeps_quote_story_and_implicit_sender() {
        let service = TlMessage::MessageService {
            out: false,
            mentioned: false,
            media_unread: false,
            reactions_are_possible: false,
            silent: false,
            post: false,
            legacy: false,
            id: 6,
            from_id: None,
            peer_id: Box::new(Peer::PeerUser { user_id: 7 }),
            saved_peer_id: None,
            reply_to: Some(Box::new(quote_reply())),
            date: 0,
            action: Box::new(MessageAction::MessageActionPinMessage),
            reactions: None,
            ttl_period: None,
        };
        let view = MessageView::from_tl(&service).unwrap();
        assert!(view.has_quote);
        assert_eq!(view.from_id, Some(7));
    }
    fn plain_message(text: &str, out: bool) -> TlMessage {
        TlMessage::Message {
            out,
            mentioned: false,
            media_unread: false,
            silent: false,
            post: false,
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
            id: 10,
            from_id: None,
            from_boosts_applied: None,
            from_rank: None,
            peer_id: Box::new(Peer::PeerUser { user_id: 7 }),
            saved_peer_id: None,
            fwd_from: None,
            via_bot_id: None,
            via_business_bot_id: None,
            guestchat_via_from: None,
            reply_to: Some(Box::new(MessageReplyHeader::MessageReplyStoryHeader {
                peer: Box::new(Peer::PeerUser { user_id: 7 }),
                story_id: 9,
            })),
            date: 1_700_000_000,
            message: text.to_string(),
            media: Some(Box::new(document_media(vec![]))),
            reply_markup: Some(Box::new(ReplyMarkup::ReplyKeyboardForceReply {
                single_use: false,
                selective: false,
                placeholder: None,
            })),
            entities: None,
            views: None,
            forwards: None,
            replies: None,
            edit_date: None,
            post_author: None,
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
    fn ordinary_extraction_implicit_sender_story_force_reply_and_media_ttl() {
        let view = MessageView::from_tl(&plain_message("hi", false)).unwrap();
        assert_eq!(view.from_id, Some(7));
        assert!(view.reply_to_story);
        assert_eq!(view.reply_to_id, None);
        assert!(!view.reply_keyboard);
        assert_eq!(view.media_ttl_seconds, Some(15));
        // Outgoing: the remote peer is not the sender.
        let view = MessageView::from_tl(&plain_message("hi", true)).unwrap();
        assert_eq!(view.from_id, None);
    }

    #[test]
    fn empty_media_is_no_media() {
        // Issue #26 item 11: MessageMediaEmpty was classified as
        // MediaKind::Other, making filters::media() true and
        // filters::text() false for a plain text message.
        let mut message = plain_message("hi", false);
        if let TlMessage::Message { media, .. } = &mut message {
            *media = Some(Box::new(MessageMedia::MessageMediaEmpty));
        }
        let view = MessageView::from_tl(&message).unwrap();
        assert_eq!(view.media, None);
    }

    #[test]
    fn chat_member_view_distinguishes_restricted_from_banned() {
        use mgngram_tl::generated::types::{ChannelParticipant, ChatBannedRights};
        let rights = |view_messages: bool| ChatBannedRights::ChatBannedRights {
            view_messages,
            send_messages: true,
            send_media: false,
            send_stickers: false,
            send_gifs: false,
            send_games: false,
            send_inline: false,
            embed_links: false,
            send_polls: false,
            change_info: false,
            invite_users: false,
            pin_messages: false,
            manage_topics: false,
            send_photos: false,
            send_videos: false,
            send_roundvideos: false,
            send_audios: false,
            send_voices: false,
            send_docs: false,
            send_plain: false,
            edit_rank: false,
            send_reactions: false,
            manage_linked_peers: false,
            until_date: 1_700_100_000,
        };
        let update = |view_messages: bool, left: bool| Update::UpdateChannelParticipant {
            via_chatlist: false,
            channel_id: 55,
            date: 1_700_000_100,
            actor_id: 99,
            user_id: 7,
            prev_participant: Some(Box::new(ChannelParticipant::ChannelParticipant {
                user_id: 7,
                date: 1_700_000_000,
                subscription_until_date: None,
                rank: Some("member-rank".to_owned()),
            })),
            new_participant: Some(Box::new(ChannelParticipant::ChannelParticipantBanned {
                left,
                peer: Box::new(Peer::PeerUser { user_id: 7 }),
                kicked_by: 99,
                date: 1_700_000_100,
                banned_rights: Box::new(rights(view_messages)),
                rank: None,
            })),
            invite: None,
            qts: 12,
        };
        // Kurigram's rule: restricted (muted) unless viewing is denied.
        let view = chat_member_view_of(&update(false, false)).unwrap();
        assert_eq!(view.qts, 12);
        assert_eq!(view.old_status, Some("member"));
        assert_eq!(view.old_rank.as_deref(), Some("member-rank"));
        assert_eq!(view.new_status, Some("restricted"));
        assert_eq!(view.new_is_member, Some(true));
        assert_eq!(view.new_can_send_messages, Some(false));
        assert_eq!(view.new_restricted_until_date, Some(1_700_100_000));
        let view = chat_member_view_of(&update(true, true)).unwrap();
        assert_eq!(view.new_status, Some("banned"));
        assert_eq!(view.new_is_member, Some(false));
    }

    #[test]
    fn extreme_peer_ids_do_not_overflow() {
        // Untrusted peer ids at the i64 edges must not panic in
        // debug builds or wrap in release builds.
        let basic = Update::UpdateChatParticipant {
            chat_id: i64::MIN,
            date: 1_700_000_100,
            actor_id: 99,
            user_id: 7,
            prev_participant: None,
            new_participant: None,
            invite: None,
            qts: 12,
        };
        assert_eq!(chat_member_view_of(&basic).unwrap().chat_id, i64::MAX);
        let channel = Update::UpdateChannelParticipant {
            via_chatlist: false,
            channel_id: i64::MIN,
            date: 1_700_000_100,
            actor_id: 99,
            user_id: 7,
            prev_participant: None,
            new_participant: None,
            invite: None,
            qts: 12,
        };
        assert_eq!(
            chat_member_view_of(&channel).unwrap().chat_id,
            9_223_371_036_854_775_808
        );
    }
}
