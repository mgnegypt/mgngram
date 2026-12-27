//! Chat admin-log event types, Kurigram's `ChatEvent` family
//! (batch 22): `ChatEvent`, the `ChatEventAction` family, and
//! `ChatEventLogFilters` at `778ab4d`.
//!
//! Kurigram resolves the acting member, approvers, linked chats and
//! group-call participants from the users/chats lists, and fetches
//! the app config to decide `can_report_anti_spam_false_positive`.
//! Resolution here yields `None` for an absent entry with the id
//! kept explicit, and the anti-spam user id is caller-supplied
//! (client work for the methods phase), never invented. Nested
//! types whose own batch has not landed yet (`ChatReactions`,
//! `ChatBackground`, `ForumTopic`) stay whole raw constructors so
//! nothing the server sent is dropped; their explicit fields land
//! with their families. The whole raw event is preserved.
//!
//! Kurigram's `_parse` assigns several actions to the wrong field
//! (join-by-request, wallpaper, active usernames, sign-messages),
//! repeats the sticker-set branch so custom-emoji sticker sets
//! never parse, and has no send-message branch. Those are fixed
//! here at the root: each action lands in its own field, the
//! custom-emoji constructor parses, and send-message stays
//! `Unsupported` with its raw action preserved, as Kurigram's
//! action type already names it.

use crate::enums::ChatEventActionType;
use crate::storage::get_peer_id;
use crate::types::chat::{Chat, ChatPermissions};
use crate::types::chat_member::{ChatInviteLink, ChatMember};
use crate::types::media::Photo;
use crate::types::media_extra::Location;
use crate::types::message::Message;
use crate::types::user::{EmojiStatus, User};
use mgngram_tl::generated::types::{
    ChannelAdminLogEvent as RawChannelAdminLogEvent,
    ChannelAdminLogEventAction as RawChannelAdminLogEventAction,
    ChannelAdminLogEventsFilter as RawChannelAdminLogEventsFilter,
    ChannelLocation as RawChannelLocation, Chat as RawChat, ChatReactions as RawChatReactions,
    ForumTopic as RawForumTopic, GroupCallParticipant as RawGroupCallParticipant,
    InputGroupCall as RawInputGroupCall, InputStickerSet as RawInputStickerSet,
    Message as RawMessage, Peer as RawPeer, PeerColor as RawPeerColor, User as RawUser,
    WallPaper as RawWallPaper,
};

fn resolve_user(users: &[Box<RawUser>], user_id: i64) -> Option<User> {
    users
        .iter()
        .find(|user| matches!(&***user, RawUser::User { id, .. } if *id == user_id))
        .and_then(|user| User::from_raw((**user).clone()))
}

fn raw_chat_id(raw: &RawChat) -> i64 {
    match raw {
        RawChat::ChatEmpty { id }
        | RawChat::Chat { id, .. }
        | RawChat::ChatForbidden { id, .. }
        | RawChat::Channel { id, .. }
        | RawChat::ChannelForbidden { id, .. }
        | RawChat::CommunityForbidden { id, .. }
        | RawChat::Community { id, .. } => *id,
    }
}

fn resolve_chat(chats: &[Box<RawChat>], chat_id: i64) -> Option<Chat> {
    chats
        .iter()
        .find(|chat| raw_chat_id(chat) == chat_id)
        .and_then(|chat| Chat::from_raw_chat((**chat).clone()))
}

/// Kurigram resolves the actor through `Chat._parse_chat` over
/// users first, then chats.
fn resolve_member(users: &[Box<RawUser>], chats: &[Box<RawChat>], user_id: i64) -> Option<Chat> {
    users
        .iter()
        .find(|user| matches!(&***user, RawUser::User { id, .. } if *id == user_id))
        .and_then(|user| Chat::from_raw_user((**user).clone()))
        .or_else(|| resolve_chat(chats, user_id))
}

fn resolve_peer_chat(
    users: &[Box<RawUser>],
    chats: &[Box<RawChat>],
    peer: &RawPeer,
) -> Option<Chat> {
    // Match on the peer constructor, as Kurigram's `_parse_chat`
    // does: a bare numeric id can collide across user, basic-group
    // and channel namespaces, and resolving by number alone could
    // return the wrong peer.
    match peer {
        RawPeer::PeerUser { user_id } => users
            .iter()
            .find(|user| matches!(&***user, RawUser::User { id, .. } if id == user_id))
            .and_then(|user| Chat::from_raw_user((**user).clone())),
        RawPeer::PeerChat { chat_id } => chats
            .iter()
            .find(|chat| {
                matches!(
                    &***chat,
                    RawChat::Chat { id, .. } | RawChat::ChatForbidden { id, .. }
                        if id == chat_id
                )
            })
            .and_then(|chat| Chat::from_raw_chat((**chat).clone())),
        RawPeer::PeerChannel { channel_id } => chats
            .iter()
            .find(|chat| {
                matches!(
                    &***chat,
                    RawChat::Channel { id, .. } | RawChat::ChannelForbidden { id, .. }
                        if id == channel_id
                )
            })
            .and_then(|chat| Chat::from_raw_chat((**chat).clone())),
    }
}

fn parse_message(raw: &RawMessage, users: &[Box<RawUser>], chats: &[Box<RawChat>]) -> Message {
    let (chat, from_user, sender_chat) = match raw {
        RawMessage::Message {
            peer_id, from_id, ..
        }
        | RawMessage::MessageService {
            peer_id, from_id, ..
        } => {
            let chat = resolve_peer_chat(users, chats, peer_id);
            let (from_user, sender_chat) = match from_id.as_deref() {
                Some(RawPeer::PeerUser { user_id }) => (resolve_user(users, *user_id), None),
                Some(peer) => (None, resolve_peer_chat(users, chats, peer)),
                None => (None, None),
            };
            (chat, from_user, sender_chat)
        }
        RawMessage::MessageEmpty { peer_id, .. } => (
            peer_id
                .as_deref()
                .and_then(|peer| resolve_peer_chat(users, chats, peer)),
            None,
            None,
        ),
    };
    Message::from_raw(raw.clone(), chat, from_user, sender_chat)
}

fn sticker_set_id(raw: &RawInputStickerSet) -> Option<i64> {
    match raw {
        RawInputStickerSet::InputStickerSetID { id, .. } => Some(*id),
        _ => None,
    }
}

fn group_call_id(raw: &RawInputGroupCall) -> Option<i64> {
    match raw {
        RawInputGroupCall::InputGroupCall { id, .. } => Some(*id),
        _ => None,
    }
}

fn peer_color(raw: &RawPeerColor) -> (Option<i32>, Option<String>) {
    match raw {
        RawPeerColor::PeerColor {
            color,
            background_emoji_id,
        } => (
            *color,
            background_emoji_id
                .filter(|id| *id != 0)
                .map(|id| id.to_string()),
        ),
        RawPeerColor::PeerColorCollectible {
            background_emoji_id,
            ..
        } => (
            None,
            (*background_emoji_id != 0).then(|| background_emoji_id.to_string()),
        ),
        RawPeerColor::InputPeerColorCollectible { .. } => (None, None),
    }
}

fn profile_peer_color(raw: &RawPeerColor) -> (Option<i32>, Option<String>) {
    // Kurigram reads the same `color`/`background_emoji_id` fields
    // for the profile variant; a collectible colour names neither.
    peer_color(raw)
}

fn parse_location(raw: &RawChannelLocation) -> Option<Location> {
    match raw {
        RawChannelLocation::ChannelLocationEmpty => None,
        RawChannelLocation::ChannelLocation { geo_point, address } => {
            let mut location = Location::from_geo(geo_point)?;
            location.address = Some(address.clone());
            Some(location)
        }
    }
}

fn topic_fields(raw: &RawForumTopic) -> (i32, Option<String>, Option<bool>, Option<bool>) {
    match raw {
        RawForumTopic::ForumTopicDeleted { id } => (*id, None, None, None),
        RawForumTopic::ForumTopic {
            id,
            title,
            closed,
            hidden,
            ..
        } => (*id, Some(title.clone()), Some(*closed), Some(*hidden)),
    }
}

fn participant_peer(raw: &RawGroupCallParticipant) -> &RawPeer {
    let RawGroupCallParticipant::GroupCallParticipant { peer, .. } = raw;
    peer
}

/// Kurigram's `ChatEventActionMessageEdited`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionMessageEdited {
    pub old_message: Message,
    pub new_message: Message,
}

/// Kurigram's `ChatEventActionMessageDeleted`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionMessageDeleted {
    pub message: Message,
    pub can_report_anti_spam_false_positive: bool,
}

/// Kurigram's `ChatEventActionMessagePinned`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionMessagePinned {
    pub message: Message,
}

/// Kurigram's `ChatEventActionMessageUnpinned`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionMessageUnpinned {
    pub message: Message,
}

/// Kurigram's `ChatEventActionPollStopped`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionPollStopped {
    pub message: Message,
}

/// Kurigram's `ChatEventActionMemberJoined`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionMemberJoined;

/// Kurigram's `ChatEventActionMemberJoinedByInviteLink`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionMemberJoinedByInviteLink {
    pub invite_link: Option<ChatInviteLink>,
    pub via_chat_folder_invite_link: bool,
}

/// Kurigram's `ChatEventActionMemberJoinedByRequest`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionMemberJoinedByRequest {
    pub approver_user: Option<User>,
    pub approver_user_id: i64,
    pub invite_link: Option<ChatInviteLink>,
}

/// Kurigram's `ChatEventActionMemberInvited`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionMemberInvited {
    pub member: ChatMember,
}

/// Kurigram's `ChatEventActionMemberLeft`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionMemberLeft;

/// Kurigram's `ChatEventActionMemberPromoted`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionMemberPromoted {
    pub old_member: ChatMember,
    pub new_member: ChatMember,
}

/// Kurigram's `ChatEventActionMemberRestricted`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionMemberRestricted {
    pub old_member: ChatMember,
    pub new_member: ChatMember,
}

/// Kurigram's `ChatEventActionMemberTagChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionMemberTagChanged {
    pub user: Option<User>,
    pub user_id: i64,
    pub old_tag: String,
    pub new_tag: String,
}

/// Kurigram's `ChatEventActionMemberSubscriptionExtended`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionMemberSubscriptionExtended {
    pub old_member: ChatMember,
    pub new_member: ChatMember,
}

/// Kurigram's `ChatEventActionAvailableReactionsChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionAvailableReactionsChanged {
    pub old_available_reactions: Box<RawChatReactions>,
    pub new_available_reactions: Box<RawChatReactions>,
}

/// Kurigram's `ChatEventActionBackgroundChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionBackgroundChanged {
    pub old_background: Option<Box<RawWallPaper>>,
    pub new_background: Option<Box<RawWallPaper>>,
}

/// Kurigram's `ChatEventActionDescriptionChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionDescriptionChanged {
    pub old_description: String,
    pub new_description: String,
}

/// Kurigram's `ChatEventActionEmojiStatusChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionEmojiStatusChanged {
    pub old_emoji_status: Option<EmojiStatus>,
    pub new_emoji_status: Option<EmojiStatus>,
}

/// Kurigram's `ChatEventActionLinkedChatChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionLinkedChatChanged {
    pub old_linked_chat: Option<Chat>,
    pub old_linked_chat_id: Option<i64>,
    pub new_linked_chat: Option<Chat>,
    pub new_linked_chat_id: Option<i64>,
}

/// Kurigram's `ChatEventActionLocationChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionLocationChanged {
    pub old_location: Option<Location>,
    pub new_location: Option<Location>,
}

/// Kurigram's `ChatEventActionMessageAutoDeleteTimeChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionMessageAutoDeleteTimeChanged {
    pub old_message_auto_delete_time: i32,
    pub new_message_auto_delete_time: i32,
}

/// Kurigram's `ChatEventActionPermissionsChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionPermissionsChanged {
    pub old_permissions: ChatPermissions,
    pub new_permissions: ChatPermissions,
}

/// Kurigram's `ChatEventActionPhotoChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionPhotoChanged {
    pub old_photo: Option<Photo>,
    pub new_photo: Option<Photo>,
}

/// Kurigram's `ChatEventActionSlowModeDelayChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionSlowModeDelayChanged {
    pub old_slow_mode_delay: i32,
    pub new_slow_mode_delay: i32,
}

/// Kurigram's `ChatEventActionStickerSetChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionStickerSetChanged {
    pub old_sticker_set_id: Option<i64>,
    pub new_sticker_set_id: Option<i64>,
}

/// Kurigram's `ChatEventActionCustomEmojiStickerSetChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionCustomEmojiStickerSetChanged {
    pub old_sticker_set_id: Option<i64>,
    pub new_sticker_set_id: Option<i64>,
}

/// Kurigram's `ChatEventActionTitleChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionTitleChanged {
    pub old_title: String,
    pub new_title: String,
}

/// Kurigram's `ChatEventActionUsernameChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionUsernameChanged {
    pub old_username: String,
    pub new_username: String,
}

/// Kurigram's `ChatEventActionActiveUsernamesChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionActiveUsernamesChanged {
    pub old_usernames: Vec<String>,
    pub new_usernames: Vec<String>,
}

/// Kurigram's `ChatEventActionAccentColorChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionAccentColorChanged {
    pub old_accent_color_id: Option<i32>,
    pub old_background_custom_emoji_id: Option<String>,
    pub new_accent_color_id: Option<i32>,
    pub new_background_custom_emoji_id: Option<String>,
}

/// Kurigram's `ChatEventActionProfileAccentColorChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionProfileAccentColorChanged {
    pub old_profile_accent_color_id: Option<i32>,
    pub old_profile_background_custom_emoji_id: Option<String>,
    pub new_profile_accent_color_id: Option<i32>,
    pub new_profile_background_custom_emoji_id: Option<String>,
}

/// Kurigram's `ChatEventActionHasProtectedContentToggled`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionHasProtectedContentToggled {
    pub has_protected_content: bool,
}

/// Kurigram's `ChatEventActionInvitesToggled`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionInvitesToggled {
    pub can_invite_users: bool,
}

/// Kurigram's `ChatEventActionIsAllHistoryAvailableToggled`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionIsAllHistoryAvailableToggled {
    pub is_all_history_available: bool,
}

/// Kurigram's `ChatEventActionHasAggressiveAntiSpamEnabledToggled`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionHasAggressiveAntiSpamEnabledToggled {
    pub has_aggressive_anti_spam_enabled: bool,
}

/// Kurigram's `ChatEventActionSignMessagesToggled`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionSignMessagesToggled {
    pub sign_messages: bool,
}

/// Kurigram's `ChatEventActionShowMessageSenderToggled`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionShowMessageSenderToggled {
    pub show_message_sender: bool,
}

/// Kurigram's `ChatEventActionAutomaticTranslationToggled`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionAutomaticTranslationToggled {
    pub has_automatic_translation: bool,
}

/// Kurigram's `ChatEventActionInviteLinkEdited`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionInviteLinkEdited {
    pub old_invite_link: Option<ChatInviteLink>,
    pub new_invite_link: Option<ChatInviteLink>,
}

/// Kurigram's `ChatEventActionInviteLinkRevoked`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionInviteLinkRevoked {
    pub invite_link: Option<ChatInviteLink>,
}

/// Kurigram's `ChatEventActionInviteLinkDeleted`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionInviteLinkDeleted {
    pub invite_link: Option<ChatInviteLink>,
}

/// Kurigram's `ChatEventActionVideoChatCreated`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionVideoChatCreated {
    pub group_call_id: Option<i64>,
}

/// Kurigram's `ChatEventActionVideoChatEnded`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionVideoChatEnded {
    pub group_call_id: Option<i64>,
}

/// Kurigram's `ChatEventActionVideoChatMuteNewParticipantsToggled`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionVideoChatMuteNewParticipantsToggled {
    pub mute_new_participants: bool,
}

/// Kurigram's `ChatEventActionVideoChatParticipantIsMutedToggled`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionVideoChatParticipantIsMutedToggled {
    pub participant: Option<Chat>,
    pub participant_id: i64,
    pub is_muted: bool,
}

/// Kurigram's `ChatEventActionVideoChatParticipantVolumeLevelChanged`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionVideoChatParticipantVolumeLevelChanged {
    pub participant: Option<Chat>,
    pub participant_id: i64,
    pub volume_level: Option<i32>,
}

/// Kurigram's `ChatEventActionIsForumToggled`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionIsForumToggled {
    pub is_forum: bool,
}

/// Kurigram's `ChatEventActionForumTopicCreated`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionForumTopicCreated {
    pub topic_info: Box<RawForumTopic>,
    pub topic_id: i32,
    pub title: Option<String>,
    pub is_closed: Option<bool>,
    pub is_hidden: Option<bool>,
}

/// Kurigram's `ChatEventActionForumTopicEdited`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionForumTopicEdited {
    pub old_topic_info: Box<RawForumTopic>,
    pub new_topic_info: Box<RawForumTopic>,
}

/// Kurigram's `ChatEventActionForumTopicToggleIsClosed`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionForumTopicToggleIsClosed {
    pub topic_info: Box<RawForumTopic>,
    pub topic_id: i32,
    pub title: Option<String>,
    pub is_closed: Option<bool>,
    pub is_hidden: Option<bool>,
}

/// Kurigram's `ChatEventActionForumTopicToggleIsHidden`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionForumTopicToggleIsHidden {
    pub topic_info: Box<RawForumTopic>,
    pub topic_id: i32,
    pub title: Option<String>,
    pub is_closed: Option<bool>,
    pub is_hidden: Option<bool>,
}

/// Kurigram's `ChatEventActionForumTopicDeleted`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionForumTopicDeleted {
    pub topic_info: Box<RawForumTopic>,
    pub topic_id: i32,
    pub title: Option<String>,
    pub is_closed: Option<bool>,
    pub is_hidden: Option<bool>,
}

/// Kurigram's `ChatEventActionForumTopicPinned`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEventActionForumTopicPinned {
    pub old_topic_info: Option<Box<RawForumTopic>>,
    pub new_topic_info: Option<Box<RawForumTopic>>,
}

/// Kurigram's `ChatEventAction` family. `Unsupported` carries a raw
/// action Kurigram has no class for (for example send-message),
/// preserved whole instead of dropped.
#[derive(Debug, Clone, PartialEq)]
pub enum ChatEventAction {
    MessageEdited(Box<ChatEventActionMessageEdited>),
    MessageDeleted(Box<ChatEventActionMessageDeleted>),
    MessagePinned(Box<ChatEventActionMessagePinned>),
    MessageUnpinned(Box<ChatEventActionMessageUnpinned>),
    PollStopped(Box<ChatEventActionPollStopped>),
    MemberJoined(Box<ChatEventActionMemberJoined>),
    MemberJoinedByInviteLink(Box<ChatEventActionMemberJoinedByInviteLink>),
    MemberJoinedByRequest(Box<ChatEventActionMemberJoinedByRequest>),
    MemberInvited(Box<ChatEventActionMemberInvited>),
    MemberLeft(Box<ChatEventActionMemberLeft>),
    MemberPromoted(Box<ChatEventActionMemberPromoted>),
    MemberRestricted(Box<ChatEventActionMemberRestricted>),
    MemberTagChanged(Box<ChatEventActionMemberTagChanged>),
    MemberSubscriptionExtended(Box<ChatEventActionMemberSubscriptionExtended>),
    AvailableReactionsChanged(Box<ChatEventActionAvailableReactionsChanged>),
    BackgroundChanged(Box<ChatEventActionBackgroundChanged>),
    DescriptionChanged(Box<ChatEventActionDescriptionChanged>),
    EmojiStatusChanged(Box<ChatEventActionEmojiStatusChanged>),
    LinkedChatChanged(Box<ChatEventActionLinkedChatChanged>),
    LocationChanged(Box<ChatEventActionLocationChanged>),
    MessageAutoDeleteTimeChanged(Box<ChatEventActionMessageAutoDeleteTimeChanged>),
    PermissionsChanged(Box<ChatEventActionPermissionsChanged>),
    PhotoChanged(Box<ChatEventActionPhotoChanged>),
    SlowModeDelayChanged(Box<ChatEventActionSlowModeDelayChanged>),
    StickerSetChanged(Box<ChatEventActionStickerSetChanged>),
    CustomEmojiStickerSetChanged(Box<ChatEventActionCustomEmojiStickerSetChanged>),
    TitleChanged(Box<ChatEventActionTitleChanged>),
    UsernameChanged(Box<ChatEventActionUsernameChanged>),
    ActiveUsernamesChanged(Box<ChatEventActionActiveUsernamesChanged>),
    AccentColorChanged(Box<ChatEventActionAccentColorChanged>),
    ProfileAccentColorChanged(Box<ChatEventActionProfileAccentColorChanged>),
    HasProtectedContentToggled(Box<ChatEventActionHasProtectedContentToggled>),
    InvitesToggled(Box<ChatEventActionInvitesToggled>),
    IsAllHistoryAvailableToggled(Box<ChatEventActionIsAllHistoryAvailableToggled>),
    HasAggressiveAntiSpamEnabledToggled(Box<ChatEventActionHasAggressiveAntiSpamEnabledToggled>),
    SignMessagesToggled(Box<ChatEventActionSignMessagesToggled>),
    ShowMessageSenderToggled(Box<ChatEventActionShowMessageSenderToggled>),
    AutomaticTranslationToggled(Box<ChatEventActionAutomaticTranslationToggled>),
    InviteLinkEdited(Box<ChatEventActionInviteLinkEdited>),
    InviteLinkRevoked(Box<ChatEventActionInviteLinkRevoked>),
    InviteLinkDeleted(Box<ChatEventActionInviteLinkDeleted>),
    VideoChatCreated(Box<ChatEventActionVideoChatCreated>),
    VideoChatEnded(Box<ChatEventActionVideoChatEnded>),
    VideoChatMuteNewParticipantsToggled(Box<ChatEventActionVideoChatMuteNewParticipantsToggled>),
    VideoChatParticipantIsMutedToggled(Box<ChatEventActionVideoChatParticipantIsMutedToggled>),
    VideoChatParticipantVolumeLevelChanged(
        Box<ChatEventActionVideoChatParticipantVolumeLevelChanged>,
    ),
    IsForumToggled(Box<ChatEventActionIsForumToggled>),
    ForumTopicCreated(Box<ChatEventActionForumTopicCreated>),
    ForumTopicEdited(Box<ChatEventActionForumTopicEdited>),
    ForumTopicToggleIsClosed(Box<ChatEventActionForumTopicToggleIsClosed>),
    ForumTopicToggleIsHidden(Box<ChatEventActionForumTopicToggleIsHidden>),
    ForumTopicDeleted(Box<ChatEventActionForumTopicDeleted>),
    ForumTopicPinned(Box<ChatEventActionForumTopicPinned>),
    Unsupported(Box<RawChannelAdminLogEventAction>),
}

/// A chat event from the recent actions log, Kurigram's
/// `ChatEvent`. Exactly the field named by `action` is populated;
/// an action Kurigram has no class for leaves every field absent
/// with `action` unsupported and the raw event preserved.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatEvent {
    pub id: i64,
    pub date: Option<i32>,
    pub member: Option<Chat>,
    pub member_id: i64,
    pub action: ChatEventActionType,

    pub message_edited: Option<ChatEventActionMessageEdited>,
    pub message_deleted: Option<ChatEventActionMessageDeleted>,
    pub message_pinned: Option<ChatEventActionMessagePinned>,
    pub message_unpinned: Option<ChatEventActionMessageUnpinned>,
    pub poll_stopped: Option<ChatEventActionPollStopped>,
    pub member_joined: Option<ChatEventActionMemberJoined>,
    pub member_joined_by_invite_link: Option<ChatEventActionMemberJoinedByInviteLink>,
    pub member_joined_by_request: Option<ChatEventActionMemberJoinedByRequest>,
    pub member_invited: Option<ChatEventActionMemberInvited>,
    pub member_left: Option<ChatEventActionMemberLeft>,
    pub member_promoted: Option<ChatEventActionMemberPromoted>,
    pub member_restricted: Option<ChatEventActionMemberRestricted>,
    pub member_tag_changed: Option<ChatEventActionMemberTagChanged>,
    pub member_subscription_extended: Option<ChatEventActionMemberSubscriptionExtended>,
    pub available_reactions_changed: Option<ChatEventActionAvailableReactionsChanged>,
    pub background_changed: Option<ChatEventActionBackgroundChanged>,
    pub description_changed: Option<ChatEventActionDescriptionChanged>,
    pub emoji_status_changed: Option<ChatEventActionEmojiStatusChanged>,
    pub linked_chat_changed: Option<ChatEventActionLinkedChatChanged>,
    pub location_changed: Option<ChatEventActionLocationChanged>,
    pub message_auto_delete_time_changed: Option<ChatEventActionMessageAutoDeleteTimeChanged>,
    pub permissions_changed: Option<ChatEventActionPermissionsChanged>,
    pub photo_changed: Option<ChatEventActionPhotoChanged>,
    pub slow_mode_delay_changed: Option<ChatEventActionSlowModeDelayChanged>,
    pub sticker_set_changed: Option<ChatEventActionStickerSetChanged>,
    pub custom_emoji_sticker_set_changed: Option<ChatEventActionCustomEmojiStickerSetChanged>,
    pub title_changed: Option<ChatEventActionTitleChanged>,
    pub username_changed: Option<ChatEventActionUsernameChanged>,
    pub active_usernames_changed: Option<ChatEventActionActiveUsernamesChanged>,
    pub accent_color_changed: Option<ChatEventActionAccentColorChanged>,
    pub profile_accent_color_changed: Option<ChatEventActionProfileAccentColorChanged>,
    pub has_protected_content_toggled: Option<ChatEventActionHasProtectedContentToggled>,
    pub invites_toggled: Option<ChatEventActionInvitesToggled>,
    pub is_all_history_available_toggled: Option<ChatEventActionIsAllHistoryAvailableToggled>,
    pub has_aggressive_anti_spam_enabled_toggled:
        Option<ChatEventActionHasAggressiveAntiSpamEnabledToggled>,
    pub sign_messages_toggled: Option<ChatEventActionSignMessagesToggled>,
    pub show_message_sender_toggled: Option<ChatEventActionShowMessageSenderToggled>,
    pub automatic_translation_toggled: Option<ChatEventActionAutomaticTranslationToggled>,
    pub invite_link_edited: Option<ChatEventActionInviteLinkEdited>,
    pub invite_link_revoked: Option<ChatEventActionInviteLinkRevoked>,
    pub invite_link_deleted: Option<ChatEventActionInviteLinkDeleted>,
    pub video_chat_created: Option<ChatEventActionVideoChatCreated>,
    pub video_chat_ended: Option<ChatEventActionVideoChatEnded>,
    pub video_chat_mute_new_participants_toggled:
        Option<ChatEventActionVideoChatMuteNewParticipantsToggled>,
    pub video_chat_participant_is_muted_toggled:
        Option<ChatEventActionVideoChatParticipantIsMutedToggled>,
    pub video_chat_participant_volume_level_changed:
        Option<ChatEventActionVideoChatParticipantVolumeLevelChanged>,
    pub is_forum_toggled: Option<ChatEventActionIsForumToggled>,
    pub forum_topic_created: Option<ChatEventActionForumTopicCreated>,
    pub forum_topic_edited: Option<ChatEventActionForumTopicEdited>,
    pub forum_topic_toggle_is_closed: Option<ChatEventActionForumTopicToggleIsClosed>,
    pub forum_topic_toggle_is_hidden: Option<ChatEventActionForumTopicToggleIsHidden>,
    pub forum_topic_deleted: Option<ChatEventActionForumTopicDeleted>,
    pub forum_topic_pinned: Option<ChatEventActionForumTopicPinned>,
    /// Whole raw event as received.
    pub raw: Option<Box<RawChannelAdminLogEvent>>,
}

impl ChatEvent {
    /// Parse a raw admin-log event. `antispam_user_id` is the
    /// `telegram_antispam_user_id` app-config value Kurigram
    /// fetches through the client; pass `None` when unknown and
    /// `can_report_anti_spam_false_positive` stays false, exactly
    /// Kurigram's missing-config branch.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One arm per raw constructor, kept exhaustive.
    pub fn from_raw(
        raw: RawChannelAdminLogEvent,
        users: &[Box<RawUser>],
        chats: &[Box<RawChat>],
        antispam_user_id: Option<i64>,
    ) -> Self {
        use RawChannelAdminLogEventAction as RawAction;

        let RawChannelAdminLogEvent::ChannelAdminLogEvent {
            id,
            date,
            user_id,
            action,
        } = &raw;
        let mut event = Self {
            id: *id,
            date: (*date != 0).then_some(*date),
            member: resolve_member(users, chats, *user_id),
            member_id: *user_id,
            action: ChatEventActionType::Unsupported,
            message_edited: None,
            message_deleted: None,
            message_pinned: None,
            message_unpinned: None,
            poll_stopped: None,
            member_joined: None,
            member_joined_by_invite_link: None,
            member_joined_by_request: None,
            member_invited: None,
            member_left: None,
            member_promoted: None,
            member_restricted: None,
            member_tag_changed: None,
            member_subscription_extended: None,
            available_reactions_changed: None,
            background_changed: None,
            description_changed: None,
            emoji_status_changed: None,
            linked_chat_changed: None,
            location_changed: None,
            message_auto_delete_time_changed: None,
            permissions_changed: None,
            photo_changed: None,
            slow_mode_delay_changed: None,
            sticker_set_changed: None,
            custom_emoji_sticker_set_changed: None,
            title_changed: None,
            username_changed: None,
            active_usernames_changed: None,
            accent_color_changed: None,
            profile_accent_color_changed: None,
            has_protected_content_toggled: None,
            invites_toggled: None,
            is_all_history_available_toggled: None,
            has_aggressive_anti_spam_enabled_toggled: None,
            sign_messages_toggled: None,
            show_message_sender_toggled: None,
            automatic_translation_toggled: None,
            invite_link_edited: None,
            invite_link_revoked: None,
            invite_link_deleted: None,
            video_chat_created: None,
            video_chat_ended: None,
            video_chat_mute_new_participants_toggled: None,
            video_chat_participant_is_muted_toggled: None,
            video_chat_participant_volume_level_changed: None,
            is_forum_toggled: None,
            forum_topic_created: None,
            forum_topic_edited: None,
            forum_topic_toggle_is_closed: None,
            forum_topic_toggle_is_hidden: None,
            forum_topic_deleted: None,
            forum_topic_pinned: None,
            raw: None,
        };
        match &**action {
            RawAction::ChannelAdminLogEventActionEditMessage {
                prev_message,
                new_message,
            } => {
                event.action = ChatEventActionType::MessageEdited;
                event.message_edited = Some(ChatEventActionMessageEdited {
                    old_message: parse_message(prev_message, users, chats),
                    new_message: parse_message(new_message, users, chats),
                });
            }
            RawAction::ChannelAdminLogEventActionDeleteMessage { message } => {
                event.action = ChatEventActionType::MessageDeleted;
                event.message_deleted = Some(ChatEventActionMessageDeleted {
                    message: parse_message(message, users, chats),
                    can_report_anti_spam_false_positive: antispam_user_id
                        .is_some_and(|antispam| antispam == *user_id),
                });
            }
            RawAction::ChannelAdminLogEventActionUpdatePinned { message } => {
                let pinned = matches!(&**message, RawMessage::Message { pinned: true, .. });
                if pinned {
                    event.action = ChatEventActionType::MessagePinned;
                    event.message_pinned = Some(ChatEventActionMessagePinned {
                        message: parse_message(message, users, chats),
                    });
                } else {
                    event.action = ChatEventActionType::MessageUnpinned;
                    event.message_unpinned = Some(ChatEventActionMessageUnpinned {
                        message: parse_message(message, users, chats),
                    });
                }
            }
            RawAction::ChannelAdminLogEventActionStopPoll { message } => {
                event.action = ChatEventActionType::PollStopped;
                event.poll_stopped = Some(ChatEventActionPollStopped {
                    message: parse_message(message, users, chats),
                });
            }
            RawAction::ChannelAdminLogEventActionParticipantJoin => {
                event.action = ChatEventActionType::MemberJoined;
                event.member_joined = Some(ChatEventActionMemberJoined);
            }
            RawAction::ChannelAdminLogEventActionParticipantJoinByInvite {
                via_chatlist,
                invite,
            } => {
                event.action = ChatEventActionType::MemberJoinedByInviteLink;
                event.member_joined_by_invite_link =
                    Some(ChatEventActionMemberJoinedByInviteLink {
                        invite_link: ChatInviteLink::from_raw((**invite).clone(), users),
                        via_chat_folder_invite_link: *via_chatlist,
                    });
            }
            RawAction::ChannelAdminLogEventActionParticipantJoinByRequest {
                invite,
                approved_by,
            } => {
                event.action = ChatEventActionType::MemberJoinedByRequest;
                event.member_joined_by_request = Some(ChatEventActionMemberJoinedByRequest {
                    approver_user: resolve_user(users, *approved_by),
                    approver_user_id: *approved_by,
                    invite_link: ChatInviteLink::from_raw((**invite).clone(), users),
                });
            }
            RawAction::ChannelAdminLogEventActionParticipantInvite { participant } => {
                event.action = ChatEventActionType::MemberInvited;
                event.member_invited = Some(ChatEventActionMemberInvited {
                    member: ChatMember::from_channel_participant(
                        (**participant).clone(),
                        users,
                        chats,
                    ),
                });
            }
            RawAction::ChannelAdminLogEventActionParticipantLeave => {
                event.action = ChatEventActionType::MemberLeft;
                event.member_left = Some(ChatEventActionMemberLeft);
            }
            RawAction::ChannelAdminLogEventActionParticipantToggleAdmin {
                prev_participant,
                new_participant,
            } => {
                event.action = ChatEventActionType::MemberPromoted;
                event.member_promoted = Some(ChatEventActionMemberPromoted {
                    old_member: ChatMember::from_channel_participant(
                        (**prev_participant).clone(),
                        users,
                        chats,
                    ),
                    new_member: ChatMember::from_channel_participant(
                        (**new_participant).clone(),
                        users,
                        chats,
                    ),
                });
            }
            RawAction::ChannelAdminLogEventActionParticipantToggleBan {
                prev_participant,
                new_participant,
            } => {
                event.action = ChatEventActionType::MemberRestricted;
                event.member_restricted = Some(ChatEventActionMemberRestricted {
                    old_member: ChatMember::from_channel_participant(
                        (**prev_participant).clone(),
                        users,
                        chats,
                    ),
                    new_member: ChatMember::from_channel_participant(
                        (**new_participant).clone(),
                        users,
                        chats,
                    ),
                });
            }
            RawAction::ChannelAdminLogEventActionParticipantEditRank {
                user_id: target_id,
                prev_rank,
                new_rank,
            } => {
                event.action = ChatEventActionType::MemberTagChanged;
                event.member_tag_changed = Some(ChatEventActionMemberTagChanged {
                    user: resolve_user(users, *target_id),
                    user_id: *target_id,
                    old_tag: prev_rank.clone(),
                    new_tag: new_rank.clone(),
                });
            }
            RawAction::ChannelAdminLogEventActionParticipantSubExtend {
                prev_participant,
                new_participant,
            } => {
                event.action = ChatEventActionType::MemberSubscriptionExtended;
                event.member_subscription_extended =
                    Some(ChatEventActionMemberSubscriptionExtended {
                        old_member: ChatMember::from_channel_participant(
                            (**prev_participant).clone(),
                            users,
                            chats,
                        ),
                        new_member: ChatMember::from_channel_participant(
                            (**new_participant).clone(),
                            users,
                            chats,
                        ),
                    });
            }
            RawAction::ChannelAdminLogEventActionChangeAvailableReactions {
                prev_value,
                new_value,
            } => {
                event.action = ChatEventActionType::AvailableReactionsChanged;
                event.available_reactions_changed =
                    Some(ChatEventActionAvailableReactionsChanged {
                        old_available_reactions: prev_value.clone(),
                        new_available_reactions: new_value.clone(),
                    });
            }
            RawAction::ChannelAdminLogEventActionChangeWallpaper {
                prev_value,
                new_value,
            } => {
                event.action = ChatEventActionType::BackgroundChanged;
                event.background_changed = Some(ChatEventActionBackgroundChanged {
                    old_background: Some(prev_value.clone()),
                    new_background: Some(new_value.clone()),
                });
            }
            RawAction::ChannelAdminLogEventActionChangeAbout {
                prev_value,
                new_value,
            } => {
                event.action = ChatEventActionType::DescriptionChanged;
                event.description_changed = Some(ChatEventActionDescriptionChanged {
                    old_description: prev_value.clone(),
                    new_description: new_value.clone(),
                });
            }
            RawAction::ChannelAdminLogEventActionChangeEmojiStatus {
                prev_value,
                new_value,
            } => {
                event.action = ChatEventActionType::EmojiStatusChanged;
                event.emoji_status_changed = Some(ChatEventActionEmojiStatusChanged {
                    old_emoji_status: EmojiStatus::from_raw((**prev_value).clone()),
                    new_emoji_status: EmojiStatus::from_raw((**new_value).clone()),
                });
            }
            RawAction::ChannelAdminLogEventActionChangeLinkedChat {
                prev_value,
                new_value,
            } => {
                event.action = ChatEventActionType::LinkedChatChanged;
                event.linked_chat_changed = Some(ChatEventActionLinkedChatChanged {
                    old_linked_chat: resolve_chat(chats, *prev_value),
                    old_linked_chat_id: (*prev_value != 0).then_some(*prev_value),
                    new_linked_chat: resolve_chat(chats, *new_value),
                    new_linked_chat_id: (*new_value != 0).then_some(*new_value),
                });
            }
            RawAction::ChannelAdminLogEventActionChangeLocation {
                prev_value,
                new_value,
            } => {
                event.action = ChatEventActionType::LocationChanged;
                event.location_changed = Some(ChatEventActionLocationChanged {
                    old_location: parse_location(prev_value),
                    new_location: parse_location(new_value),
                });
            }
            RawAction::ChannelAdminLogEventActionChangeHistoryTTL {
                prev_value,
                new_value,
            } => {
                event.action = ChatEventActionType::MessageAutoDeleteTimeChanged;
                event.message_auto_delete_time_changed =
                    Some(ChatEventActionMessageAutoDeleteTimeChanged {
                        old_message_auto_delete_time: *prev_value,
                        new_message_auto_delete_time: *new_value,
                    });
            }
            RawAction::ChannelAdminLogEventActionDefaultBannedRights {
                prev_banned_rights,
                new_banned_rights,
            } => {
                event.action = ChatEventActionType::PermissionsChanged;
                event.permissions_changed = Some(ChatEventActionPermissionsChanged {
                    old_permissions: ChatPermissions::from_raw(prev_banned_rights),
                    new_permissions: ChatPermissions::from_raw(new_banned_rights),
                });
            }
            RawAction::ChannelAdminLogEventActionChangePhoto {
                prev_photo,
                new_photo,
            } => {
                event.action = ChatEventActionType::PhotoChanged;
                event.photo_changed = Some(ChatEventActionPhotoChanged {
                    old_photo: Photo::from_raw((**prev_photo).clone(), None),
                    new_photo: Photo::from_raw((**new_photo).clone(), None),
                });
            }
            RawAction::ChannelAdminLogEventActionToggleSlowMode {
                prev_value,
                new_value,
            } => {
                event.action = ChatEventActionType::SlowModeDelayChanged;
                event.slow_mode_delay_changed = Some(ChatEventActionSlowModeDelayChanged {
                    old_slow_mode_delay: *prev_value,
                    new_slow_mode_delay: *new_value,
                });
            }
            RawAction::ChannelAdminLogEventActionChangeStickerSet {
                prev_stickerset,
                new_stickerset,
            } => {
                event.action = ChatEventActionType::StickerSetChanged;
                event.sticker_set_changed = Some(ChatEventActionStickerSetChanged {
                    old_sticker_set_id: sticker_set_id(prev_stickerset),
                    new_sticker_set_id: sticker_set_id(new_stickerset),
                });
            }
            RawAction::ChannelAdminLogEventActionChangeEmojiStickerSet {
                prev_stickerset,
                new_stickerset,
            } => {
                event.action = ChatEventActionType::EmojiStickerSetChanged;
                event.custom_emoji_sticker_set_changed =
                    Some(ChatEventActionCustomEmojiStickerSetChanged {
                        old_sticker_set_id: sticker_set_id(prev_stickerset),
                        new_sticker_set_id: sticker_set_id(new_stickerset),
                    });
            }
            RawAction::ChannelAdminLogEventActionChangeTitle {
                prev_value,
                new_value,
            } => {
                event.action = ChatEventActionType::TitleChanged;
                event.title_changed = Some(ChatEventActionTitleChanged {
                    old_title: prev_value.clone(),
                    new_title: new_value.clone(),
                });
            }
            RawAction::ChannelAdminLogEventActionChangeUsername {
                prev_value,
                new_value,
            } => {
                event.action = ChatEventActionType::UsernameChanged;
                event.username_changed = Some(ChatEventActionUsernameChanged {
                    old_username: prev_value.clone(),
                    new_username: new_value.clone(),
                });
            }
            RawAction::ChannelAdminLogEventActionChangeUsernames {
                prev_value,
                new_value,
            } => {
                event.action = ChatEventActionType::ActiveUsernamesChanged;
                event.active_usernames_changed = Some(ChatEventActionActiveUsernamesChanged {
                    old_usernames: prev_value.clone(),
                    new_usernames: new_value.clone(),
                });
            }
            RawAction::ChannelAdminLogEventActionChangePeerColor {
                prev_value,
                new_value,
            } => {
                event.action = ChatEventActionType::AccentColorChanged;
                let (old_accent_color_id, old_background_custom_emoji_id) = peer_color(prev_value);
                let (new_accent_color_id, new_background_custom_emoji_id) = peer_color(new_value);
                event.accent_color_changed = Some(ChatEventActionAccentColorChanged {
                    old_accent_color_id,
                    old_background_custom_emoji_id,
                    new_accent_color_id,
                    new_background_custom_emoji_id,
                });
            }
            RawAction::ChannelAdminLogEventActionChangeProfilePeerColor {
                prev_value,
                new_value,
            } => {
                event.action = ChatEventActionType::ProfileAccentColorChanged;
                let (old_profile_accent_color_id, old_profile_background_custom_emoji_id) =
                    profile_peer_color(prev_value);
                let (new_profile_accent_color_id, new_profile_background_custom_emoji_id) =
                    profile_peer_color(new_value);
                event.profile_accent_color_changed =
                    Some(ChatEventActionProfileAccentColorChanged {
                        old_profile_accent_color_id,
                        old_profile_background_custom_emoji_id,
                        new_profile_accent_color_id,
                        new_profile_background_custom_emoji_id,
                    });
            }
            RawAction::ChannelAdminLogEventActionToggleNoForwards { new_value } => {
                event.action = ChatEventActionType::HasProtectedContentToggled;
                event.has_protected_content_toggled =
                    Some(ChatEventActionHasProtectedContentToggled {
                        has_protected_content: *new_value,
                    });
            }
            RawAction::ChannelAdminLogEventActionToggleInvites { new_value } => {
                event.action = ChatEventActionType::InvitesToggled;
                event.invites_toggled = Some(ChatEventActionInvitesToggled {
                    can_invite_users: *new_value,
                });
            }
            RawAction::ChannelAdminLogEventActionTogglePreHistoryHidden { new_value } => {
                event.action = ChatEventActionType::IsAllHistoryAvailableToggled;
                event.is_all_history_available_toggled =
                    Some(ChatEventActionIsAllHistoryAvailableToggled {
                        // Kurigram names the raw pre-history-hidden flag
                        // directly as is_all_history_available.
                        is_all_history_available: *new_value,
                    });
            }
            RawAction::ChannelAdminLogEventActionToggleAntiSpam { new_value } => {
                event.action = ChatEventActionType::HasAggressiveAntiSpamEnabledToggled;
                event.has_aggressive_anti_spam_enabled_toggled =
                    Some(ChatEventActionHasAggressiveAntiSpamEnabledToggled {
                        has_aggressive_anti_spam_enabled: *new_value,
                    });
            }
            RawAction::ChannelAdminLogEventActionToggleSignatures { new_value } => {
                event.action = ChatEventActionType::SignMessagesToggled;
                event.sign_messages_toggled = Some(ChatEventActionSignMessagesToggled {
                    sign_messages: *new_value,
                });
            }
            RawAction::ChannelAdminLogEventActionToggleSignatureProfiles { new_value } => {
                event.action = ChatEventActionType::ShowMessageSenderToggled;
                event.show_message_sender_toggled = Some(ChatEventActionShowMessageSenderToggled {
                    show_message_sender: *new_value,
                });
            }
            RawAction::ChannelAdminLogEventActionToggleAutotranslation { new_value } => {
                event.action = ChatEventActionType::AutomaticTranslationToggled;
                event.automatic_translation_toggled =
                    Some(ChatEventActionAutomaticTranslationToggled {
                        has_automatic_translation: *new_value,
                    });
            }
            RawAction::ChannelAdminLogEventActionExportedInviteEdit {
                prev_invite,
                new_invite,
            } => {
                event.action = ChatEventActionType::InviteLinkEdited;
                event.invite_link_edited = Some(ChatEventActionInviteLinkEdited {
                    old_invite_link: ChatInviteLink::from_raw((**prev_invite).clone(), users),
                    new_invite_link: ChatInviteLink::from_raw((**new_invite).clone(), users),
                });
            }
            RawAction::ChannelAdminLogEventActionExportedInviteRevoke { invite } => {
                event.action = ChatEventActionType::InviteLinkRevoked;
                event.invite_link_revoked = Some(ChatEventActionInviteLinkRevoked {
                    invite_link: ChatInviteLink::from_raw((**invite).clone(), users),
                });
            }
            RawAction::ChannelAdminLogEventActionExportedInviteDelete { invite } => {
                event.action = ChatEventActionType::InviteLinkDeleted;
                event.invite_link_deleted = Some(ChatEventActionInviteLinkDeleted {
                    invite_link: ChatInviteLink::from_raw((**invite).clone(), users),
                });
            }
            RawAction::ChannelAdminLogEventActionStartGroupCall { call } => {
                event.action = ChatEventActionType::VideoChatCreated;
                event.video_chat_created = Some(ChatEventActionVideoChatCreated {
                    group_call_id: group_call_id(call),
                });
            }
            RawAction::ChannelAdminLogEventActionDiscardGroupCall { call } => {
                event.action = ChatEventActionType::VideoChatEnded;
                event.video_chat_ended = Some(ChatEventActionVideoChatEnded {
                    group_call_id: group_call_id(call),
                });
            }
            RawAction::ChannelAdminLogEventActionToggleGroupCallSetting { join_muted } => {
                event.action = ChatEventActionType::VideoChatMuteNewParticipantsToggled;
                event.video_chat_mute_new_participants_toggled =
                    Some(ChatEventActionVideoChatMuteNewParticipantsToggled {
                        mute_new_participants: *join_muted,
                    });
            }
            RawAction::ChannelAdminLogEventActionParticipantMute { participant } => {
                event.action = ChatEventActionType::VideoChatParticipantIsMutedToggled;
                let peer = participant_peer(participant);
                event.video_chat_participant_is_muted_toggled =
                    Some(ChatEventActionVideoChatParticipantIsMutedToggled {
                        participant: resolve_peer_chat(users, chats, peer),
                        participant_id: get_peer_id(peer),
                        is_muted: true,
                    });
            }
            RawAction::ChannelAdminLogEventActionParticipantUnmute { participant } => {
                event.action = ChatEventActionType::VideoChatParticipantIsMutedToggled;
                let peer = participant_peer(participant);
                event.video_chat_participant_is_muted_toggled =
                    Some(ChatEventActionVideoChatParticipantIsMutedToggled {
                        participant: resolve_peer_chat(users, chats, peer),
                        participant_id: get_peer_id(peer),
                        is_muted: false,
                    });
            }
            RawAction::ChannelAdminLogEventActionParticipantVolume { participant } => {
                event.action = ChatEventActionType::VideoChatParticipantVolumeLevelChanged;
                let peer = participant_peer(participant);
                let RawGroupCallParticipant::GroupCallParticipant { volume, .. } = &**participant;
                event.video_chat_participant_volume_level_changed =
                    Some(ChatEventActionVideoChatParticipantVolumeLevelChanged {
                        participant: resolve_peer_chat(users, chats, peer),
                        participant_id: get_peer_id(peer),
                        volume_level: *volume,
                    });
            }
            RawAction::ChannelAdminLogEventActionToggleForum { new_value } => {
                event.action = ChatEventActionType::IsForumToggled;
                event.is_forum_toggled = Some(ChatEventActionIsForumToggled {
                    is_forum: *new_value,
                });
            }
            RawAction::ChannelAdminLogEventActionCreateTopic { topic } => {
                event.action = ChatEventActionType::ForumTopicCreated;
                let (topic_id, title, is_closed, is_hidden) = topic_fields(topic);
                event.forum_topic_created = Some(ChatEventActionForumTopicCreated {
                    topic_info: topic.clone(),
                    topic_id,
                    title,
                    is_closed,
                    is_hidden,
                });
            }
            RawAction::ChannelAdminLogEventActionEditTopic {
                prev_topic,
                new_topic,
            } => {
                let (_, _, prev_closed, prev_hidden) = topic_fields(prev_topic);
                let (topic_id, title, is_closed, is_hidden) = topic_fields(new_topic);
                if prev_closed != is_closed {
                    event.action = ChatEventActionType::ForumTopicToggleIsClosed;
                    event.forum_topic_toggle_is_closed =
                        Some(ChatEventActionForumTopicToggleIsClosed {
                            topic_info: new_topic.clone(),
                            topic_id,
                            title,
                            is_closed,
                            is_hidden,
                        });
                } else if prev_hidden != is_hidden {
                    event.action = ChatEventActionType::ForumTopicToggleIsHidden;
                    event.forum_topic_toggle_is_hidden =
                        Some(ChatEventActionForumTopicToggleIsHidden {
                            topic_info: new_topic.clone(),
                            topic_id,
                            title,
                            is_closed,
                            is_hidden,
                        });
                } else {
                    event.action = ChatEventActionType::ForumTopicEdited;
                    event.forum_topic_edited = Some(ChatEventActionForumTopicEdited {
                        old_topic_info: prev_topic.clone(),
                        new_topic_info: new_topic.clone(),
                    });
                }
            }
            RawAction::ChannelAdminLogEventActionDeleteTopic { topic } => {
                event.action = ChatEventActionType::ForumTopicDeleted;
                let (topic_id, title, is_closed, is_hidden) = topic_fields(topic);
                event.forum_topic_deleted = Some(ChatEventActionForumTopicDeleted {
                    topic_info: topic.clone(),
                    topic_id,
                    title,
                    is_closed,
                    is_hidden,
                });
            }
            RawAction::ChannelAdminLogEventActionPinTopic {
                prev_topic,
                new_topic,
            } => {
                event.action = ChatEventActionType::ForumTopicPinned;
                event.forum_topic_pinned = Some(ChatEventActionForumTopicPinned {
                    old_topic_info: prev_topic.clone(),
                    new_topic_info: new_topic.clone(),
                });
            }
            RawAction::ChannelAdminLogEventActionSendMessage { .. } => {
                // No Kurigram class or action type for send-message;
                // unsupported with the raw event preserved whole.
            }
        }
        event.raw = Some(Box::new(raw));
        event
    }

    /// The preserved raw event, when one was received.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawChannelAdminLogEvent> {
        self.raw.as_deref().cloned()
    }

    /// The populated action as the [`ChatEventAction`] family, or
    /// `Unsupported` with the raw action when Kurigram has no class
    /// for it. `None` when no action field is populated and no raw
    /// event was received: an absent action stays absent, never an
    /// invented one.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One check per action field.
    pub fn action_detail(&self) -> Option<ChatEventAction> {
        if let Some(action) = &self.message_edited {
            return Some(ChatEventAction::MessageEdited(Box::new(action.clone())));
        }
        if let Some(action) = &self.message_deleted {
            return Some(ChatEventAction::MessageDeleted(Box::new(action.clone())));
        }
        if let Some(action) = &self.message_pinned {
            return Some(ChatEventAction::MessagePinned(Box::new(action.clone())));
        }
        if let Some(action) = &self.message_unpinned {
            return Some(ChatEventAction::MessageUnpinned(Box::new(action.clone())));
        }
        if let Some(action) = &self.poll_stopped {
            return Some(ChatEventAction::PollStopped(Box::new(action.clone())));
        }
        if let Some(action) = &self.member_joined {
            return Some(ChatEventAction::MemberJoined(Box::new(action.clone())));
        }
        if let Some(action) = &self.member_joined_by_invite_link {
            return Some(ChatEventAction::MemberJoinedByInviteLink(Box::new(action.clone())));
        }
        if let Some(action) = &self.member_joined_by_request {
            return Some(ChatEventAction::MemberJoinedByRequest(Box::new(action.clone())));
        }
        if let Some(action) = &self.member_invited {
            return Some(ChatEventAction::MemberInvited(Box::new(action.clone())));
        }
        if let Some(action) = &self.member_left {
            return Some(ChatEventAction::MemberLeft(Box::new(action.clone())));
        }
        if let Some(action) = &self.member_promoted {
            return Some(ChatEventAction::MemberPromoted(Box::new(action.clone())));
        }
        if let Some(action) = &self.member_restricted {
            return Some(ChatEventAction::MemberRestricted(Box::new(action.clone())));
        }
        if let Some(action) = &self.member_tag_changed {
            return Some(ChatEventAction::MemberTagChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.member_subscription_extended {
            return Some(ChatEventAction::MemberSubscriptionExtended(Box::new(action.clone())));
        }
        if let Some(action) = &self.available_reactions_changed {
            return Some(ChatEventAction::AvailableReactionsChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.background_changed {
            return Some(ChatEventAction::BackgroundChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.description_changed {
            return Some(ChatEventAction::DescriptionChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.emoji_status_changed {
            return Some(ChatEventAction::EmojiStatusChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.linked_chat_changed {
            return Some(ChatEventAction::LinkedChatChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.location_changed {
            return Some(ChatEventAction::LocationChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.message_auto_delete_time_changed {
            return Some(ChatEventAction::MessageAutoDeleteTimeChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.permissions_changed {
            return Some(ChatEventAction::PermissionsChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.photo_changed {
            return Some(ChatEventAction::PhotoChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.slow_mode_delay_changed {
            return Some(ChatEventAction::SlowModeDelayChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.sticker_set_changed {
            return Some(ChatEventAction::StickerSetChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.custom_emoji_sticker_set_changed {
            return Some(ChatEventAction::CustomEmojiStickerSetChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.title_changed {
            return Some(ChatEventAction::TitleChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.username_changed {
            return Some(ChatEventAction::UsernameChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.active_usernames_changed {
            return Some(ChatEventAction::ActiveUsernamesChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.accent_color_changed {
            return Some(ChatEventAction::AccentColorChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.profile_accent_color_changed {
            return Some(ChatEventAction::ProfileAccentColorChanged(Box::new(action.clone())));
        }
        if let Some(action) = &self.has_protected_content_toggled {
            return Some(ChatEventAction::HasProtectedContentToggled(Box::new(action.clone())));
        }
        if let Some(action) = &self.invites_toggled {
            return Some(ChatEventAction::InvitesToggled(Box::new(action.clone())));
        }
        if let Some(action) = &self.is_all_history_available_toggled {
            return Some(ChatEventAction::IsAllHistoryAvailableToggled(Box::new(action.clone())));
        }
        if let Some(action) = &self.has_aggressive_anti_spam_enabled_toggled {
            return Some(ChatEventAction::HasAggressiveAntiSpamEnabledToggled(Box::new(action.clone())));
        }
        if let Some(action) = &self.sign_messages_toggled {
            return Some(ChatEventAction::SignMessagesToggled(Box::new(action.clone())));
        }
        if let Some(action) = &self.show_message_sender_toggled {
            return Some(ChatEventAction::ShowMessageSenderToggled(Box::new(action.clone())));
        }
        if let Some(action) = &self.automatic_translation_toggled {
            return Some(ChatEventAction::AutomaticTranslationToggled(Box::new(action.clone())));
        }
        if let Some(action) = &self.invite_link_edited {
            return Some(ChatEventAction::InviteLinkEdited(Box::new(action.clone())));
        }
        if let Some(action) = &self.invite_link_revoked {
            return Some(ChatEventAction::InviteLinkRevoked(Box::new(action.clone())));
        }
        if let Some(action) = &self.invite_link_deleted {
            return Some(ChatEventAction::InviteLinkDeleted(Box::new(action.clone())));
        }
        if let Some(action) = &self.video_chat_created {
            return Some(ChatEventAction::VideoChatCreated(Box::new(action.clone())));
        }
        if let Some(action) = &self.video_chat_ended {
            return Some(ChatEventAction::VideoChatEnded(Box::new(action.clone())));
        }
        if let Some(action) = &self.video_chat_mute_new_participants_toggled {
            return Some(ChatEventAction::VideoChatMuteNewParticipantsToggled(Box::new(action.clone())));
        }
        if let Some(action) = &self.video_chat_participant_is_muted_toggled {
            return Some(ChatEventAction::VideoChatParticipantIsMutedToggled(Box::new(action.clone())));
        }
        if let Some(action) = &self.video_chat_participant_volume_level_changed {
            return Some(ChatEventAction::VideoChatParticipantVolumeLevelChanged(Box::new(
                action.clone(),
            )));
        }
        if let Some(action) = &self.is_forum_toggled {
            return Some(ChatEventAction::IsForumToggled(Box::new(action.clone())));
        }
        if let Some(action) = &self.forum_topic_created {
            return Some(ChatEventAction::ForumTopicCreated(Box::new(action.clone())));
        }
        if let Some(action) = &self.forum_topic_edited {
            return Some(ChatEventAction::ForumTopicEdited(Box::new(action.clone())));
        }
        if let Some(action) = &self.forum_topic_toggle_is_closed {
            return Some(ChatEventAction::ForumTopicToggleIsClosed(Box::new(action.clone())));
        }
        if let Some(action) = &self.forum_topic_toggle_is_hidden {
            return Some(ChatEventAction::ForumTopicToggleIsHidden(Box::new(action.clone())));
        }
        if let Some(action) = &self.forum_topic_deleted {
            return Some(ChatEventAction::ForumTopicDeleted(Box::new(action.clone())));
        }
        if let Some(action) = &self.forum_topic_pinned {
            return Some(ChatEventAction::ForumTopicPinned(Box::new(action.clone())));
        }
        match &self.raw {
            Some(raw) => {
                let RawChannelAdminLogEvent::ChannelAdminLogEvent { action, .. } = &**raw;
                Some(ChatEventAction::Unsupported(action.clone()))
            }
            None => None,
        }
    }
}

/// Filters for the chat event log, Kurigram's
/// `ChatEventLogFilters`. Kurigram's `write` never reads
/// `member_invites` on its own (`member_joins` sets both join and
/// invite) and never sets the raw send flag; both quirks are kept
/// literal and tested.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChatEventLogFilters {
    pub message_edits: Option<bool>,
    pub message_deletions: Option<bool>,
    pub message_pins: Option<bool>,
    pub member_joins: Option<bool>,
    pub member_leaves: Option<bool>,
    pub member_invites: Option<bool>,
    pub member_promotions: Option<bool>,
    pub member_restrictions: Option<bool>,
    pub member_tag_changes: Option<bool>,
    pub info_changes: Option<bool>,
    pub setting_changes: Option<bool>,
    pub invite_link_changes: Option<bool>,
    pub video_chat_changes: Option<bool>,
    pub forum_changes: Option<bool>,
    pub subscription_extensions: Option<bool>,
}

impl ChatEventLogFilters {
    /// Kurigram's `write`: each true field sets its raw flags;
    /// absent and false both leave the flag unset.
    #[must_use]
    pub fn to_raw(&self) -> RawChannelAdminLogEventsFilter {
        let on = |value: Option<bool>| value == Some(true);
        RawChannelAdminLogEventsFilter::ChannelAdminLogEventsFilter {
            join: on(self.member_joins),
            leave: on(self.member_leaves),
            invite: on(self.member_joins),
            ban: on(self.member_restrictions),
            unban: on(self.member_restrictions),
            kick: on(self.member_restrictions),
            unkick: on(self.member_restrictions),
            promote: on(self.member_promotions),
            demote: on(self.member_promotions),
            info: on(self.info_changes),
            settings: on(self.setting_changes),
            pinned: on(self.message_pins),
            edit: on(self.message_edits),
            delete: on(self.message_deletions),
            group_call: on(self.video_chat_changes),
            invites: on(self.invite_link_changes),
            send: false,
            forums: on(self.forum_changes),
            sub_extend: on(self.subscription_extensions),
            edit_rank: on(self.member_tag_changes),
        }
    }

    /// Inverse of [`Self::to_raw`] for the flags Kurigram names.
    /// A group counts as set only when every raw flag Kurigram
    /// writes for it is set; the raw send flag has no Kurigram
    /// field and is not represented.
    #[must_use]
    pub fn from_raw(raw: &RawChannelAdminLogEventsFilter) -> Self {
        let RawChannelAdminLogEventsFilter::ChannelAdminLogEventsFilter {
            join,
            leave,
            invite,
            ban,
            unban,
            kick,
            unkick,
            promote,
            demote,
            info,
            settings,
            pinned,
            edit,
            delete,
            group_call,
            invites,
            forums,
            sub_extend,
            edit_rank,
            ..
        } = raw;
        let all = |flags: &[bool]| flags.iter().all(|flag| *flag).then_some(true);
        let some = |flag: bool| flag.then_some(true);
        Self {
            message_edits: some(*edit),
            message_deletions: some(*delete),
            message_pins: some(*pinned),
            member_joins: all(&[*join, *invite]),
            member_leaves: some(*leave),
            member_invites: None,
            member_promotions: all(&[*promote, *demote]),
            member_restrictions: all(&[*ban, *unban, *kick, *unkick]),
            member_tag_changes: some(*edit_rank),
            info_changes: some(*info),
            setting_changes: some(*settings),
            invite_link_changes: some(*invites),
            video_chat_changes: some(*group_call),
            forum_changes: some(*forums),
            subscription_extensions: some(*sub_extend),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::{
        ChannelParticipant as RawChannelParticipant, ChatBannedRights as RawChatBannedRights,
        EmojiStatus as RawEmojiStatus, ExportedChatInvite as RawExportedChatInvite,
        GeoPoint as RawGeoPoint, Photo as RawPhoto,
    };

    fn event(action: RawChannelAdminLogEventAction) -> RawChannelAdminLogEvent {
        RawChannelAdminLogEvent::ChannelAdminLogEvent {
            id: 9,
            date: 1_700_000_000,
            user_id: 42,
            action: Box::new(action),
        }
    }

    fn parse(action: RawChannelAdminLogEventAction) -> ChatEvent {
        ChatEvent::from_raw(event(action), &[], &[], None)
    }

    fn invite() -> RawExportedChatInvite {
        RawExportedChatInvite::ChatInviteExported {
            revoked: false,
            permanent: false,
            request_needed: true,
            link: "https://t.me/+abc".to_owned(),
            admin_id: 42,
            date: 1_700_000_000,
            start_date: None,
            expire_date: None,
            usage_limit: None,
            usage: None,
            requested: None,
            subscription_expired: None,
            title: None,
            subscription_pricing: None,
        }
    }

    fn participant() -> RawChannelParticipant {
        RawChannelParticipant::ChannelParticipant {
            user_id: 7,
            date: 1_700_000_000,
            subscription_until_date: None,
            rank: None,
        }
    }

    #[test]
    fn title_and_toggle_actions_land_in_own_fields() {
        let parsed = parse(
            RawChannelAdminLogEventAction::ChannelAdminLogEventActionChangeTitle {
                prev_value: "old".to_owned(),
                new_value: "new".to_owned(),
            },
        );
        assert_eq!(parsed.action, ChatEventActionType::TitleChanged);
        assert_eq!(parsed.title_changed.as_ref().unwrap().new_title, "new");
        assert_eq!(parsed.member_id, 42);
        assert!(parsed.member.is_none());
        assert!(parsed.to_raw().is_some());

        // Kurigram assigns sign-messages to the anti-spam field;
        // here it lands in its own field.
        let parsed = parse(
            RawChannelAdminLogEventAction::ChannelAdminLogEventActionToggleSignatures {
                new_value: true,
            },
        );
        assert_eq!(parsed.action, ChatEventActionType::SignMessagesToggled);
        assert!(parsed.sign_messages_toggled.unwrap().sign_messages);
        assert!(parsed.has_aggressive_anti_spam_enabled_toggled.is_none());
    }

    #[test]
    fn join_by_request_and_custom_emoji_sticker_set_parse() {
        let parsed = parse(
            RawChannelAdminLogEventAction::ChannelAdminLogEventActionParticipantJoinByRequest {
                invite: Box::new(invite()),
                approved_by: 42,
            },
        );
        assert_eq!(parsed.action, ChatEventActionType::MemberJoinedByRequest);
        let joined = parsed.member_joined_by_request.unwrap();
        assert_eq!(joined.approver_user_id, 42);
        assert!(joined.approver_user.is_none());
        assert_eq!(joined.invite_link.unwrap().invite_link, "https://t.me/+abc");
        assert!(parsed.member_joined_by_invite_link.is_none());

        let parsed = parse(
            RawChannelAdminLogEventAction::ChannelAdminLogEventActionChangeEmojiStickerSet {
                prev_stickerset: Box::new(RawInputStickerSet::InputStickerSetEmpty),
                new_stickerset: Box::new(RawInputStickerSet::InputStickerSetID {
                    id: 55,
                    access_hash: 66,
                }),
            },
        );
        assert_eq!(parsed.action, ChatEventActionType::EmojiStickerSetChanged);
        let changed = parsed.custom_emoji_sticker_set_changed.unwrap();
        assert_eq!(changed.old_sticker_set_id, None);
        assert_eq!(changed.new_sticker_set_id, Some(55));
        assert!(parsed.sticker_set_changed.is_none());
    }

    #[test]
    fn member_and_permissions_actions_keep_old_and_new() {
        let parsed = parse(
            RawChannelAdminLogEventAction::ChannelAdminLogEventActionParticipantToggleAdmin {
                prev_participant: Box::new(participant()),
                new_participant: Box::new(participant()),
            },
        );
        assert_eq!(parsed.action, ChatEventActionType::MemberPromoted);
        let promoted = parsed.member_promoted.unwrap();
        assert_eq!(promoted.old_member.user_id, Some(7));
        assert_eq!(promoted.new_member.user_id, Some(7));

        let rights = RawChatBannedRights::ChatBannedRights {
            view_messages: false,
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
            until_date: 0,
        };
        let parsed = parse(
            RawChannelAdminLogEventAction::ChannelAdminLogEventActionDefaultBannedRights {
                prev_banned_rights: Box::new(rights.clone()),
                new_banned_rights: Box::new(rights),
            },
        );
        assert_eq!(parsed.action, ChatEventActionType::PermissionsChanged);
        assert!(
            !parsed
                .permissions_changed
                .unwrap()
                .new_permissions
                .can_send_messages
        );
    }

    #[test]
    fn absent_nested_values_stay_absent() {
        let parsed = parse(
            RawChannelAdminLogEventAction::ChannelAdminLogEventActionChangePhoto {
                prev_photo: Box::new(RawPhoto::PhotoEmpty { id: 1 }),
                new_photo: Box::new(RawPhoto::PhotoEmpty { id: 2 }),
            },
        );
        let photo = parsed.photo_changed.unwrap();
        assert!(photo.old_photo.is_none() && photo.new_photo.is_none());

        let parsed = parse(
            RawChannelAdminLogEventAction::ChannelAdminLogEventActionChangeEmojiStatus {
                prev_value: Box::new(RawEmojiStatus::EmojiStatusEmpty),
                new_value: Box::new(RawEmojiStatus::EmojiStatus {
                    document_id: 123,
                    until: None,
                }),
            },
        );
        let status = parsed.emoji_status_changed.unwrap();
        assert!(status.old_emoji_status.is_none());
        assert_eq!(status.new_emoji_status.unwrap().custom_emoji_id, Some(123));

        let parsed = parse(
            RawChannelAdminLogEventAction::ChannelAdminLogEventActionChangeLocation {
                prev_value: Box::new(RawChannelLocation::ChannelLocationEmpty),
                new_value: Box::new(RawChannelLocation::ChannelLocation {
                    geo_point: Box::new(RawGeoPoint::GeoPoint {
                        long: 31.0,
                        lat: 30.0,
                        access_hash: 1,
                        accuracy_radius: None,
                    }),
                    address: "Cairo".to_owned(),
                }),
            },
        );
        let location = parsed.location_changed.unwrap();
        assert!(location.old_location.is_none());
        let new_location = location.new_location.unwrap();
        assert_eq!(new_location.latitude, Some(30.0));
        assert_eq!(new_location.address.as_deref(), Some("Cairo"));

        let parsed = parse(
            RawChannelAdminLogEventAction::ChannelAdminLogEventActionChangeLinkedChat {
                prev_value: 0,
                new_value: 99,
            },
        );
        let linked = parsed.linked_chat_changed.unwrap();
        assert_eq!(linked.old_linked_chat_id, None);
        assert_eq!(linked.new_linked_chat_id, Some(99));
        assert!(linked.new_linked_chat.is_none());
    }

    #[test]
    fn send_message_is_unsupported_with_raw_preserved() {
        let parsed = parse(
            RawChannelAdminLogEventAction::ChannelAdminLogEventActionSendMessage {
                message: Box::new(RawMessage::MessageEmpty {
                    id: 5,
                    peer_id: None,
                }),
            },
        );
        assert_eq!(parsed.action, ChatEventActionType::Unsupported);
        assert!(matches!(
            parsed.action_detail(),
            Some(ChatEventAction::Unsupported(_))
        ));
        assert!(parsed.to_raw().is_some());
    }


    #[test]
    fn absent_action_detail_is_none_not_invented() {
        let mut parsed = parse(
            RawChannelAdminLogEventAction::ChannelAdminLogEventActionChangeTitle {
                prev_value: "old".to_owned(),
                new_value: "new".to_owned(),
            },
        );
        parsed.title_changed = None;
        parsed.raw = None;
        assert!(parsed.action_detail().is_none());
    }

    #[test]
    fn peer_resolution_matches_constructor_not_bare_id() {
        // Same numeric id in all three namespaces: resolution must
        // follow the peer constructor, never the bare number.
        let chats = vec![
            Box::new(RawChat::ChatForbidden {
                id: 7,
                title: "group".to_owned(),
            }),
            Box::new(RawChat::ChannelForbidden {
                broadcast: true,
                megagroup: false,
                monoforum: false,
                id: 7,
                access_hash: 0,
                title: "channel".to_owned(),
                until_date: None,
            }),
        ];
        let group = resolve_peer_chat(&[], &chats, &RawPeer::PeerChat { chat_id: 7 }).unwrap();
        assert_eq!(group.title.as_deref(), Some("group"));
        let channel =
            resolve_peer_chat(&[], &chats, &RawPeer::PeerChannel { channel_id: 7 }).unwrap();
        assert_eq!(channel.title.as_deref(), Some("channel"));
        // No user with id 7 was sent, so a user peer stays absent
        // instead of resolving to the group or channel.
        assert!(resolve_peer_chat(&[], &chats, &RawPeer::PeerUser { user_id: 7 }).is_none());
    }

    #[test]
    fn log_filters_write_matches_kurigram_quirks() {
        let filters = ChatEventLogFilters {
            member_joins: Some(true),
            member_restrictions: Some(true),
            member_invites: Some(true),
            message_edits: Some(false),
            ..ChatEventLogFilters::default()
        };
        let raw = filters.to_raw();
        let RawChannelAdminLogEventsFilter::ChannelAdminLogEventsFilter {
            join,
            invite,
            ban,
            unban,
            kick,
            unkick,
            edit,
            send,
            ..
        } = raw;
        assert!(join);
        assert!(invite);
        assert_eq!((ban, unban, kick, unkick), (true, true, true, true));
        assert!(!edit);
        assert!(!send);

        // member_invites alone writes nothing in Kurigram.
        let only_invites = ChatEventLogFilters {
            member_invites: Some(true),
            ..ChatEventLogFilters::default()
        };
        assert_eq!(
            only_invites.to_raw(),
            ChatEventLogFilters::default().to_raw()
        );

        let back = ChatEventLogFilters::from_raw(&filters.to_raw());
        assert_eq!(back.member_joins, Some(true));
        assert_eq!(back.member_restrictions, Some(true));
        assert_eq!(back.member_invites, None);
    }
}
