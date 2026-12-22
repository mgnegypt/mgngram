//! Giveaway, paid-media and checklist message-media types:
//! [`Giveaway`], [`GiveawayWinners`], [`PaidMediaInfo`],
//! [`PaidMediaPreview`], [`Checklist`] and [`ChecklistTask`].
//!
//! Field extraction mirrors Kurigram's `_parse` methods at `778ab4d`.
//! The whole raw media constructor is preserved in each type's `raw`
//! field, so no field the server sent is dropped in either direction.
//! Story and widget media stay declared for later batches and
//! roundtrip through `Message::raw` meanwhile.
//!
//! Declared deviations from Kurigram, all from the no-invented-values
//! rule: channel and winner references stay explicit raw ids because
//! object resolution belongs to the client layer, and the original
//! giveaway message is not fetched here because that needs a client
//! invoke Kurigram performs inside its parser.

use crate::storage::get_peer_id;
use crate::types::MessageEntity;
use crate::types::media::{Photo, StrippedThumbnail, Video};
use mgngram_tl::generated::types::{
    MessageExtendedMedia as RawExtendedMedia, MessageMedia as RawMessageMedia,
    TextWithEntities as RawTextWithEntities, TodoCompletion as RawTodoCompletion,
    TodoItem as RawTodoItem, TodoList as RawTodoList,
};

fn entities(raw: &RawTextWithEntities) -> Vec<MessageEntity> {
    match raw {
        RawTextWithEntities::TextWithEntities { entities, .. } => entities
            .iter()
            .map(|entity| MessageEntity::from_raw((**entity).clone()))
            .collect(),
    }
}

fn text_of(raw: &RawTextWithEntities) -> String {
    match raw {
        RawTextWithEntities::TextWithEntities { text, .. } => text.clone(),
    }
}

/// A giveaway, Kurigram's `Giveaway`. Channel references stay raw
/// channel ids until the client layer resolves them to chats.
#[derive(Debug, Clone, PartialEq)]
pub struct Giveaway {
    pub channel_ids: Vec<i64>,
    pub quantity: i32,
    pub months: Option<i32>,
    pub until_date: i32,
    pub description: Option<String>,
    pub only_new_subscribers: bool,
    pub only_for_countries: Option<Vec<String>>,
    pub winners_are_visible: bool,
    pub stars: Option<i64>,
    /// Whole raw media constructor as received.
    pub raw: Option<Box<RawMessageMedia>>,
}

impl Giveaway {
    #[must_use]
    pub fn from_media(raw: &RawMessageMedia) -> Option<Self> {
        let RawMessageMedia::MessageMediaGiveaway {
            only_new_subscribers,
            winners_are_visible,
            channels,
            countries_iso2,
            prize_description,
            quantity,
            months,
            stars,
            until_date,
        } = raw
        else {
            return None;
        };
        Some(Self {
            channel_ids: channels.clone(),
            quantity: *quantity,
            months: *months,
            until_date: *until_date,
            description: prize_description.clone().filter(|text| !text.is_empty()),
            only_new_subscribers: *only_new_subscribers,
            only_for_countries: countries_iso2.clone().filter(|codes| !codes.is_empty()),
            winners_are_visible: *winners_are_visible,
            stars: *stars,
            raw: Some(Box::new(raw.clone())),
        })
    }
}

/// Giveaway results with public winners, Kurigram's
/// `GiveawayWinners`. The chat and winners stay explicit ids until
/// the client layer resolves them; the original giveaway message is
/// not fetched here.
#[derive(Debug, Clone, PartialEq)]
pub struct GiveawayWinners {
    pub channel_id: i64,
    pub giveaway_message_id: i32,
    pub winners_selection_date: i32,
    /// Winners plus unclaimed, widened so extreme server counts
    /// cannot overflow (Kurigram's Python int is unbounded).
    pub quantity: i64,
    pub winner_count: i32,
    pub unclaimed_prize_count: i32,
    pub winner_ids: Vec<i64>,
    pub additional_chat_count: Option<i32>,
    pub prize_star_count: Option<i64>,
    pub premium_subscription_month_count: Option<i32>,
    pub only_new_members: bool,
    pub was_refunded: bool,
    pub prize_description: Option<String>,
    /// Whole raw media constructor as received.
    pub raw: Option<Box<RawMessageMedia>>,
}

impl GiveawayWinners {
    #[must_use]
    pub fn from_media(raw: &RawMessageMedia) -> Option<Self> {
        let RawMessageMedia::MessageMediaGiveawayResults {
            only_new_subscribers,
            refunded,
            channel_id,
            additional_peers_count,
            launch_msg_id,
            winners_count,
            unclaimed_count,
            winners,
            months,
            stars,
            prize_description,
            until_date,
        } = raw
        else {
            return None;
        };
        Some(Self {
            channel_id: *channel_id,
            giveaway_message_id: *launch_msg_id,
            winners_selection_date: *until_date,
            quantity: i64::from(*winners_count) + i64::from(*unclaimed_count),
            winner_count: *winners_count,
            unclaimed_prize_count: *unclaimed_count,
            winner_ids: winners.clone(),
            additional_chat_count: *additional_peers_count,
            prize_star_count: *stars,
            premium_subscription_month_count: *months,
            only_new_members: *only_new_subscribers,
            was_refunded: *refunded,
            prize_description: prize_description.clone(),
            raw: Some(Box::new(raw.clone())),
        })
    }
}

/// Paid media that is not available before payment, Kurigram's
/// `PaidMediaPreview`.
#[derive(Debug, Clone, PartialEq)]
pub struct PaidMediaPreview {
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub duration: Option<i32>,
    pub thumbnail: Option<StrippedThumbnail>,
}

/// One item of paid media, Kurigram's mixed `PaidMediaInfo.media`
/// list made explicit.
#[derive(Debug, Clone, PartialEq)]
pub enum PaidMediaItem {
    Photo(Photo),
    Video(Video),
    Preview(PaidMediaPreview),
}

/// Paid media attached to a message, Kurigram's `PaidMediaInfo`.
/// Extended media Kurigram cannot classify stays in `raw`.
#[derive(Debug, Clone, PartialEq)]
pub struct PaidMediaInfo {
    pub stars_amount: i64,
    pub media: Vec<PaidMediaItem>,
    /// Whole raw media constructor as received.
    pub raw: Option<Box<RawMessageMedia>>,
}

impl PaidMediaInfo {
    #[must_use]
    pub fn from_media(raw: &RawMessageMedia) -> Option<Self> {
        let RawMessageMedia::MessageMediaPaidMedia {
            stars_amount,
            extended_media,
        } = raw
        else {
            return None;
        };
        let mut media = Vec::new();
        for item in extended_media {
            match &**item {
                RawExtendedMedia::MessageExtendedMediaPreview {
                    w,
                    h,
                    thumb,
                    video_duration,
                } => media.push(PaidMediaItem::Preview(PaidMediaPreview {
                    width: *w,
                    height: *h,
                    duration: *video_duration,
                    thumbnail: thumb.as_deref().and_then(StrippedThumbnail::from_raw),
                })),
                RawExtendedMedia::MessageExtendedMedia { media: inner } => match &**inner {
                    RawMessageMedia::MessageMediaPhoto {
                        photo, ttl_seconds, ..
                    } => {
                        if let Some(photo) = photo
                            .as_deref()
                            .and_then(|photo| Photo::from_raw(photo.clone(), *ttl_seconds))
                        {
                            media.push(PaidMediaItem::Photo(photo));
                        }
                    }
                    RawMessageMedia::MessageMediaDocument {
                        document,
                        ttl_seconds,
                        ..
                    } => {
                        if let Some(video) = document.as_deref().and_then(|document| {
                            Video::from_raw(document.clone(), *ttl_seconds, None, None, None)
                        }) {
                            media.push(PaidMediaItem::Video(video));
                        }
                    }
                    _ => {}
                },
            }
        }
        Some(Self {
            stars_amount: *stars_amount,
            media,
            raw: Some(Box::new(raw.clone())),
        })
    }
}

/// One checklist task, Kurigram's `ChecklistTask`. The completing
/// peer stays an explicit high-level peer id until the client layer
/// resolves it.
#[derive(Debug, Clone, PartialEq)]
pub struct ChecklistTask {
    pub id: i32,
    pub text: String,
    pub entities: Vec<MessageEntity>,
    pub completed_by_peer_id: Option<i64>,
    pub completion_date: Option<i32>,
}

impl ChecklistTask {
    #[must_use]
    pub fn from_raw(item: &RawTodoItem, completion: Option<&RawTodoCompletion>) -> Self {
        let RawTodoItem::TodoItem { id, title } = item;
        let (completed_by_peer_id, completion_date) = match completion {
            Some(RawTodoCompletion::TodoCompletion {
                completed_by, date, ..
            }) => (Some(get_peer_id(completed_by)), Some(*date)),
            None => (None, None),
        };
        Self {
            id: *id,
            text: text_of(title),
            entities: entities(title),
            completed_by_peer_id,
            completion_date,
        }
    }
}

/// A checklist, Kurigram's `Checklist`. Completions naming a task
/// that is not in the list stay in `raw`.
#[derive(Debug, Clone, PartialEq)]
pub struct Checklist {
    pub title: String,
    pub entities: Vec<MessageEntity>,
    pub tasks: Vec<ChecklistTask>,
    pub others_can_add_tasks: bool,
    pub others_can_mark_tasks_as_done: bool,
    /// Whole raw media constructor as received.
    pub raw: Option<Box<RawMessageMedia>>,
}

impl Checklist {
    #[must_use]
    pub fn from_media(raw: &RawMessageMedia) -> Option<Self> {
        let RawMessageMedia::MessageMediaToDo { todo, completions } = raw else {
            return None;
        };
        let RawTodoList::TodoList {
            others_can_append,
            others_can_complete,
            title,
            list,
        } = &**todo;
        let tasks = list
            .iter()
            .map(|item| {
                let RawTodoItem::TodoItem { id, .. } = &**item;
                let completion = completions.as_ref().and_then(|all| {
                    all.iter().rev().find(|completion| {
                        matches!(
                            &***completion,
                            RawTodoCompletion::TodoCompletion { id: done_id, .. }
                                if done_id == id
                        )
                    })
                });
                ChecklistTask::from_raw(item, completion.map(|boxed| &**boxed))
            })
            .collect();
        Some(Self {
            title: text_of(title),
            entities: entities(title),
            tasks,
            others_can_add_tasks: *others_can_append,
            others_can_mark_tasks_as_done: *others_can_complete,
            raw: Some(Box::new(raw.clone())),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::{
        MessageEntity as RawEntity, Peer as RawPeer, Photo as RawPhoto, PhotoSize as RawPhotoSize,
    };

    fn text_with_entities(text: &str) -> RawTextWithEntities {
        RawTextWithEntities::TextWithEntities {
            text: text.to_owned(),
            entities: vec![Box::new(RawEntity::MessageEntityBold {
                offset: 0,
                length: 1,
            })],
        }
    }

    #[test]
    fn giveaway_keeps_every_field() {
        let media = RawMessageMedia::MessageMediaGiveaway {
            only_new_subscribers: true,
            winners_are_visible: true,
            channels: vec![111, 222],
            countries_iso2: Some(vec!["EG".to_owned()]),
            prize_description: Some("Prize".to_owned()),
            quantity: 10,
            months: Some(3),
            stars: Some(500),
            until_date: 1_700_000_000,
        };
        let giveaway = Giveaway::from_media(&media).expect("giveaway parses");
        assert_eq!(giveaway.channel_ids, vec![111, 222]);
        assert_eq!(giveaway.quantity, 10);
        assert_eq!(giveaway.months, Some(3));
        assert_eq!(giveaway.until_date, 1_700_000_000);
        assert_eq!(giveaway.description.as_deref(), Some("Prize"));
        assert!(giveaway.only_new_subscribers && giveaway.winners_are_visible);
        assert_eq!(giveaway.only_for_countries, Some(vec!["EG".to_owned()]));
        assert_eq!(giveaway.stars, Some(500));
        assert_eq!(giveaway.raw.as_deref(), Some(&media));
    }

    #[test]
    fn giveaway_winners_quantity_is_winners_plus_unclaimed() {
        let media = RawMessageMedia::MessageMediaGiveawayResults {
            only_new_subscribers: false,
            refunded: true,
            channel_id: 999,
            additional_peers_count: Some(2),
            launch_msg_id: 42,
            winners_count: 7,
            unclaimed_count: 3,
            winners: vec![1, 2, 3],
            months: None,
            stars: Some(1000),
            prize_description: None,
            until_date: 1_700_000_100,
        };
        let winners = GiveawayWinners::from_media(&media).expect("winners parse");
        assert_eq!(winners.channel_id, 999);
        assert_eq!(winners.giveaway_message_id, 42);
        assert_eq!(winners.quantity, 10);
        assert_eq!(winners.winner_count, 7);
        assert_eq!(winners.unclaimed_prize_count, 3);
        assert_eq!(winners.winner_ids, vec![1, 2, 3]);
        assert_eq!(winners.additional_chat_count, Some(2));
        assert_eq!(winners.prize_star_count, Some(1000));
        assert!(winners.was_refunded);
        assert_eq!(winners.raw.as_deref(), Some(&media));
    }

    #[test]
    fn paid_media_preview_keeps_dimensions_and_thumbnail() {
        let media = RawMessageMedia::MessageMediaPaidMedia {
            stars_amount: 50,
            extended_media: vec![
                Box::new(RawExtendedMedia::MessageExtendedMediaPreview {
                    w: Some(720),
                    h: Some(1280),
                    thumb: Some(Box::new(RawPhotoSize::PhotoStrippedSize {
                        r#type: "i".to_owned(),
                        bytes: vec![1, 2, 3],
                    })),
                    video_duration: Some(15),
                }),
                Box::new(RawExtendedMedia::MessageExtendedMedia {
                    media: Box::new(RawMessageMedia::MessageMediaPhoto {
                        spoiler: false,
                        live_photo: false,
                        photo: Some(Box::new(RawPhoto::PhotoEmpty { id: 1 })),
                        ttl_seconds: None,
                        video: None,
                    }),
                }),
            ],
        };
        let paid = PaidMediaInfo::from_media(&media).expect("paid media parses");
        assert_eq!(paid.stars_amount, 50);
        assert_eq!(paid.media.len(), 1);
        let PaidMediaItem::Preview(preview) = &paid.media[0] else {
            panic!("first item is a preview");
        };
        assert_eq!(preview.width, Some(720));
        assert_eq!(preview.height, Some(1280));
        assert_eq!(preview.duration, Some(15));
        assert_eq!(
            preview.thumbnail.as_ref().map(|thumb| thumb.data.clone()),
            Some(vec![1, 2, 3])
        );
        assert_eq!(paid.raw.as_deref(), Some(&media));
    }

    #[test]
    fn checklist_keeps_tasks_and_completions() {
        let media = RawMessageMedia::MessageMediaToDo {
            todo: Box::new(RawTodoList::TodoList {
                others_can_append: true,
                others_can_complete: false,
                title: Box::new(text_with_entities("List")),
                list: vec![
                    Box::new(RawTodoItem::TodoItem {
                        id: 1,
                        title: Box::new(text_with_entities("First")),
                    }),
                    Box::new(RawTodoItem::TodoItem {
                        id: 2,
                        title: Box::new(text_with_entities("Second")),
                    }),
                ],
            }),
            completions: Some(vec![Box::new(RawTodoCompletion::TodoCompletion {
                id: 2,
                completed_by: Box::new(RawPeer::PeerUser { user_id: 777 }),
                date: 1_700_000_200,
            })]),
        };
        let checklist = Checklist::from_media(&media).expect("checklist parses");
        assert_eq!(checklist.title, "List");
        assert_eq!(checklist.entities.len(), 1);
        assert!(checklist.others_can_add_tasks);
        assert!(!checklist.others_can_mark_tasks_as_done);
        assert_eq!(checklist.tasks.len(), 2);
        assert_eq!(checklist.tasks[0].completed_by_peer_id, None);
        assert_eq!(checklist.tasks[1].text, "Second");
        assert_eq!(checklist.tasks[1].completed_by_peer_id, Some(777));
        assert_eq!(checklist.tasks[1].completion_date, Some(1_700_000_200));
        assert_eq!(checklist.raw.as_deref(), Some(&media));
    }

    #[test]
    fn giveaway_winners_quantity_does_not_overflow() {
        let media = RawMessageMedia::MessageMediaGiveawayResults {
            only_new_subscribers: false,
            refunded: false,
            channel_id: 999,
            additional_peers_count: None,
            launch_msg_id: 42,
            winners_count: i32::MAX,
            unclaimed_count: 1,
            winners: vec![],
            months: None,
            stars: None,
            prize_description: None,
            until_date: 1_700_000_100,
        };
        let winners = GiveawayWinners::from_media(&media).expect("winners parse");
        assert_eq!(winners.quantity, i64::from(i32::MAX) + 1);
    }

    #[test]
    fn checklist_duplicate_completion_last_wins_like_kurigram() {
        let media = RawMessageMedia::MessageMediaToDo {
            todo: Box::new(RawTodoList::TodoList {
                others_can_append: false,
                others_can_complete: false,
                title: Box::new(text_with_entities("List")),
                list: vec![Box::new(RawTodoItem::TodoItem {
                    id: 1,
                    title: Box::new(text_with_entities("First")),
                })],
            }),
            completions: Some(vec![
                Box::new(RawTodoCompletion::TodoCompletion {
                    id: 1,
                    completed_by: Box::new(RawPeer::PeerUser { user_id: 111 }),
                    date: 1_700_000_200,
                }),
                Box::new(RawTodoCompletion::TodoCompletion {
                    id: 1,
                    completed_by: Box::new(RawPeer::PeerUser { user_id: 222 }),
                    date: 1_700_000_300,
                }),
            ]),
        };
        let checklist = Checklist::from_media(&media).expect("checklist parses");
        assert_eq!(checklist.tasks[0].completed_by_peer_id, Some(222));
        assert_eq!(checklist.tasks[0].completion_date, Some(1_700_000_300));
    }
}
