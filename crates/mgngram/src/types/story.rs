//! The [`Story`] type, Kurigram's `Story`.
//!
//! Field extraction mirrors Kurigram's `Story._parse` at `778ab4d`
//! without its client invokes: a skipped or min story is never
//! fetched here, peer references stay explicit high-level ids until
//! the client layer resolves them, and the whole raw constructor is
//! preserved in [`Story::raw`] so no field is dropped in either
//! direction. Media areas stay in `raw` until their own batch.

use crate::enums::{MessageMediaType, StoriesPrivacyRules};
use crate::storage::get_peer_id;
use crate::types::MessageEntity;
use crate::types::interaction::Reaction;
use crate::types::media::{Photo, Video};
use mgngram_tl::generated::types::{
    MessageMedia as RawMessageMedia, PrivacyRule as RawPrivacyRule, StoryFwdHeader as RawFwdHeader,
    StoryItem as RawStoryItem, StoryViews as RawStoryViews,
};

/// A story, Kurigram's `Story`. Sender and forward peers stay
/// explicit high-level ids until the client layer resolves them.
#[derive(Debug, Clone, Default, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // Kurigram story flags, kept explicit.
pub struct Story {
    pub id: i32,
    /// High-level id of the peer the story belongs to, when known
    /// (from `MessageMediaStory` or the caller-supplied peer).
    pub peer_id: Option<i64>,
    pub via_mention: bool,
    pub from_id: Option<i64>,
    pub date: Option<i32>,
    pub expire_date: Option<i32>,
    pub forward_from_id: Option<i64>,
    pub forward_sender_name: Option<String>,
    pub forward_from_story_id: Option<i32>,
    pub forward_modified: bool,
    pub media_type: Option<MessageMediaType>,
    pub has_protected_content: bool,
    pub photo: Option<Photo>,
    pub video: Option<Video>,
    pub edited: bool,
    pub pinned: bool,
    pub public: bool,
    pub close_friends: bool,
    pub contacts: bool,
    pub selected_contacts: bool,
    pub caption: Option<String>,
    pub caption_entities: Vec<MessageEntity>,
    pub views: Option<i32>,
    pub forwards: Option<i32>,
    pub outgoing: bool,
    pub privacy: Option<StoriesPrivacyRules>,
    pub allowed_user_ids: Vec<i64>,
    pub allowed_chat_ids: Vec<i64>,
    pub disallowed_user_ids: Vec<i64>,
    pub disallowed_chat_ids: Vec<i64>,
    pub reactions: Vec<Reaction>,
    pub reactions_count: Option<i32>,
    pub recent_viewer_ids: Vec<i64>,
    pub has_viewers: bool,
    pub sent_reaction: Option<Reaction>,
    pub skipped: bool,
    pub deleted: bool,
    pub live: bool,
    pub min: bool,
    pub album_ids: Vec<i32>,
    /// Whole raw constructor as received, Kurigram's `story.raw`.
    pub raw: Option<Box<RawStoryItem>>,
}

impl Story {
    /// Parse a raw story item. No fetch is performed for skipped or
    /// min stories; they parse as themselves, explicitly.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One pass over every story field, kept exhaustive.
    pub fn from_raw(raw: &RawStoryItem, peer_id: Option<i64>) -> Self {
        let mut story = Self {
            peer_id,
            raw: Some(Box::new(raw.clone())),
            ..Self::default()
        };
        match raw {
            RawStoryItem::StoryItemDeleted { id } => {
                story.id = *id;
                story.deleted = true;
            }
            RawStoryItem::StoryItemSkipped {
                close_friends,
                live,
                id,
                date,
                expire_date,
            } => {
                story.id = *id;
                story.date = Some(*date);
                story.expire_date = Some(*expire_date);
                story.close_friends = *close_friends;
                story.live = *live;
                story.skipped = true;
            }
            RawStoryItem::StoryItem {
                pinned,
                public,
                close_friends,
                min,
                noforwards,
                edited,
                contacts,
                selected_contacts,
                out,
                id,
                date,
                from_id,
                fwd_from,
                expire_date,
                caption,
                entities,
                media,
                media_areas: _,
                privacy,
                views,
                sent_reaction,
                albums,
                music: _,
            } => {
                story.id = *id;
                story.date = Some(*date);
                story.expire_date = Some(*expire_date);
                story.from_id = from_id.as_deref().map(get_peer_id);
                story.pinned = *pinned;
                story.public = *public;
                story.close_friends = *close_friends;
                story.min = *min;
                story.has_protected_content = *noforwards;
                story.edited = *edited;
                story.contacts = *contacts;
                story.selected_contacts = *selected_contacts;
                story.outgoing = *out;
                story.caption.clone_from(caption);
                story.caption_entities = entities.as_ref().map_or_else(Vec::new, |all| {
                    all.iter()
                        .map(|entity| MessageEntity::from_raw((**entity).clone()))
                        .collect()
                });
                story.album_ids = albums.clone().unwrap_or_default();
                story.sent_reaction = sent_reaction.as_deref().and_then(Reaction::from_raw);
                if let Some(fwd) = fwd_from.as_deref() {
                    let RawFwdHeader::StoryFwdHeader {
                        modified,
                        from,
                        from_name,
                        story_id,
                    } = fwd;
                    story.forward_modified = *modified;
                    story.forward_from_id = from.as_deref().map(get_peer_id);
                    story.forward_sender_name.clone_from(from_name);
                    story.forward_from_story_id = *story_id;
                }
                if let Some(views) = views.as_deref() {
                    let RawStoryViews::StoryViews {
                        has_viewers,
                        views_count,
                        forwards_count,
                        reactions,
                        reactions_count,
                        recent_viewers,
                    } = views;
                    story.has_viewers = *has_viewers;
                    story.views = Some(*views_count);
                    story.forwards = *forwards_count;
                    story.reactions_count = *reactions_count;
                    story.recent_viewer_ids = recent_viewers.clone().unwrap_or_default();
                    story.reactions = reactions.as_ref().map_or_else(Vec::new, |all| {
                        all.iter()
                            .filter_map(|count| Reaction::from_count(count).ok())
                            .collect()
                    });
                }
                for rule in privacy.as_deref().unwrap_or_default() {
                    match &**rule {
                        RawPrivacyRule::PrivacyValueAllowAll => {
                            story.privacy = Some(StoriesPrivacyRules::Public);
                        }
                        RawPrivacyRule::PrivacyValueAllowContacts => {
                            story.privacy = Some(StoriesPrivacyRules::Contacts);
                        }
                        RawPrivacyRule::PrivacyValueAllowCloseFriends => {
                            story.privacy = Some(StoriesPrivacyRules::CloseFriends);
                        }
                        RawPrivacyRule::PrivacyValueDisallowAll => {
                            story.privacy = Some(StoriesPrivacyRules::SelectedUsers);
                        }
                        RawPrivacyRule::PrivacyValueAllowUsers { users } => {
                            story.allowed_user_ids.clone_from(users);
                        }
                        RawPrivacyRule::PrivacyValueAllowChatParticipants { chats } => {
                            story.allowed_chat_ids.clone_from(chats);
                        }
                        RawPrivacyRule::PrivacyValueDisallowUsers { users } => {
                            story.disallowed_user_ids.clone_from(users);
                        }
                        RawPrivacyRule::PrivacyValueDisallowChatParticipants { chats } => {
                            story.disallowed_chat_ids.clone_from(chats);
                        }
                        _ => {}
                    }
                }
                match &**media {
                    RawMessageMedia::MessageMediaPhoto {
                        photo, ttl_seconds, ..
                    } => {
                        story.media_type = Some(MessageMediaType::Photo);
                        story.photo = photo
                            .as_deref()
                            .and_then(|photo| Photo::from_raw(photo.clone(), *ttl_seconds));
                    }
                    RawMessageMedia::MessageMediaDocument {
                        document,
                        ttl_seconds,
                        alt_documents,
                        ..
                    } => {
                        story.media_type = Some(MessageMediaType::Video);
                        story.video = document.as_deref().and_then(|document| {
                            Video::from_raw(
                                document.clone(),
                                *ttl_seconds,
                                None,
                                None,
                                alt_documents
                                    .as_ref()
                                    .map(|docs| docs.iter().map(|doc| (**doc).clone()).collect()),
                            )
                        });
                    }
                    _ => {
                        story.media_type = Some(MessageMediaType::Unsupported);
                    }
                }
            }
        }
        story
    }

    /// Parse the story carried by `MessageMediaStory`. When the
    /// embedded story is absent, only the id and peer are known;
    /// nothing is fetched and nothing is invented.
    #[must_use]
    pub fn from_media(raw: &RawMessageMedia) -> Option<Self> {
        let RawMessageMedia::MessageMediaStory {
            via_mention,
            peer,
            id,
            story,
        } = raw
        else {
            return None;
        };
        let peer_id = Some(get_peer_id(peer));
        let mut parsed = match story.as_deref() {
            Some(inner) => Self::from_raw(inner, peer_id),
            None => Self {
                id: *id,
                peer_id,
                ..Self::default()
            },
        };
        parsed.via_mention = *via_mention;
        Some(parsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::{
        Document as RawDocument, MessageEntity as RawEntity, Peer as RawPeer, Photo as RawPhoto,
        Reaction as RawReaction, ReactionCount as RawReactionCount,
    };

    fn full_story() -> RawStoryItem {
        RawStoryItem::StoryItem {
            pinned: true,
            public: true,
            close_friends: false,
            min: false,
            noforwards: true,
            edited: true,
            contacts: false,
            selected_contacts: true,
            out: true,
            id: 42,
            date: 1_700_000_000,
            from_id: Some(Box::new(RawPeer::PeerUser { user_id: 777 })),
            fwd_from: Some(Box::new(RawFwdHeader::StoryFwdHeader {
                modified: true,
                from: Some(Box::new(RawPeer::PeerChannel { channel_id: 555 })),
                from_name: Some("Hidden".to_owned()),
                story_id: Some(9),
            })),
            expire_date: 1_700_086_400,
            caption: Some("Caption".to_owned()),
            entities: Some(vec![Box::new(RawEntity::MessageEntityBold {
                offset: 0,
                length: 1,
            })]),
            media: Box::new(RawMessageMedia::MessageMediaPhoto {
                spoiler: false,
                live_photo: false,
                photo: Some(Box::new(RawPhoto::PhotoEmpty { id: 1 })),
                ttl_seconds: None,
                video: None,
            }),
            media_areas: None,
            privacy: Some(vec![
                Box::new(RawPrivacyRule::PrivacyValueDisallowAll),
                Box::new(RawPrivacyRule::PrivacyValueAllowUsers {
                    users: vec![111, 222],
                }),
                Box::new(RawPrivacyRule::PrivacyValueDisallowUsers { users: vec![333] }),
            ]),
            views: Some(Box::new(RawStoryViews::StoryViews {
                has_viewers: true,
                views_count: 100,
                forwards_count: Some(5),
                reactions: Some(vec![Box::new(RawReactionCount::ReactionCount {
                    chosen_order: None,
                    reaction: Box::new(RawReaction::ReactionEmoji {
                        emoticon: "x".to_owned(),
                    }),
                    count: 3,
                })]),
                reactions_count: Some(3),
                recent_viewers: Some(vec![111]),
            })),
            sent_reaction: Some(Box::new(RawReaction::ReactionPaid)),
            albums: Some(vec![1, 2]),
            music: None::<Box<RawDocument>>,
        }
    }

    #[test]
    fn story_keeps_every_field() {
        let raw = full_story();
        let story = Story::from_raw(&raw, Some(777));
        assert_eq!(story.id, 42);
        assert_eq!(story.peer_id, Some(777));
        assert_eq!(story.from_id, Some(777));
        assert_eq!(story.date, Some(1_700_000_000));
        assert_eq!(story.expire_date, Some(1_700_086_400));
        assert_eq!(story.forward_from_id, Some(-1_000_000_000_555));
        assert_eq!(story.forward_sender_name.as_deref(), Some("Hidden"));
        assert_eq!(story.forward_from_story_id, Some(9));
        assert!(story.forward_modified);
        assert_eq!(story.media_type, Some(MessageMediaType::Photo));
        assert!(story.has_protected_content && story.edited && story.pinned && story.public);
        assert!(story.selected_contacts && story.outgoing);
        assert_eq!(story.caption.as_deref(), Some("Caption"));
        assert_eq!(story.caption_entities.len(), 1);
        assert_eq!(story.views, Some(100));
        assert_eq!(story.forwards, Some(5));
        assert_eq!(story.privacy, Some(StoriesPrivacyRules::SelectedUsers));
        assert_eq!(story.allowed_user_ids, vec![111, 222]);
        assert_eq!(story.disallowed_user_ids, vec![333]);
        assert_eq!(story.reactions.len(), 1);
        assert_eq!(story.reactions[0].count, Some(3));
        assert_eq!(story.reactions_count, Some(3));
        assert_eq!(story.recent_viewer_ids, vec![111]);
        assert!(story.has_viewers);
        assert_eq!(
            story.sent_reaction.as_ref().and_then(|r| r.is_paid),
            Some(true)
        );
        assert_eq!(story.album_ids, vec![1, 2]);
        assert_eq!(story.raw.as_deref(), Some(&raw));
    }

    #[test]
    fn deleted_and_skipped_stories_parse_as_themselves() {
        let deleted = Story::from_raw(&RawStoryItem::StoryItemDeleted { id: 7 }, Some(1));
        assert_eq!(deleted.id, 7);
        assert!(deleted.deleted);
        assert_eq!(deleted.date, None);

        let skipped = Story::from_raw(
            &RawStoryItem::StoryItemSkipped {
                close_friends: true,
                live: true,
                id: 8,
                date: 10,
                expire_date: 20,
            },
            Some(1),
        );
        assert_eq!(skipped.id, 8);
        assert!(skipped.skipped && skipped.close_friends && skipped.live);
        assert_eq!(skipped.expire_date, Some(20));
    }

    #[test]
    fn media_story_without_embedded_story_invents_nothing() {
        let media = RawMessageMedia::MessageMediaStory {
            via_mention: false,
            peer: Box::new(RawPeer::PeerUser { user_id: 777 }),
            id: 42,
            story: None,
        };
        let story = Story::from_media(&media).expect("story media parses");
        assert_eq!(story.id, 42);
        assert_eq!(story.peer_id, Some(777));
        assert_eq!(story.date, None);
        assert_eq!(story.media_type, None);
        assert_eq!(story.raw, None);
    }
}
