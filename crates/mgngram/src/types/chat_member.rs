//! Chat member and invite types, Kurigram's `ChatMember`,
//! `ChatMemberUpdated`, `ChatInviteLink`, `ChatJoinRequest`,
//! `ChatJoiner`, `ChatAdminWithInviteLinks`, `FailedToAddMember`,
//! and the `ChatJoinResult` family at `778ab4d`.
//!
//! Kurigram's `_parse` resolves users and chats from the update's
//! user/chat lists and raises when one is missing. Here the ids stay
//! explicit, resolution yields `None` for an absent entry instead of
//! inventing a user or chat, and the whole raw constructor is
//! preserved so conversion back drops nothing the server sent.
//! Timestamps are Unix seconds; zero or absent stays `None`, as
//! Kurigram's `timestamp_to_datetime` does. Bound methods land with
//! the methods phase.

use crate::enums::ChatMemberStatus;
use crate::storage::get_peer_id;
use crate::types::chat::{Chat, ChatAdministratorRights, ChatPermissions};
use crate::types::user::User;
use mgngram_tl::generated::types::messages::ChatInviteJoinResult as RawChatInviteJoinResult;
use mgngram_tl::generated::types::{
    ChannelParticipant as RawChannelParticipant, Chat as RawChat,
    ChatAdminWithInvites as RawChatAdminWithInvites, ChatInviteImporter as RawChatInviteImporter,
    ChatParticipant as RawChatParticipant, ExportedChatInvite as RawExportedChatInvite,
    MissingInvitee as RawMissingInvitee, Peer as RawPeer, Update as RawUpdate,
    Updates as RawUpdates, User as RawUser,
};

fn date(timestamp: i32) -> Option<i32> {
    (timestamp != 0).then_some(timestamp)
}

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

fn resolve_chat_by_id(chats: &[Box<RawChat>], chat_id: i64) -> Option<Chat> {
    chats
        .iter()
        .find(|chat| raw_chat_id(chat) == chat_id)
        .and_then(|chat| Chat::from_raw_chat((**chat).clone()))
}

/// Which raw constructor a [`ChatMember`] came from, so `to_raw`
/// returns the same shape.
#[derive(Debug, Clone, PartialEq)]
pub enum ChatMemberRaw {
    Chat(Box<RawChatParticipant>),
    Channel(Box<RawChannelParticipant>),
}

/// One member of a chat, Kurigram's `ChatMember`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatMember {
    pub status: ChatMemberStatus,
    pub tag: Option<String>,
    pub user: Option<User>,
    pub user_id: Option<i64>,
    pub chat: Option<Chat>,
    /// Marked chat id, for banned or left channel senders.
    pub chat_id: Option<i64>,
    pub custom_title: Option<String>,
    pub until_date: Option<i32>,
    pub joined_date: Option<i32>,
    pub invited_by: Option<User>,
    pub invited_by_id: Option<i64>,
    pub promoted_by: Option<User>,
    pub promoted_by_id: Option<i64>,
    pub restricted_by: Option<User>,
    pub restricted_by_id: Option<i64>,
    pub is_member: Option<bool>,
    pub can_be_edited: Option<bool>,
    pub permissions: Option<ChatPermissions>,
    pub privileges: Option<ChatAdministratorRights>,
    pub subscription_until_date: Option<i32>,
    /// Whole raw constructor as received.
    pub raw: Option<ChatMemberRaw>,
}

impl ChatMember {
    fn empty(status: ChatMemberStatus) -> Self {
        Self {
            status,
            tag: None,
            user: None,
            user_id: None,
            chat: None,
            chat_id: None,
            custom_title: None,
            until_date: None,
            joined_date: None,
            invited_by: None,
            invited_by_id: None,
            promoted_by: None,
            promoted_by_id: None,
            restricted_by: None,
            restricted_by_id: None,
            is_member: None,
            can_be_edited: None,
            permissions: None,
            privileges: None,
            subscription_until_date: None,
            raw: None,
        }
    }

    fn with_user(mut self, users: &[Box<RawUser>], user_id: i64) -> Self {
        self.user = resolve_user(users, user_id);
        self.user_id = Some(user_id);
        self
    }

    fn with_peer(mut self, peer: &RawPeer, users: &[Box<RawUser>], chats: &[Box<RawChat>]) -> Self {
        match peer {
            RawPeer::PeerUser { user_id } => {
                self.user = resolve_user(users, *user_id);
                self.user_id = Some(*user_id);
            }
            RawPeer::PeerChat { chat_id } => {
                self.chat = resolve_chat_by_id(chats, *chat_id);
                self.chat_id = Some(get_peer_id(peer));
            }
            RawPeer::PeerChannel { channel_id } => {
                self.chat = resolve_chat_by_id(chats, *channel_id);
                self.chat_id = Some(get_peer_id(peer));
            }
        }
        self
    }

    /// Parse a raw basic-group participant, Kurigram's `_parse` chat
    /// participant branch.
    #[must_use]
    pub fn from_chat_participant(raw: RawChatParticipant, users: &[Box<RawUser>]) -> Self {
        let mut member = match &raw {
            RawChatParticipant::ChatParticipant {
                user_id,
                inviter_id,
                date: joined,
                rank,
            } => {
                let mut member = Self::empty(ChatMemberStatus::Member).with_user(users, *user_id);
                member.tag.clone_from(rank);
                member.joined_date = date(*joined);
                member.invited_by = resolve_user(users, *inviter_id);
                member.invited_by_id = Some(*inviter_id);
                member
            }
            RawChatParticipant::ChatParticipantAdmin {
                user_id,
                inviter_id,
                date: joined,
                rank,
            } => {
                let mut member =
                    Self::empty(ChatMemberStatus::Administrator).with_user(users, *user_id);
                member.tag.clone_from(rank);
                member.joined_date = date(*joined);
                member.invited_by = resolve_user(users, *inviter_id);
                member.invited_by_id = Some(*inviter_id);
                member
            }
            RawChatParticipant::ChatParticipantCreator { user_id, rank } => {
                let mut member = Self::empty(ChatMemberStatus::Owner).with_user(users, *user_id);
                member.tag.clone_from(rank);
                member
            }
        };
        member.raw = Some(ChatMemberRaw::Chat(Box::new(raw)));
        member
    }

    /// Parse a raw channel participant, Kurigram's `_parse` channel
    /// participant branch.
    #[must_use]
    pub fn from_channel_participant(
        raw: RawChannelParticipant,
        users: &[Box<RawUser>],
        chats: &[Box<RawChat>],
    ) -> Self {
        let mut member = match &raw {
            RawChannelParticipant::ChannelParticipant {
                user_id,
                date: joined,
                subscription_until_date,
                rank,
            } => {
                let mut member = Self::empty(ChatMemberStatus::Member).with_user(users, *user_id);
                member.tag.clone_from(rank);
                member.joined_date = date(*joined);
                member.subscription_until_date = subscription_until_date.and_then(date);
                member
            }
            RawChannelParticipant::ChannelParticipantSelf {
                user_id,
                inviter_id,
                date: joined,
                subscription_until_date,
                rank,
                ..
            } => {
                let mut member = Self::empty(ChatMemberStatus::Member).with_user(users, *user_id);
                member.tag.clone_from(rank);
                member.joined_date = date(*joined);
                member.invited_by = resolve_user(users, *inviter_id);
                member.invited_by_id = Some(*inviter_id);
                member.subscription_until_date = subscription_until_date.and_then(date);
                member
            }
            RawChannelParticipant::ChannelParticipantCreator {
                user_id,
                admin_rights,
                rank,
            } => {
                let mut member = Self::empty(ChatMemberStatus::Owner).with_user(users, *user_id);
                member.tag.clone_from(rank);
                member.custom_title.clone_from(rank);
                member.privileges = Some(ChatAdministratorRights::from_raw(admin_rights));
                member
            }
            RawChannelParticipant::ChannelParticipantAdmin {
                can_edit,
                user_id,
                inviter_id,
                promoted_by,
                date: joined,
                admin_rights,
                rank,
                ..
            } => {
                let mut member =
                    Self::empty(ChatMemberStatus::Administrator).with_user(users, *user_id);
                member.tag.clone_from(rank);
                member.custom_title.clone_from(rank);
                member.joined_date = date(*joined);
                member.promoted_by = resolve_user(users, *promoted_by);
                member.promoted_by_id = Some(*promoted_by);
                if let Some(inviter_id) = inviter_id.filter(|id| *id != 0) {
                    member.invited_by = resolve_user(users, inviter_id);
                    member.invited_by_id = Some(inviter_id);
                }
                member.can_be_edited = Some(*can_edit);
                member.privileges = Some(ChatAdministratorRights::from_raw(admin_rights));
                member
            }
            RawChannelParticipant::ChannelParticipantBanned {
                left,
                peer,
                kicked_by,
                date: joined,
                banned_rights,
                rank,
            } => {
                let permissions = ChatPermissions::from_raw(banned_rights);
                let status = if permissions.denied_view_messages {
                    ChatMemberStatus::Banned
                } else {
                    ChatMemberStatus::Restricted
                };
                let mut member = Self::empty(status).with_peer(peer, users, chats);
                member.tag.clone_from(rank);
                member.until_date = date(permissions.until_date);
                member.joined_date = date(*joined);
                member.is_member = Some(!left);
                member.restricted_by = resolve_user(users, *kicked_by);
                member.restricted_by_id = Some(*kicked_by);
                member.permissions = Some(permissions);
                member
            }
            RawChannelParticipant::ChannelParticipantLeft { peer } => {
                Self::empty(ChatMemberStatus::Left).with_peer(peer, users, chats)
            }
        };
        member.raw = Some(ChatMemberRaw::Channel(Box::new(raw)));
        member
    }

    /// The preserved raw constructor, when one was received.
    #[must_use]
    pub fn to_raw(&self) -> Option<ChatMemberRaw> {
        self.raw.clone()
    }
}

/// An invite link for a chat, Kurigram's `ChatInviteLink`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatInviteLink {
    pub invite_link: String,
    pub date: Option<i32>,
    pub is_primary: Option<bool>,
    pub is_revoked: Option<bool>,
    pub creator: Option<User>,
    pub creator_id: Option<i64>,
    pub name: Option<String>,
    pub creates_join_request: Option<bool>,
    pub start_date: Option<i32>,
    pub expire_date: Option<i32>,
    pub member_limit: Option<i32>,
    pub member_count: Option<i32>,
    pub pending_join_request_count: Option<i32>,
    /// Subscription expiry the raw constructor carries and Kurigram
    /// does not name; kept explicit so nothing is dropped.
    pub subscription_expired: Option<i32>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawExportedChatInvite>>,
}

impl ChatInviteLink {
    /// Parse a raw exported invite. The public-join-requests
    /// constructor yields `None`, as in Kurigram.
    #[must_use]
    pub fn from_raw(raw: RawExportedChatInvite, users: &[Box<RawUser>]) -> Option<Self> {
        let RawExportedChatInvite::ChatInviteExported {
            revoked,
            permanent,
            request_needed,
            link,
            admin_id,
            date: created,
            start_date,
            expire_date,
            usage_limit,
            usage,
            requested,
            subscription_expired,
            title,
            ..
        } = &raw
        else {
            return None;
        };
        Some(Self {
            invite_link: link.clone(),
            date: date(*created),
            is_primary: Some(*permanent),
            is_revoked: Some(*revoked),
            creator: resolve_user(users, *admin_id),
            creator_id: Some(*admin_id),
            name: title.clone(),
            creates_join_request: Some(*request_needed),
            start_date: start_date.and_then(date),
            expire_date: expire_date.and_then(date),
            member_limit: *usage_limit,
            member_count: *usage,
            pending_join_request_count: *requested,
            subscription_expired: *subscription_expired,
            raw: Some(Box::new(raw)),
        })
    }

    /// Raw constructor: the preserved one when received, otherwise
    /// built from the explicit fields. `None` while the creator id
    /// is unknown, rather than inventing one.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawExportedChatInvite> {
        if let Some(raw) = &self.raw {
            return Some((**raw).clone());
        }
        Some(RawExportedChatInvite::ChatInviteExported {
            revoked: self.is_revoked.unwrap_or(false),
            permanent: self.is_primary.unwrap_or(false),
            request_needed: self.creates_join_request.unwrap_or(false),
            link: self.invite_link.clone(),
            admin_id: self.creator_id?,
            date: self.date.unwrap_or(0),
            start_date: self.start_date,
            expire_date: self.expire_date,
            usage_limit: self.member_limit,
            usage: self.member_count,
            requested: self.pending_join_request_count,
            subscription_expired: self.subscription_expired,
            title: self.name.clone(),
            subscription_pricing: None,
        })
    }
}

/// Changes in a chat member's status, Kurigram's `ChatMemberUpdated`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatMemberUpdated {
    pub chat: Option<Chat>,
    /// Marked chat id.
    pub chat_id: i64,
    pub from_user: Option<User>,
    pub from_user_id: i64,
    pub user_id: i64,
    pub date: Option<i32>,
    pub old_chat_member: Option<ChatMember>,
    pub new_chat_member: Option<ChatMember>,
    pub invite_link: Option<ChatInviteLink>,
    pub via_join_request: Option<bool>,
    /// Raw flag Kurigram does not name, preserved for roundtrip.
    pub via_chatlist: bool,
    /// Whole raw update as received.
    pub raw: Option<Box<RawUpdate>>,
}

impl ChatMemberUpdated {
    /// Parse a raw participant update. Other update constructors
    /// yield `None`.
    #[must_use]
    pub fn from_raw_update(
        raw: RawUpdate,
        users: &[Box<RawUser>],
        chats: &[Box<RawChat>],
    ) -> Option<Self> {
        let (chat_id, created, actor_id, user_id, old, new, invite, via_chatlist) = match &raw {
            RawUpdate::UpdateChatParticipant {
                chat_id,
                date: created,
                actor_id,
                user_id,
                prev_participant,
                new_participant,
                invite,
                ..
            } => (
                get_peer_id(&RawPeer::PeerChat { chat_id: *chat_id }),
                *created,
                *actor_id,
                *user_id,
                prev_participant
                    .as_deref()
                    .map(|member| ChatMember::from_chat_participant(member.clone(), users)),
                new_participant
                    .as_deref()
                    .map(|member| ChatMember::from_chat_participant(member.clone(), users)),
                invite.clone(),
                false,
            ),
            RawUpdate::UpdateChannelParticipant {
                via_chatlist,
                channel_id,
                date: created,
                actor_id,
                user_id,
                prev_participant,
                new_participant,
                invite,
                ..
            } => (
                get_peer_id(&RawPeer::PeerChannel {
                    channel_id: *channel_id,
                }),
                *created,
                *actor_id,
                *user_id,
                prev_participant.as_deref().map(|member| {
                    ChatMember::from_channel_participant(member.clone(), users, chats)
                }),
                new_participant.as_deref().map(|member| {
                    ChatMember::from_channel_participant(member.clone(), users, chats)
                }),
                invite.clone(),
                *via_chatlist,
            ),
            _ => return None,
        };
        let raw_chat_id = match &raw {
            RawUpdate::UpdateChatParticipant { chat_id, .. } => *chat_id,
            RawUpdate::UpdateChannelParticipant { channel_id, .. } => *channel_id,
            _ => unreachable!(),
        };
        let via_join_request = match invite.as_deref() {
            Some(RawExportedChatInvite::ChatInvitePublicJoinRequests) => Some(true),
            _ => None,
        };
        Some(Self {
            chat: resolve_chat_by_id(chats, raw_chat_id),
            chat_id,
            from_user: resolve_user(users, actor_id),
            from_user_id: actor_id,
            user_id,
            date: date(created),
            old_chat_member: old,
            new_chat_member: new,
            invite_link: invite.and_then(|invite| ChatInviteLink::from_raw(*invite, users)),
            via_join_request,
            via_chatlist,
            raw: Some(Box::new(raw)),
        })
    }

    /// The preserved raw update, when one was received.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawUpdate> {
        self.raw.as_deref().cloned()
    }
}

/// A join request sent to a chat, Kurigram's `ChatJoinRequest`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatJoinRequest {
    pub chat: Option<Chat>,
    /// Marked chat id.
    pub chat_id: i64,
    pub from_user: Option<User>,
    pub from_user_id: i64,
    pub date: Option<i32>,
    pub bio: String,
    pub invite_link: Option<ChatInviteLink>,
    pub query_id: Option<String>,
    /// Whole raw update as received.
    pub raw: Option<Box<RawUpdate>>,
}

impl ChatJoinRequest {
    /// Parse a raw bot chat-invite-requester update. Other update
    /// constructors yield `None`.
    #[must_use]
    pub fn from_raw_update(
        raw: RawUpdate,
        users: &[Box<RawUser>],
        chats: &[Box<RawChat>],
    ) -> Option<Self> {
        let RawUpdate::UpdateBotChatInviteRequester {
            peer,
            date: created,
            user_id,
            about,
            invite,
            query_id,
            ..
        } = &raw
        else {
            return None;
        };
        let chat = match &**peer {
            RawPeer::PeerUser { user_id } => users
                .iter()
                .find(|user| matches!(&***user, RawUser::User { id, .. } if id == user_id))
                .and_then(|user| Chat::from_raw_user((**user).clone())),
            RawPeer::PeerChat { chat_id } => resolve_chat_by_id(chats, *chat_id),
            RawPeer::PeerChannel { channel_id } => resolve_chat_by_id(chats, *channel_id),
        };
        Some(Self {
            chat,
            chat_id: get_peer_id(peer),
            from_user: resolve_user(users, *user_id),
            from_user_id: *user_id,
            date: date(*created),
            bio: about.clone(),
            invite_link: ChatInviteLink::from_raw((**invite).clone(), users),
            query_id: query_id.filter(|id| *id != 0).map(|id| id.to_string()),
            raw: Some(Box::new(raw)),
        })
    }

    /// The preserved raw update, when one was received.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawUpdate> {
        self.raw.as_deref().cloned()
    }
}

/// A joiner member of a chat, Kurigram's `ChatJoiner`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatJoiner {
    pub user: Option<User>,
    pub user_id: i64,
    pub date: Option<i32>,
    pub bio: Option<String>,
    pub pending: bool,
    /// Raw flag Kurigram does not name, preserved for roundtrip.
    pub via_chatlist: bool,
    pub approved_by: Option<User>,
    pub approved_by_id: Option<i64>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawChatInviteImporter>>,
}

impl ChatJoiner {
    #[must_use]
    pub fn from_raw(raw: RawChatInviteImporter, users: &[Box<RawUser>]) -> Self {
        let RawChatInviteImporter::ChatInviteImporter {
            requested,
            via_chatlist,
            user_id,
            date: joined,
            about,
            approved_by,
        } = &raw;
        let approved_by_id = approved_by.filter(|id| *id != 0);
        Self {
            user: resolve_user(users, *user_id),
            user_id: *user_id,
            date: date(*joined),
            bio: about.clone(),
            pending: *requested,
            via_chatlist: *via_chatlist,
            approved_by: approved_by_id.and_then(|id| resolve_user(users, id)),
            approved_by_id,
            raw: Some(Box::new(raw)),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawChatInviteImporter {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawChatInviteImporter::ChatInviteImporter {
            requested: self.pending,
            via_chatlist: self.via_chatlist,
            user_id: self.user_id,
            date: self.date.unwrap_or(0),
            about: self.bio.clone(),
            approved_by: self.approved_by_id,
        }
    }
}

/// An administrator that created invite links, Kurigram's
/// `ChatAdminWithInviteLinks`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatAdminWithInviteLinks {
    pub admin: Option<User>,
    pub admin_id: i64,
    pub chat_invite_links_count: i32,
    pub revoked_chat_invite_links_count: Option<i32>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawChatAdminWithInvites>>,
}

impl ChatAdminWithInviteLinks {
    #[must_use]
    pub fn from_raw(raw: RawChatAdminWithInvites, users: &[Box<RawUser>]) -> Self {
        let RawChatAdminWithInvites::ChatAdminWithInvites {
            admin_id,
            invites_count,
            revoked_invites_count,
        } = &raw;
        Self {
            admin: resolve_user(users, *admin_id),
            admin_id: *admin_id,
            chat_invite_links_count: *invites_count,
            revoked_chat_invite_links_count: Some(*revoked_invites_count),
            raw: Some(Box::new(raw)),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawChatAdminWithInvites {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawChatAdminWithInvites::ChatAdminWithInvites {
            admin_id: self.admin_id,
            invites_count: self.chat_invite_links_count,
            revoked_invites_count: self.revoked_chat_invite_links_count.unwrap_or(0),
        }
    }
}

/// A user that failed to be added to a chat, Kurigram's
/// `FailedToAddMember`.
#[derive(Debug, Clone, PartialEq)]
pub struct FailedToAddMember {
    pub user_id: i64,
    pub premium_would_allow_invite: bool,
    pub premium_required_to_send_messages: bool,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawMissingInvitee>>,
}

impl FailedToAddMember {
    #[must_use]
    pub fn from_raw(raw: RawMissingInvitee) -> Self {
        let RawMissingInvitee::MissingInvitee {
            premium_would_allow_invite,
            premium_required_for_pm,
            user_id,
        } = &raw;
        Self {
            user_id: *user_id,
            premium_would_allow_invite: *premium_would_allow_invite,
            premium_required_to_send_messages: *premium_required_for_pm,
            raw: Some(Box::new(raw)),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawMissingInvitee {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawMissingInvitee::MissingInvitee {
            premium_would_allow_invite: self.premium_would_allow_invite,
            premium_required_for_pm: self.premium_required_to_send_messages,
            user_id: self.user_id,
        }
    }
}

/// Successful chat join, Kurigram's `ChatJoinResultSuccess`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatJoinResultSuccess {
    pub chat: Option<Chat>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawChatInviteJoinResult>>,
}

/// Join request sent, Kurigram's `ChatJoinResultRequestSent`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChatJoinResultRequestSent;

/// Guard-bot approval required, Kurigram's
/// `ChatJoinResultGuardBotApprovalRequired`. The current raw
/// constructor carries no web-view URL, so `url` stays absent
/// rather than invented.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatJoinResultGuardBotApprovalRequired {
    pub bot: Option<User>,
    pub bot_id: i64,
    pub url: Option<String>,
    pub query_id: Option<String>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawChatInviteJoinResult>>,
}

/// Join declined by the guard bot, Kurigram's `ChatJoinResultDeclined`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChatJoinResultDeclined;

/// Result of joining a chat, Kurigram's `ChatJoinResult` family.
#[derive(Debug, Clone, PartialEq)]
pub enum ChatJoinResult {
    Success(ChatJoinResultSuccess),
    RequestSent(ChatJoinResultRequestSent),
    GuardBotApprovalRequired(ChatJoinResultGuardBotApprovalRequired),
    Declined(ChatJoinResultDeclined),
}

impl ChatJoinResult {
    /// Parse a raw join result, Kurigram's `_parse`: success takes
    /// the first chat of the updates container, the web-view
    /// constructor resolves the guard bot from its user list.
    #[must_use]
    pub fn from_raw(raw: RawChatInviteJoinResult) -> Self {
        match &raw {
            RawChatInviteJoinResult::ChatInviteJoinResultOk { updates } => {
                let chats = match &**updates {
                    RawUpdates::UpdatesCombined { chats, .. }
                    | RawUpdates::Updates { chats, .. } => Some(chats),
                    _ => None,
                };
                let chat = chats
                    .and_then(|chats| chats.first())
                    .and_then(|chat| Chat::from_raw_chat((**chat).clone()));
                Self::Success(ChatJoinResultSuccess {
                    chat,
                    raw: Some(Box::new(raw)),
                })
            }
            RawChatInviteJoinResult::ChatInviteJoinResultWebView {
                bot_id,
                query_id,
                users,
            } => Self::GuardBotApprovalRequired(ChatJoinResultGuardBotApprovalRequired {
                bot: resolve_user(users, *bot_id),
                bot_id: *bot_id,
                url: None,
                query_id: (*query_id != 0).then(|| query_id.to_string()),
                raw: Some(Box::new(raw)),
            }),
        }
    }

    /// The preserved raw constructor, when one was received.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawChatInviteJoinResult> {
        match self {
            Self::Success(success) => success.raw.as_deref().cloned(),
            Self::GuardBotApprovalRequired(guard) => guard.raw.as_deref().cloned(),
            Self::RequestSent(_) | Self::Declined(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::{
        ChatAdminRights as RawAdminRights, ChatBannedRights as RawBannedRights,
    };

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

    fn banned_rights(view_messages: bool) -> RawBannedRights {
        RawBannedRights::ChatBannedRights {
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
            until_date: 1_900_000_000,
        }
    }

    #[test]
    fn chat_participant_member_and_creator() {
        let users = vec![raw_user(10), raw_user(11)];
        let raw = RawChatParticipant::ChatParticipant {
            user_id: 10,
            inviter_id: 11,
            date: 1_700_000_000,
            rank: Some("tag".to_owned()),
        };
        let member = ChatMember::from_chat_participant(raw.clone(), &users);
        assert_eq!(member.status, ChatMemberStatus::Member);
        assert_eq!(member.user.as_ref().map(|user| user.id), Some(10));
        assert_eq!(member.invited_by.as_ref().map(|user| user.id), Some(11));
        assert_eq!(member.joined_date, Some(1_700_000_000));
        assert_eq!(member.tag.as_deref(), Some("tag"));
        assert_eq!(member.to_raw(), Some(ChatMemberRaw::Chat(Box::new(raw))));

        let creator = ChatMember::from_chat_participant(
            RawChatParticipant::ChatParticipantCreator {
                user_id: 10,
                rank: None,
            },
            &[],
        );
        assert_eq!(creator.status, ChatMemberStatus::Owner);
        assert_eq!(creator.user, None);
        assert_eq!(creator.user_id, Some(10));
        assert_eq!(creator.joined_date, None);
    }

    #[test]
    fn channel_admin_and_banned() {
        let users = vec![raw_user(10), raw_user(11)];
        let admin = ChatMember::from_channel_participant(
            RawChannelParticipant::ChannelParticipantAdmin {
                can_edit: true,
                self_: false,
                user_id: 10,
                inviter_id: None,
                promoted_by: 11,
                date: 0,
                admin_rights: Box::new(RawAdminRights::ChatAdminRights {
                    change_info: true,
                    post_messages: false,
                    edit_messages: false,
                    delete_messages: true,
                    ban_users: false,
                    invite_users: false,
                    pin_messages: false,
                    add_admins: false,
                    anonymous: false,
                    manage_call: false,
                    other: true,
                    manage_topics: false,
                    post_stories: false,
                    edit_stories: false,
                    delete_stories: false,
                    manage_direct_messages: false,
                    manage_ranks: false,
                    manage_linked_peers: false,
                    manage_welcome_messages: false,
                }),
                rank: Some("boss".to_owned()),
            },
            &users,
            &[],
        );
        assert_eq!(admin.status, ChatMemberStatus::Administrator);
        assert_eq!(admin.custom_title.as_deref(), Some("boss"));
        assert_eq!(admin.can_be_edited, Some(true));
        assert_eq!(admin.joined_date, None);
        assert_eq!(admin.invited_by_id, None);
        assert!(
            admin
                .privileges
                .as_ref()
                .is_some_and(|p| p.can_delete_messages)
        );

        let banned = ChatMember::from_channel_participant(
            RawChannelParticipant::ChannelParticipantBanned {
                left: false,
                peer: Box::new(RawPeer::PeerChannel { channel_id: 55 }),
                kicked_by: 11,
                date: 1_700_000_000,
                banned_rights: Box::new(banned_rights(true)),
                rank: None,
            },
            &users,
            &[],
        );
        assert_eq!(banned.status, ChatMemberStatus::Banned);
        assert_eq!(banned.user_id, None);
        assert_eq!(banned.chat_id, Some(-1_000_000_000_055));
        assert_eq!(banned.is_member, Some(true));
        assert_eq!(banned.until_date, Some(1_900_000_000));
        assert!(
            banned
                .permissions
                .as_ref()
                .is_some_and(|p| !p.can_send_messages)
        );

        let restricted = ChatMember::from_channel_participant(
            RawChannelParticipant::ChannelParticipantBanned {
                left: true,
                peer: Box::new(RawPeer::PeerUser { user_id: 10 }),
                kicked_by: 11,
                date: 1_700_000_000,
                banned_rights: Box::new(banned_rights(false)),
                rank: None,
            },
            &users,
            &[],
        );
        assert_eq!(restricted.status, ChatMemberStatus::Restricted);
        assert_eq!(restricted.is_member, Some(false));
    }

    #[test]
    fn invite_link_roundtrip_and_public_join_requests() {
        let users = vec![raw_user(11)];
        let raw = RawExportedChatInvite::ChatInviteExported {
            revoked: false,
            permanent: true,
            request_needed: true,
            link: "https://t.me/+abc".to_owned(),
            admin_id: 11,
            date: 1_700_000_000,
            start_date: None,
            expire_date: Some(1_800_000_000),
            usage_limit: Some(5),
            usage: Some(2),
            requested: Some(1),
            subscription_expired: None,
            title: Some("main".to_owned()),
            subscription_pricing: None,
        };
        let link = ChatInviteLink::from_raw(raw.clone(), &users).expect("exported link");
        assert_eq!(link.creator.as_ref().map(|user| user.id), Some(11));
        assert_eq!(link.is_primary, Some(true));
        assert_eq!(link.member_limit, Some(5));
        assert_eq!(link.to_raw(), Some(raw));

        assert!(
            ChatInviteLink::from_raw(RawExportedChatInvite::ChatInvitePublicJoinRequests, &users)
                .is_none()
        );
    }

    #[test]
    fn member_updated_and_join_request() {
        let users = vec![raw_user(10), raw_user(11)];
        let raw = RawUpdate::UpdateChannelParticipant {
            via_chatlist: false,
            channel_id: 55,
            date: 1_700_000_000,
            actor_id: 11,
            user_id: 10,
            prev_participant: None,
            new_participant: Some(Box::new(RawChannelParticipant::ChannelParticipant {
                user_id: 10,
                date: 1_700_000_000,
                subscription_until_date: None,
                rank: None,
            })),
            invite: Some(Box::new(
                RawExportedChatInvite::ChatInvitePublicJoinRequests,
            )),
            qts: 3,
        };
        let updated = ChatMemberUpdated::from_raw_update(raw.clone(), &users, &[])
            .expect("participant update");
        assert_eq!(updated.chat_id, -1_000_000_000_055);
        assert_eq!(updated.via_join_request, Some(true));
        assert_eq!(updated.invite_link, None);
        assert_eq!(
            updated.new_chat_member.as_ref().map(|m| m.status),
            Some(ChatMemberStatus::Member)
        );
        assert_eq!(updated.to_raw(), Some(raw));

        let request_raw = RawUpdate::UpdateBotChatInviteRequester {
            peer: Box::new(RawPeer::PeerChannel { channel_id: 55 }),
            date: 1_700_000_000,
            user_id: 10,
            about: "hello".to_owned(),
            invite: Box::new(RawExportedChatInvite::ChatInvitePublicJoinRequests),
            qts: 4,
            query_id: Some(99),
        };
        let request = ChatJoinRequest::from_raw_update(request_raw.clone(), &users, &[])
            .expect("join request");
        assert_eq!(request.bio, "hello");
        assert_eq!(request.query_id.as_deref(), Some("99"));
        assert_eq!(request.to_raw(), Some(request_raw));
    }

    #[test]
    fn joiner_admin_and_failed_member() {
        let users = vec![raw_user(10), raw_user(11)];
        let joiner_raw = RawChatInviteImporter::ChatInviteImporter {
            requested: true,
            via_chatlist: false,
            user_id: 10,
            date: 1_700_000_000,
            about: Some("bio".to_owned()),
            approved_by: Some(11),
        };
        let joiner = ChatJoiner::from_raw(joiner_raw.clone(), &users);
        assert!(joiner.pending);
        assert_eq!(joiner.approved_by.as_ref().map(|user| user.id), Some(11));
        assert_eq!(joiner.to_raw(), joiner_raw);

        let admin_raw = RawChatAdminWithInvites::ChatAdminWithInvites {
            admin_id: 11,
            invites_count: 3,
            revoked_invites_count: 1,
        };
        let admin = ChatAdminWithInviteLinks::from_raw(admin_raw.clone(), &users);
        assert_eq!(admin.chat_invite_links_count, 3);
        assert_eq!(admin.to_raw(), admin_raw);

        let failed_raw = RawMissingInvitee::MissingInvitee {
            premium_would_allow_invite: true,
            premium_required_for_pm: false,
            user_id: 10,
        };
        let failed = FailedToAddMember::from_raw(failed_raw.clone());
        assert!(failed.premium_would_allow_invite);
        assert_eq!(failed.to_raw(), failed_raw);
    }

    #[test]
    fn join_result_webview_and_units() {
        let raw = RawChatInviteJoinResult::ChatInviteJoinResultWebView {
            bot_id: 11,
            query_id: 77,
            users: vec![raw_user(11)],
        };
        let result = ChatJoinResult::from_raw(raw.clone());
        let ChatJoinResult::GuardBotApprovalRequired(guard) = &result else {
            panic!("expected guard bot result");
        };
        assert_eq!(guard.bot.as_ref().map(|user| user.id), Some(11));
        assert_eq!(guard.url, None);
        assert_eq!(guard.query_id.as_deref(), Some("77"));
        assert_eq!(result.to_raw(), Some(raw));
        assert_eq!(
            ChatJoinResult::RequestSent(ChatJoinResultRequestSent).to_raw(),
            None
        );
    }
}
