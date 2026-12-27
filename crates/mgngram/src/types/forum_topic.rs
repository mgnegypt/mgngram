//! Forum and topic types, Kurigram's forum/topic family (batch 23):
//! `ForumTopic`, `DirectMessagesTopic`, and the topic service-message
//! types `ForumTopicCreated`, `ForumTopicEdited`, `ForumTopicClosed`,
//! `ForumTopicReopened`, `GeneralForumTopicHidden`, and
//! `GeneralForumTopicUnhidden`.
//!
//! Kurigram resolves `Chat`/`User`/`Message` objects from the
//! users/chats/messages maps inside these parsers. That is
//! client-layer work: peers and messages stay explicit `*_id` fields
//! here, never invented. Dates are Unix timestamps; a zero or absent
//! timestamp stays absent, matching Kurigram's
//! `timestamp_to_datetime`. Whole raw constructors are preserved, and
//! fields Kurigram does not name (`peer`, read markers,
//! `notify_settings`, `draft`, `title_missing`) stay reachable
//! through that raw instead of being dropped.
//!
//! Two declared deviations from Kurigram's parsers, both keeping an
//! absent value absent instead of inventing one: Kurigram's
//! `ForumTopic._parse` and `_parse_message` stringify a missing
//! `icon_emoji_id` into the literal text `"None"`, and
//! `DirectMessagesTopic._parse` reads `topic.peer.user_id`
//! unconditionally. Here a missing icon emoji stays `None`, and a
//! direct-messages topic whose peer is not a user keeps the explicit
//! peer id with `user_id` absent.

use crate::storage::{PeerType, ZERO_CHANNEL_ID, get_peer_id, get_peer_type};
use mgngram_tl::generated::types::{
    ForumTopic as RawForumTopic, MessageAction as RawMessageAction, Peer as RawPeer,
    PeerNotifySettings as RawPeerNotifySettings, SavedDialog as RawSavedDialog,
};

fn ts(value: i32) -> Option<i32> {
    (value != 0).then_some(value)
}

/// Rebuilds a raw `Peer` from a high-level peer id, or `None` when
/// the id is out of range or names a secret/monoforum chat, which
/// have no `Peer` constructor.
fn peer_from_id(peer_id: i64) -> Option<RawPeer> {
    match get_peer_type(peer_id)? {
        PeerType::User => Some(RawPeer::PeerUser { user_id: peer_id }),
        PeerType::Chat => Some(RawPeer::PeerChat { chat_id: -peer_id }),
        PeerType::Channel => Some(RawPeer::PeerChannel {
            channel_id: ZERO_CHANNEL_ID - peer_id,
        }),
        PeerType::SecretChat | PeerType::Monoforum => None,
    }
}

/// Kurigram's `ForumTopic`. The creator chat and the top message
/// stay explicit ids until the client layer resolves them.
#[derive(Debug, Clone, PartialEq)]
pub struct ForumTopic {
    pub id: i32,
    pub name: Option<String>,
    pub date: Option<i32>,
    pub icon_color: Option<i32>,
    pub icon_custom_emoji_id: Option<String>,
    /// High-level id of the topic creator peer (`from_id`).
    pub creator_id: Option<i64>,
    /// High-level id of the chat the topic belongs to (`peer`).
    /// Kurigram does not name this field; it is explicit here so a
    /// hand-built topic can be written back without inventing a peer.
    pub peer_id: Option<i64>,
    /// Id of the last message in the topic, explicit until the
    /// client layer resolves the message.
    pub top_message_id: Option<i32>,
    pub unread_count: Option<i32>,
    pub unread_mentions_count: Option<i32>,
    pub unread_reactions_count: Option<i32>,
    pub unread_poll_vote_count: Option<i32>,
    pub is_my: Option<bool>,
    pub is_closed: Option<bool>,
    pub is_pinned: Option<bool>,
    pub is_short: Option<bool>,
    pub is_hidden: Option<bool>,
    pub is_deleted: Option<bool>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawForumTopic>>,
}

impl ForumTopic {
    #[must_use]
    pub fn from_raw(raw: RawForumTopic) -> Self {
        match &raw {
            RawForumTopic::ForumTopicDeleted { id } => Self {
                id: *id,
                name: None,
                date: None,
                icon_color: None,
                icon_custom_emoji_id: None,
                creator_id: None,
                peer_id: None,
                top_message_id: None,
                unread_count: None,
                unread_mentions_count: None,
                unread_reactions_count: None,
                unread_poll_vote_count: None,
                is_my: None,
                is_closed: None,
                is_pinned: None,
                is_short: None,
                is_hidden: None,
                is_deleted: Some(true),
                raw: Some(Box::new(raw)),
            },
            RawForumTopic::ForumTopic {
                my,
                closed,
                pinned,
                short,
                hidden,
                title_missing: _,
                id,
                date,
                peer,
                title,
                icon_color,
                icon_emoji_id,
                top_message,
                read_inbox_max_id: _,
                read_outbox_max_id: _,
                unread_count,
                unread_mentions_count,
                unread_reactions_count,
                unread_poll_votes_count,
                from_id,
                notify_settings: _,
                draft: _,
            } => Self {
                id: *id,
                name: Some(title.clone()),
                date: ts(*date),
                icon_color: Some(*icon_color),
                icon_custom_emoji_id: icon_emoji_id.map(|emoji_id| emoji_id.to_string()),
                creator_id: Some(get_peer_id(from_id)),
                peer_id: Some(get_peer_id(peer)),
                top_message_id: Some(*top_message),
                unread_count: Some(*unread_count),
                unread_mentions_count: Some(*unread_mentions_count),
                unread_reactions_count: Some(*unread_reactions_count),
                unread_poll_vote_count: Some(*unread_poll_votes_count),
                is_my: Some(*my),
                is_closed: Some(*closed),
                is_pinned: Some(*pinned),
                is_short: Some(*short),
                is_hidden: Some(*hidden),
                is_deleted: None,
                raw: Some(Box::new(raw)),
            },
        }
    }

    /// Writes the topic back. A parsed topic returns its whole raw
    /// constructor. A hand-built topic is rebuilt from the typed
    /// fields, with the raw-only fields Kurigram does not name
    /// (`title_missing`, read markers, `notify_settings`, `draft`)
    /// at their absent defaults; it returns `None` when the peer or
    /// creator id is absent or cannot name a `Peer`, rather than
    /// inventing one.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawForumTopic> {
        if let Some(raw) = &self.raw {
            return Some((**raw).clone());
        }
        if self.is_deleted == Some(true) {
            return Some(RawForumTopic::ForumTopicDeleted { id: self.id });
        }
        Some(RawForumTopic::ForumTopic {
            my: self.is_my.unwrap_or(false),
            closed: self.is_closed.unwrap_or(false),
            pinned: self.is_pinned.unwrap_or(false),
            short: self.is_short.unwrap_or(false),
            hidden: self.is_hidden.unwrap_or(false),
            title_missing: false,
            id: self.id,
            date: self.date.unwrap_or(0),
            peer: Box::new(peer_from_id(self.peer_id?)?),
            title: self.name.clone().unwrap_or_default(),
            icon_color: self.icon_color.unwrap_or(0),
            icon_emoji_id: self
                .icon_custom_emoji_id
                .as_deref()
                .and_then(|emoji_id| emoji_id.parse().ok()),
            top_message: self.top_message_id.unwrap_or(0),
            read_inbox_max_id: 0,
            read_outbox_max_id: 0,
            unread_count: self.unread_count.unwrap_or(0),
            unread_mentions_count: self.unread_mentions_count.unwrap_or(0),
            unread_reactions_count: self.unread_reactions_count.unwrap_or(0),
            unread_poll_votes_count: self.unread_poll_vote_count.unwrap_or(0),
            from_id: Box::new(peer_from_id(self.creator_id?)?),
            notify_settings: Box::new(RawPeerNotifySettings::PeerNotifySettings {
                show_previews: None,
                silent: None,
                mute_until: None,
                ios_sound: None,
                android_sound: None,
                other_sound: None,
                stories_muted: None,
                stories_hide_sender: None,
                stories_ios_sound: None,
                stories_android_sound: None,
                stories_other_sound: None,
            }),
            draft: None,
        })
    }
}

/// Kurigram's `DirectMessagesTopic`, parsed from the raw
/// `monoForumDialog` constructor. The topic user and the last
/// message stay explicit ids until the client layer resolves them.
#[derive(Debug, Clone, PartialEq)]
pub struct DirectMessagesTopic {
    pub id: i64,
    /// The user that created the topic, explicit until resolved.
    /// Absent when the raw peer is not a user.
    pub user_id: Option<i64>,
    pub can_send_unpaid_messages: Option<bool>,
    pub is_marked_as_unread: Option<bool>,
    pub unread_count: Option<i32>,
    pub last_read_inbox_message_id: Option<i32>,
    pub last_read_outbox_message_id: Option<i32>,
    pub unread_reactions_count: Option<i32>,
    /// Id of the last message in the topic, explicit until the
    /// client layer resolves the message.
    pub last_message_id: Option<i32>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawSavedDialog>>,
}

impl DirectMessagesTopic {
    /// Parses a raw `SavedDialog`, or `None` when it is not a
    /// `monoForumDialog`.
    #[must_use]
    pub fn from_raw(raw: RawSavedDialog) -> Option<Self> {
        let RawSavedDialog::MonoForumDialog {
            unread_mark,
            nopaid_messages_exception,
            peer,
            top_message,
            read_inbox_max_id,
            read_outbox_max_id,
            unread_count,
            unread_reactions_count,
            draft: _,
        } = &raw
        else {
            return None;
        };
        let peer_id = get_peer_id(peer);
        Some(Self {
            id: peer_id,
            user_id: matches!(**peer, RawPeer::PeerUser { .. }).then_some(peer_id),
            can_send_unpaid_messages: Some(*nopaid_messages_exception),
            is_marked_as_unread: Some(*unread_mark),
            unread_count: Some(*unread_count),
            last_read_inbox_message_id: Some(*read_inbox_max_id),
            last_read_outbox_message_id: Some(*read_outbox_max_id),
            unread_reactions_count: Some(*unread_reactions_count),
            last_message_id: Some(*top_message),
            raw: Some(Box::new(raw)),
        })
    }

    /// Writes the topic back. A parsed topic returns its whole raw
    /// constructor. A hand-built topic is rebuilt from the typed
    /// fields with `draft` absent; it returns `None` when `id`
    /// cannot name a `Peer`, rather than inventing one.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawSavedDialog> {
        if let Some(raw) = &self.raw {
            return Some((**raw).clone());
        }
        Some(RawSavedDialog::MonoForumDialog {
            unread_mark: self.is_marked_as_unread.unwrap_or(false),
            nopaid_messages_exception: self.can_send_unpaid_messages.unwrap_or(false),
            peer: Box::new(peer_from_id(self.id)?),
            top_message: self.last_message_id.unwrap_or(0),
            read_inbox_max_id: self.last_read_inbox_message_id.unwrap_or(0),
            read_outbox_max_id: self.last_read_outbox_message_id.unwrap_or(0),
            unread_count: self.unread_count.unwrap_or(0),
            unread_reactions_count: self.unread_reactions_count.unwrap_or(0),
            draft: None,
        })
    }
}

/// Kurigram's `ForumTopicCreated` service message. The topic id is
/// the service message id, supplied by the caller as Kurigram reads
/// it from the message.
#[derive(Debug, Clone, PartialEq)]
pub struct ForumTopicCreated {
    pub id: i32,
    pub title: Option<String>,
    pub icon_color: Option<i32>,
    pub custom_emoji_id: Option<String>,
    /// Whole raw action as received.
    pub raw: Option<Box<RawMessageAction>>,
}

impl ForumTopicCreated {
    /// Parses a raw `messageActionTopicCreate`, or `None` for any
    /// other action.
    #[must_use]
    pub fn from_raw(id: i32, raw: RawMessageAction) -> Option<Self> {
        let RawMessageAction::MessageActionTopicCreate {
            title_missing: _,
            title,
            icon_color,
            icon_emoji_id,
        } = &raw
        else {
            return None;
        };
        Some(Self {
            id,
            title: Some(title.clone()),
            icon_color: Some(*icon_color),
            custom_emoji_id: icon_emoji_id.map(|emoji_id| emoji_id.to_string()),
            raw: Some(Box::new(raw)),
        })
    }

    #[must_use]
    pub fn to_raw(&self) -> RawMessageAction {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawMessageAction::MessageActionTopicCreate {
            title_missing: false,
            title: self.title.clone().unwrap_or_default(),
            icon_color: self.icon_color.unwrap_or(0),
            icon_emoji_id: self
                .custom_emoji_id
                .as_deref()
                .and_then(|emoji_id| emoji_id.parse().ok()),
        }
    }
}

/// Kurigram's `ForumTopicEdited` service message.
#[derive(Debug, Clone, PartialEq)]
pub struct ForumTopicEdited {
    pub title: Option<String>,
    pub icon_color: Option<i32>,
    pub custom_emoji_id: Option<String>,
    pub is_closed: Option<bool>,
    pub is_hidden: Option<bool>,
    /// Whole raw action as received.
    pub raw: Option<Box<RawMessageAction>>,
}

impl ForumTopicEdited {
    /// Parses a raw `messageActionTopicEdit`, or `None` for any
    /// other action. Kurigram reads `icon_color` with `getattr`
    /// defaulting to `None`; the raw constructor has no such field,
    /// so it stays absent here and whole in `raw`.
    #[must_use]
    pub fn from_raw(raw: RawMessageAction) -> Option<Self> {
        let RawMessageAction::MessageActionTopicEdit {
            title,
            icon_emoji_id,
            closed,
            hidden,
        } = &raw
        else {
            return None;
        };
        Some(Self {
            title: title.clone(),
            icon_color: None,
            custom_emoji_id: icon_emoji_id.map(|emoji_id| emoji_id.to_string()),
            is_closed: *closed,
            is_hidden: *hidden,
            raw: Some(Box::new(raw)),
        })
    }

    #[must_use]
    pub fn to_raw(&self) -> RawMessageAction {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawMessageAction::MessageActionTopicEdit {
            title: self.title.clone(),
            icon_emoji_id: self
                .custom_emoji_id
                .as_deref()
                .and_then(|emoji_id| emoji_id.parse().ok()),
            closed: self.is_closed,
            hidden: self.is_hidden,
        }
    }
}

/// Kurigram's `ForumTopicClosed` service message. It holds no
/// information in Kurigram; the whole raw action is preserved here.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ForumTopicClosed {
    /// Whole raw action as received.
    pub raw: Option<Box<RawMessageAction>>,
}

impl ForumTopicClosed {
    /// Parses a raw `messageActionTopicEdit` that closes the topic,
    /// or `None` for any other action.
    #[must_use]
    pub fn from_raw(raw: RawMessageAction) -> Option<Self> {
        match &raw {
            RawMessageAction::MessageActionTopicEdit {
                closed: Some(true), ..
            } => Some(Self {
                raw: Some(Box::new(raw)),
            }),
            _ => None,
        }
    }
}

/// Kurigram's `ForumTopicReopened` service message. It holds no
/// information in Kurigram; the whole raw action is preserved here.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ForumTopicReopened {
    /// Whole raw action as received.
    pub raw: Option<Box<RawMessageAction>>,
}

impl ForumTopicReopened {
    /// Parses a raw `messageActionTopicEdit` that reopens the topic,
    /// or `None` for any other action.
    #[must_use]
    pub fn from_raw(raw: RawMessageAction) -> Option<Self> {
        match &raw {
            RawMessageAction::MessageActionTopicEdit {
                closed: Some(false),
                ..
            } => Some(Self {
                raw: Some(Box::new(raw)),
            }),
            _ => None,
        }
    }
}

/// Kurigram's `GeneralForumTopicHidden` service message. It holds
/// no information in Kurigram; the whole raw action is preserved
/// here.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GeneralForumTopicHidden {
    /// Whole raw action as received.
    pub raw: Option<Box<RawMessageAction>>,
}

impl GeneralForumTopicHidden {
    /// Parses a raw `messageActionTopicEdit` that hides the general
    /// topic, or `None` for any other action.
    #[must_use]
    pub fn from_raw(raw: RawMessageAction) -> Option<Self> {
        match &raw {
            RawMessageAction::MessageActionTopicEdit {
                hidden: Some(true), ..
            } => Some(Self {
                raw: Some(Box::new(raw)),
            }),
            _ => None,
        }
    }
}

/// Kurigram's `GeneralForumTopicUnhidden` service message. It holds
/// no information in Kurigram; the whole raw action is preserved
/// here.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GeneralForumTopicUnhidden {
    /// Whole raw action as received.
    pub raw: Option<Box<RawMessageAction>>,
}

impl GeneralForumTopicUnhidden {
    /// Parses a raw `messageActionTopicEdit` that unhides the
    /// general topic, or `None` for any other action.
    #[must_use]
    pub fn from_raw(raw: RawMessageAction) -> Option<Self> {
        match &raw {
            RawMessageAction::MessageActionTopicEdit {
                hidden: Some(false),
                ..
            } => Some(Self {
                raw: Some(Box::new(raw)),
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_topic() -> RawForumTopic {
        RawForumTopic::ForumTopic {
            my: true,
            closed: false,
            pinned: true,
            short: false,
            hidden: false,
            title_missing: false,
            id: 7,
            date: 1_700_000_000,
            peer: Box::new(RawPeer::PeerChannel { channel_id: 123 }),
            title: "General".to_string(),
            icon_color: 0x006f_b9f0,
            icon_emoji_id: None,
            top_message: 42,
            read_inbox_max_id: 40,
            read_outbox_max_id: 41,
            unread_count: 2,
            unread_mentions_count: 1,
            unread_reactions_count: 0,
            unread_poll_votes_count: 0,
            from_id: Box::new(RawPeer::PeerUser { user_id: 555 }),
            notify_settings: Box::new(RawPeerNotifySettings::PeerNotifySettings {
                show_previews: None,
                silent: Some(true),
                mute_until: None,
                ios_sound: None,
                android_sound: None,
                other_sound: None,
                stories_muted: None,
                stories_hide_sender: None,
                stories_ios_sound: None,
                stories_android_sound: None,
                stories_other_sound: None,
            }),
            draft: None,
        }
    }

    #[test]
    fn forum_topic_roundtrip_keeps_raw_and_absent_icon() {
        let raw = raw_topic();
        let topic = ForumTopic::from_raw(raw.clone());
        assert_eq!(topic.id, 7);
        assert_eq!(topic.name.as_deref(), Some("General"));
        assert_eq!(topic.date, Some(1_700_000_000));
        // Kurigram stringifies a missing icon emoji into "None";
        // absent stays absent here.
        assert_eq!(topic.icon_custom_emoji_id, None);
        assert_eq!(topic.creator_id, Some(555));
        assert_eq!(topic.peer_id, Some(ZERO_CHANNEL_ID - 123));
        assert_eq!(topic.top_message_id, Some(42));
        assert_eq!(topic.is_my, Some(true));
        assert_eq!(topic.is_deleted, None);
        assert_eq!(topic.to_raw(), Some(raw));
    }

    #[test]
    fn forum_topic_deleted_and_zero_date_stay_absent() {
        let deleted = ForumTopic::from_raw(RawForumTopic::ForumTopicDeleted { id: 9 });
        assert_eq!(deleted.id, 9);
        assert_eq!(deleted.is_deleted, Some(true));
        assert_eq!(deleted.name, None);
        assert_eq!(
            deleted.to_raw(),
            Some(RawForumTopic::ForumTopicDeleted { id: 9 })
        );

        let mut raw = raw_topic();
        if let RawForumTopic::ForumTopic { date, .. } = &mut raw {
            *date = 0;
        }
        assert_eq!(ForumTopic::from_raw(raw).date, None);
    }

    #[test]
    fn hand_built_forum_topic_rebuilds_or_refuses() {
        let mut topic = ForumTopic::from_raw(raw_topic());
        topic.raw = None;
        let rebuilt = topic.to_raw().expect("typed fields rebuild");
        let reparsed = ForumTopic::from_raw(rebuilt);
        assert_eq!(reparsed.name, topic.name);
        assert_eq!(reparsed.creator_id, topic.creator_id);
        assert_eq!(reparsed.peer_id, topic.peer_id);

        topic.peer_id = None;
        assert_eq!(topic.to_raw(), None);
    }

    #[test]
    fn direct_messages_topic_roundtrip_and_non_user_peer() {
        let raw = RawSavedDialog::MonoForumDialog {
            unread_mark: true,
            nopaid_messages_exception: false,
            peer: Box::new(RawPeer::PeerUser { user_id: 777 }),
            top_message: 10,
            read_inbox_max_id: 9,
            read_outbox_max_id: 10,
            unread_count: 1,
            unread_reactions_count: 0,
            draft: None,
        };
        let topic = DirectMessagesTopic::from_raw(raw.clone()).expect("mono forum dialog");
        assert_eq!(topic.id, 777);
        assert_eq!(topic.user_id, Some(777));
        assert_eq!(topic.is_marked_as_unread, Some(true));
        assert_eq!(topic.last_message_id, Some(10));
        assert_eq!(topic.to_raw(), Some(raw));

        // A non-user peer keeps its explicit id; no user is invented.
        let channel = RawSavedDialog::MonoForumDialog {
            unread_mark: false,
            nopaid_messages_exception: true,
            peer: Box::new(RawPeer::PeerChannel { channel_id: 5 }),
            top_message: 1,
            read_inbox_max_id: 0,
            read_outbox_max_id: 0,
            unread_count: 0,
            unread_reactions_count: 0,
            draft: None,
        };
        let topic = DirectMessagesTopic::from_raw(channel).expect("mono forum dialog");
        assert_eq!(topic.id, ZERO_CHANNEL_ID - 5);
        assert_eq!(topic.user_id, None);

        let saved = RawSavedDialog::SavedDialog {
            pinned: false,
            peer: Box::new(RawPeer::PeerUser { user_id: 1 }),
            top_message: 1,
        };
        assert_eq!(DirectMessagesTopic::from_raw(saved), None);
    }

    #[test]
    fn topic_service_actions_parse_and_roundtrip() {
        let create = RawMessageAction::MessageActionTopicCreate {
            title_missing: false,
            title: "News".to_string(),
            icon_color: 123,
            icon_emoji_id: Some(999),
        };
        let created = ForumTopicCreated::from_raw(31, create.clone()).expect("topic create");
        assert_eq!(created.id, 31);
        assert_eq!(created.title.as_deref(), Some("News"));
        assert_eq!(created.custom_emoji_id.as_deref(), Some("999"));
        assert_eq!(created.to_raw(), create);

        let edit = RawMessageAction::MessageActionTopicEdit {
            title: Some("Renamed".to_string()),
            icon_emoji_id: None,
            closed: Some(true),
            hidden: None,
        };
        let edited = ForumTopicEdited::from_raw(edit.clone()).expect("topic edit");
        assert_eq!(edited.title.as_deref(), Some("Renamed"));
        assert_eq!(edited.icon_color, None);
        assert_eq!(edited.is_closed, Some(true));
        assert_eq!(edited.to_raw(), edit);
        assert!(ForumTopicClosed::from_raw(edit.clone()).is_some());
        assert!(ForumTopicReopened::from_raw(edit).is_none());

        let hidden = RawMessageAction::MessageActionTopicEdit {
            title: None,
            icon_emoji_id: None,
            closed: None,
            hidden: Some(true),
        };
        assert!(GeneralForumTopicHidden::from_raw(hidden.clone()).is_some());
        assert!(GeneralForumTopicUnhidden::from_raw(hidden).is_none());

        let reopened = RawMessageAction::MessageActionTopicEdit {
            title: None,
            icon_emoji_id: None,
            closed: Some(false),
            hidden: Some(false),
        };
        assert!(ForumTopicReopened::from_raw(reopened.clone()).is_some());
        assert!(GeneralForumTopicUnhidden::from_raw(reopened).is_some());
    }
}
