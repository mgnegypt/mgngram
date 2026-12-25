//! Giveaway, paid-media and checklist message-media types:
//! [`Giveaway`], [`GiveawayWinners`], [`PaidMediaInfo`],
//! [`PaidMediaPreview`], [`Checklist`] and [`ChecklistTask`].
//!
//! Field extraction mirrors Kurigram's `_parse` methods at `778ab4d`.
//! The whole raw media constructor is preserved in each type's `raw`
//! field, so no field the server sent is dropped in either direction.
//! Batch 17 adds the story/media types beside `Story`:
//! [`AreaPosition`], [`MediaArea`], [`LivePhoto`], [`StoryView`],
//! [`StoriesStealthMode`], [`AnimatedChatPhoto`] and
//! [`ChatPhotoSticker`].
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

// ---------------------------------------------------------------------
// Batch 17: story/media types Kurigram carries beside `Story`:
// [`AreaPosition`], [`MediaArea`], [`LivePhoto`], [`StoryView`],
// [`StoriesStealthMode`], [`AnimatedChatPhoto`] and
// [`ChatPhotoSticker`]. Object resolution Kurigram performs inside
// its parsers (the post message, the upgraded gift, the sticker set
// name) belongs to the client layer; the explicit ids and slug it
// starts from are exposed instead, and the whole raw constructor is
// preserved in each type's `raw` field.
// ---------------------------------------------------------------------

use crate::enums::{ChatPhotoStickerType, MediaAreaType};
use crate::file_id::{FileId, FileType, FileUniqueId, FileUniqueType};
use crate::types::interaction::Reaction;
use crate::types::media::Animation;
use crate::types::media_extra::{Location, Venue};
use crate::types::user::User;
use mgngram_tl::generated::types::{
    Document as RawDocument, DocumentAttribute as RawDocumentAttribute,
    InputStickerSet as RawInputStickerSet, MediaArea as RawMediaArea,
    MediaAreaCoordinates as RawMediaAreaCoordinates, Peer as RawPeer, Photo as RawPhoto,
    StoriesStealthMode as RawStoriesStealthMode, StoryView as RawStoryView, User as RawUser,
    VideoSize as RawVideoSize,
};

/// Position of a rectangle area on story media, Kurigram's
/// `AreaPosition`. Percentages are of the media width/height.
#[derive(Debug, Clone, PartialEq)]
pub struct AreaPosition {
    pub x_percentage: f64,
    pub y_percentage: f64,
    pub width_percentage: f64,
    pub height_percentage: f64,
    pub rotation_angle: f64,
    /// Kurigram's `radius or 0.0`: an absent radius reads as zero.
    pub corner_radius_percentage: f64,
    /// Whole raw coordinates as received.
    pub raw: Option<Box<RawMediaAreaCoordinates>>,
}

impl AreaPosition {
    #[must_use]
    pub fn from_coordinates(raw: &RawMediaAreaCoordinates) -> Self {
        let RawMediaAreaCoordinates::MediaAreaCoordinates {
            x,
            y,
            w,
            h,
            rotation,
            radius,
        } = raw;
        Self {
            x_percentage: *x,
            y_percentage: *y,
            width_percentage: *w,
            height_percentage: *h,
            rotation_angle: *rotation,
            corner_radius_percentage: radius.unwrap_or(0.0),
            raw: Some(Box::new(raw.clone())),
        }
    }

    /// Back to raw coordinates: the preserved constructor when
    /// present, else a rebuild where a zero corner radius is the
    /// absent radius Kurigram parsed it from.
    #[must_use]
    pub fn to_coordinates(&self) -> RawMediaAreaCoordinates {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawMediaAreaCoordinates::MediaAreaCoordinates {
            x: self.x_percentage,
            y: self.y_percentage,
            w: self.width_percentage,
            h: self.height_percentage,
            rotation: self.rotation_angle,
            radius: (self.corner_radius_percentage != 0.0).then_some(self.corner_radius_percentage),
        }
    }
}

/// A media area added to a story, Kurigram's `MediaArea`. The post
/// message and the upgraded gift Kurigram fetches inside its parser
/// stay explicit `sender_chat_id`/`message_id` and `gift_slug`
/// until the client layer resolves them.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // Kurigram reaction flags, kept explicit.
pub struct MediaArea {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub rotation: f64,
    pub area_type: MediaAreaType,
    pub radius: Option<f64>,
    /// Marked channel id, as Kurigram's `sender_chat.id`. Post only.
    pub sender_chat_id: Option<i64>,
    pub message_id: Option<i32>,
    pub location: Option<Location>,
    pub reaction: Option<Reaction>,
    pub is_dark: Option<bool>,
    pub is_flipped: Option<bool>,
    pub url: Option<String>,
    pub venue: Option<Venue>,
    pub emoji: Option<String>,
    pub temperature: Option<f64>,
    pub color: Option<i32>,
    /// Slug of the star gift, Kurigram's `gift.name`. Gift only.
    pub gift_slug: Option<String>,
    /// Whole raw constructor as received, provider included.
    pub raw: Option<Box<RawMediaArea>>,
}

impl MediaArea {
    #[must_use]
    #[allow(clippy::too_many_lines)] // One pass over every area kind, kept exhaustive.
    pub fn from_raw(raw: &RawMediaArea) -> Self {
        let coordinates = match raw {
            RawMediaArea::MediaAreaVenue { coordinates, .. }
            | RawMediaArea::MediaAreaGeoPoint { coordinates, .. }
            | RawMediaArea::MediaAreaSuggestedReaction { coordinates, .. }
            | RawMediaArea::MediaAreaChannelPost { coordinates, .. }
            | RawMediaArea::MediaAreaUrl { coordinates, .. }
            | RawMediaArea::MediaAreaWeather { coordinates, .. }
            | RawMediaArea::MediaAreaStarGift { coordinates, .. }
            | RawMediaArea::InputMediaAreaVenue { coordinates, .. }
            | RawMediaArea::InputMediaAreaChannelPost { coordinates, .. } => coordinates,
        };
        let RawMediaAreaCoordinates::MediaAreaCoordinates {
            x,
            y,
            w,
            h,
            rotation,
            radius,
        } = &**coordinates;
        let mut area = Self {
            x: *x,
            y: *y,
            width: *w,
            height: *h,
            rotation: *rotation,
            area_type: MediaAreaType::Post,
            radius: *radius,
            sender_chat_id: None,
            message_id: None,
            location: None,
            reaction: None,
            is_dark: None,
            is_flipped: None,
            url: None,
            venue: None,
            emoji: None,
            temperature: None,
            color: None,
            gift_slug: None,
            raw: Some(Box::new(raw.clone())),
        };
        match raw {
            RawMediaArea::MediaAreaChannelPost {
                channel_id, msg_id, ..
            } => {
                area.area_type = MediaAreaType::Post;
                area.sender_chat_id = Some(get_peer_id(&RawPeer::PeerChannel {
                    channel_id: *channel_id,
                }));
                area.message_id = Some(*msg_id);
            }
            RawMediaArea::MediaAreaGeoPoint { geo, .. } => {
                area.area_type = MediaAreaType::Location;
                area.location = Location::from_geo(geo);
            }
            RawMediaArea::MediaAreaSuggestedReaction {
                dark,
                flipped,
                reaction,
                ..
            } => {
                area.area_type = MediaAreaType::Reaction;
                area.reaction = Reaction::from_raw(reaction);
                area.is_dark = dark.then_some(true);
                area.is_flipped = flipped.then_some(true);
            }
            RawMediaArea::MediaAreaUrl { url, .. } => {
                area.area_type = MediaAreaType::Url;
                area.url = Some(url.clone());
            }
            RawMediaArea::MediaAreaVenue {
                geo,
                title,
                address,
                venue_id,
                venue_type,
                ..
            } => {
                area.area_type = MediaAreaType::Venue;
                area.venue = Some(Venue {
                    location: Location::from_geo(geo),
                    title: title.clone(),
                    address: address.clone(),
                    foursquare_id: (!venue_id.is_empty()).then(|| venue_id.clone()),
                    foursquare_type: (!venue_type.is_empty()).then(|| venue_type.clone()),
                    raw: None,
                });
            }
            RawMediaArea::MediaAreaWeather {
                emoji,
                temperature_c,
                color,
                ..
            } => {
                area.area_type = MediaAreaType::Weather;
                area.emoji = Some(emoji.clone());
                area.temperature = Some(*temperature_c);
                area.color = Some(*color);
            }
            RawMediaArea::MediaAreaStarGift { slug, .. } => {
                area.area_type = MediaAreaType::Gift;
                area.gift_slug = Some(slug.clone());
            }
            // Input constructors Kurigram's parser never receives;
            // their query/channel payload stays whole in `raw`.
            RawMediaArea::InputMediaAreaVenue { .. } => {
                area.area_type = MediaAreaType::Venue;
            }
            RawMediaArea::InputMediaAreaChannelPost {
                channel, msg_id, ..
            } => {
                area.area_type = MediaAreaType::Post;
                area.message_id = Some(*msg_id);
                if let mgngram_tl::generated::types::InputChannel::InputChannel {
                    channel_id, ..
                } = &**channel
                {
                    area.sender_chat_id = Some(get_peer_id(&RawPeer::PeerChannel {
                        channel_id: *channel_id,
                    }));
                }
            }
        }
        area
    }

    /// Back to raw: the preserved constructor when present, else a
    /// rebuild mirroring Kurigram's `write`. A post area rebuilds
    /// to `InputMediaAreaChannelPost` in Kurigram, which needs peer
    /// resolution, and a venue area has no Kurigram write branch;
    /// both yield `None` here without the preserved raw, as does a
    /// location whose geo point carries no preserved access hash.
    ///
    /// # Errors
    /// Returns an error when the reaction's custom emoji id is not
    /// numeric.
    pub fn to_raw(&self) -> Result<Option<RawMediaArea>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        let coordinates = Box::new(RawMediaAreaCoordinates::MediaAreaCoordinates {
            x: self.x,
            y: self.y,
            w: self.width,
            h: self.height,
            rotation: self.rotation,
            radius: self.radius,
        });
        Ok(match self.area_type {
            MediaAreaType::Post | MediaAreaType::Venue => None,
            MediaAreaType::Location => self
                .location
                .as_ref()
                .and_then(|location| location.raw.clone())
                .map(|geo| RawMediaArea::MediaAreaGeoPoint {
                    coordinates,
                    geo,
                    address: None,
                }),
            MediaAreaType::Reaction => match &self.reaction {
                Some(reaction) => Some(RawMediaArea::MediaAreaSuggestedReaction {
                    dark: self.is_dark.unwrap_or_default(),
                    flipped: self.is_flipped.unwrap_or_default(),
                    coordinates,
                    reaction: Box::new(reaction.to_raw()?),
                }),
                None => None,
            },
            MediaAreaType::Url => self
                .url
                .clone()
                .map(|url| RawMediaArea::MediaAreaUrl { coordinates, url }),
            MediaAreaType::Weather => match (&self.emoji, self.temperature, self.color) {
                (Some(emoji), Some(temperature_c), Some(color)) => {
                    Some(RawMediaArea::MediaAreaWeather {
                        coordinates,
                        emoji: emoji.clone(),
                        temperature_c,
                        color,
                    })
                }
                _ => None,
            },
            MediaAreaType::Gift => self
                .gift_slug
                .clone()
                .map(|slug| RawMediaArea::MediaAreaStarGift { coordinates, slug }),
        })
    }
}

/// A live photo, Kurigram's `LivePhoto`: the video document behind
/// a live-photo media constructor.
#[derive(Debug, Clone, PartialEq)]
pub struct LivePhoto {
    pub file_id: String,
    pub file_unique_id: String,
    pub width: i32,
    pub height: i32,
    pub duration: f64,
    pub mime_type: Option<String>,
    pub file_size: Option<i64>,
    /// Whole raw document as received.
    pub raw: Option<Box<RawDocument>>,
}

impl LivePhoto {
    /// Kurigram's `LivePhoto._parse`. A document without video
    /// attributes yields `None`; Kurigram's caller only passes
    /// documents that carry them.
    #[must_use]
    pub fn from_raw(raw: RawDocument) -> Option<Self> {
        let RawDocument::Document {
            id,
            access_hash,
            file_reference,
            mime_type,
            size,
            dc_id,
            attributes,
            ..
        } = &raw
        else {
            return None;
        };
        let (width, height, duration) =
            attributes.iter().find_map(|attribute| match &**attribute {
                RawDocumentAttribute::DocumentAttributeVideo { duration, w, h, .. } => {
                    Some((*w, *h, *duration))
                }
                _ => None,
            })?;
        let mut file_id = FileId::new(FileType::Video, *dc_id);
        file_id.media_id = Some(*id);
        file_id.access_hash = Some(*access_hash);
        file_id.file_reference.clone_from(file_reference);
        let mut unique = FileUniqueId::new(FileUniqueType::Document);
        unique.media_id = Some(*id);
        Some(Self {
            file_id: file_id.encode().ok()?,
            file_unique_id: unique.encode().ok()?,
            width,
            height,
            duration,
            mime_type: Some(mime_type.clone()),
            file_size: Some(*size),
            raw: Some(Box::new(raw)),
        })
    }

    /// Back to raw: the preserved document. A live photo built by
    /// hand has no document to rebuild from its exposed fields
    /// alone, so it yields `None`, declared rather than invented.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawDocument> {
        self.raw.as_deref().cloned()
    }
}

/// A story view, Kurigram's `StoryView`. The public-forward and
/// public-repost constructors Kurigram's parser does not name keep
/// their whole payload in `raw`, with the fields they carry
/// exposed and the rest absent.
#[derive(Debug, Clone, PartialEq)]
pub struct StoryView {
    /// Viewer, resolved from the caller's user list when present.
    pub from_user: Option<User>,
    /// Raw viewer id, explicit when unresolved. Forward/repost only
    /// carry a peer, exposed in `peer_id` instead.
    pub from_user_id: Option<i64>,
    /// Unix timestamp, as Kurigram's datetime surface is not built
    /// yet. Absent on forward/repost views, which carry no date.
    pub date: Option<i32>,
    pub is_blocked: Option<bool>,
    pub is_blocked_my_stories_from: Option<bool>,
    pub reaction: Option<Reaction>,
    /// Marked peer id of a public repost, when present.
    pub peer_id: Option<i64>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawStoryView>>,
}

impl StoryView {
    /// Kurigram's `StoryView._parse`, with the user list the caller
    /// received beside the views.
    #[must_use]
    pub fn from_raw(raw: &RawStoryView, users: &[RawUser]) -> Self {
        let mut view = Self {
            from_user: None,
            from_user_id: None,
            date: None,
            is_blocked: None,
            is_blocked_my_stories_from: None,
            reaction: None,
            peer_id: None,
            raw: Some(Box::new(raw.clone())),
        };
        match raw {
            RawStoryView::StoryView {
                blocked,
                blocked_my_stories_from,
                user_id,
                date,
                reaction,
            } => {
                view.from_user_id = Some(*user_id);
                view.from_user = users
                    .iter()
                    .find(|user| matches!(user, RawUser::User { id, .. } if id == user_id))
                    .and_then(|user| User::from_raw(user.clone()));
                view.date = (*date != 0).then_some(*date);
                view.is_blocked = blocked.then_some(true);
                view.is_blocked_my_stories_from = blocked_my_stories_from.then_some(true);
                view.reaction = reaction.as_deref().and_then(Reaction::from_raw);
            }
            RawStoryView::StoryViewPublicForward {
                blocked,
                blocked_my_stories_from,
                ..
            }
            | RawStoryView::StoryViewPublicRepost {
                blocked,
                blocked_my_stories_from,
                ..
            } => {
                view.is_blocked = blocked.then_some(true);
                view.is_blocked_my_stories_from = blocked_my_stories_from.then_some(true);
                if let RawStoryView::StoryViewPublicRepost { peer_id, .. } = raw {
                    view.peer_id = Some(get_peer_id(peer_id));
                }
            }
        }
        view
    }

    /// Back to raw: the preserved constructor when present, else a
    /// rebuild of the plain view from its exposed fields. A
    /// forward/repost view without its raw yields `None`; its
    /// message or story is not rebuilt from nothing.
    ///
    /// # Errors
    /// Returns an error when the reaction's custom emoji id is not
    /// numeric.
    pub fn to_raw(&self) -> Result<Option<RawStoryView>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        let (Some(user_id), Some(date)) = (self.from_user_id, self.date) else {
            return Ok(None);
        };
        Ok(Some(RawStoryView::StoryView {
            blocked: self.is_blocked.unwrap_or_default(),
            blocked_my_stories_from: self.is_blocked_my_stories_from.unwrap_or_default(),
            user_id,
            date,
            reaction: match &self.reaction {
                Some(reaction) => Some(Box::new(reaction.to_raw()?)),
                None => None,
            },
        }))
    }
}

/// Stories stealth mode session, Kurigram's `StoriesStealthMode`.
/// Dates are Unix timestamps; a zero or absent date stays absent,
/// as Kurigram's `timestamp_to_datetime` yields `None` there.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StoriesStealthMode {
    pub active_until_date: Option<i32>,
    pub cooldown_until_date: Option<i32>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawStoriesStealthMode>>,
}

impl StoriesStealthMode {
    #[must_use]
    pub fn from_raw(raw: &RawStoriesStealthMode) -> Self {
        let RawStoriesStealthMode::StoriesStealthMode {
            active_until_date,
            cooldown_until_date,
        } = raw;
        Self {
            active_until_date: active_until_date.filter(|date| *date != 0),
            cooldown_until_date: cooldown_until_date.filter(|date| *date != 0),
            raw: Some(Box::new(raw.clone())),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawStoriesStealthMode {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawStoriesStealthMode::StoriesStealthMode {
            active_until_date: self.active_until_date,
            cooldown_until_date: self.cooldown_until_date,
        }
    }
}

/// Animated variant of a chat photo, Kurigram's
/// `AnimatedChatPhoto`. Kurigram invents a timestamped file name
/// for the animation; none is invented here, so `file_name` stays
/// absent unless the caller sets one.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimatedChatPhoto {
    /// Animation width and height.
    pub length: i32,
    pub animation: Animation,
    pub main_frame_timestamp: Option<f64>,
    /// Whole raw photo as received.
    pub raw: Option<Box<RawPhoto>>,
}

impl AnimatedChatPhoto {
    /// Kurigram's `AnimatedChatPhoto._parse`: the largest concrete
    /// video size wins; markup-only sizes yield `None`.
    #[must_use]
    pub fn from_photo(raw: &RawPhoto) -> Option<Self> {
        let RawPhoto::Photo { video_sizes, .. } = raw else {
            return None;
        };
        let (length, main_frame_timestamp) = video_sizes
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter_map(|size| match &**size {
                RawVideoSize::VideoSize {
                    w,
                    h,
                    video_start_ts,
                    ..
                } => Some((i64::from(*w) * i64::from(*h), *w, *video_start_ts)),
                _ => None,
            })
            .max_by_key(|(area, _, _)| *area)
            .map(|(_, w, ts)| (w, ts))?;
        Some(Self {
            length,
            animation: Animation::from_chat_photo(raw, None)?,
            main_frame_timestamp,
            raw: Some(Box::new(raw.clone())),
        })
    }
}

/// The sticker a chat photo was created from, Kurigram's
/// `ChatPhotoSticker`. The sticker set name Kurigram fetches by
/// invoke stays explicit `sticker_set_id`/`sticker_set_access_hash`
/// until the client layer resolves it.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatPhotoSticker {
    pub sticker_type: ChatPhotoStickerType,
    pub set_name: Option<String>,
    pub sticker_id: Option<i64>,
    /// Custom emoji id as a string, as Kurigram exposes it.
    pub custom_emoji_id: Option<String>,
    pub sticker_set_id: Option<i64>,
    pub sticker_set_access_hash: Option<i64>,
    /// Whole raw video size as received.
    pub raw: Option<Box<RawVideoSize>>,
}

impl ChatPhotoSticker {
    /// Kurigram's `ChatPhotoSticker._parse`: the first markup size
    /// wins, emoji before sticker only by list order.
    #[must_use]
    pub fn from_video_sizes(video_sizes: &[Box<RawVideoSize>]) -> Option<Self> {
        for size in video_sizes {
            match &**size {
                RawVideoSize::VideoSizeEmojiMarkup { emoji_id, .. } => {
                    return Some(Self {
                        sticker_type: ChatPhotoStickerType::CustomEmoji,
                        set_name: None,
                        sticker_id: None,
                        custom_emoji_id: Some(emoji_id.to_string()),
                        sticker_set_id: None,
                        sticker_set_access_hash: None,
                        raw: Some(size.clone()),
                    });
                }
                RawVideoSize::VideoSizeStickerMarkup {
                    stickerset,
                    sticker_id,
                    ..
                } => {
                    let (set_id, set_hash) = match &**stickerset {
                        RawInputStickerSet::InputStickerSetID { id, access_hash } => {
                            (Some(*id), Some(*access_hash))
                        }
                        _ => (None, None),
                    };
                    return Some(Self {
                        sticker_type: ChatPhotoStickerType::RegularOrMask,
                        set_name: None,
                        sticker_id: Some(*sticker_id),
                        custom_emoji_id: None,
                        sticker_set_id: set_id,
                        sticker_set_access_hash: set_hash,
                        raw: Some(size.clone()),
                    });
                }
                RawVideoSize::VideoSize { .. } => {}
            }
        }
        None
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
    fn coordinates() -> RawMediaAreaCoordinates {
        RawMediaAreaCoordinates::MediaAreaCoordinates {
            x: 50.0,
            y: 25.0,
            w: 30.0,
            h: 10.0,
            rotation: 15.0,
            radius: Some(5.0),
        }
    }

    #[test]
    fn area_position_absent_radius_reads_zero_and_roundtrips() {
        let raw = RawMediaAreaCoordinates::MediaAreaCoordinates {
            x: 1.0,
            y: 2.0,
            w: 3.0,
            h: 4.0,
            rotation: 90.0,
            radius: None,
        };
        let position = AreaPosition::from_coordinates(&raw);
        assert_eq!(position.x_percentage, 1.0);
        assert_eq!(position.corner_radius_percentage, 0.0);
        assert_eq!(position.to_coordinates(), raw);
        let mut bare = position.clone();
        bare.raw = None;
        assert_eq!(bare.to_coordinates(), raw);
    }

    #[test]
    fn media_area_post_and_weather_keep_fields() {
        let post = RawMediaArea::MediaAreaChannelPost {
            coordinates: Box::new(coordinates()),
            channel_id: 123,
            msg_id: 42,
        };
        let area = MediaArea::from_raw(&post);
        assert_eq!(area.area_type, MediaAreaType::Post);
        assert_eq!(area.sender_chat_id, Some(-1_000_000_000_123));
        assert_eq!(area.message_id, Some(42));
        assert_eq!(area.radius, Some(5.0));
        assert_eq!(area.to_raw().expect("post raw"), Some(post));

        let weather = RawMediaArea::MediaAreaWeather {
            coordinates: Box::new(coordinates()),
            emoji: "sun".to_owned(),
            temperature_c: 31.5,
            color: 0x7f00_0000,
        };
        let mut area = MediaArea::from_raw(&weather);
        assert_eq!(area.area_type, MediaAreaType::Weather);
        assert_eq!(area.temperature, Some(31.5));
        area.raw = None;
        assert_eq!(area.to_raw().expect("weather rebuild"), Some(weather));
    }

    #[test]
    fn media_area_reaction_url_venue_gift_and_location() {
        let reaction = RawMediaArea::MediaAreaSuggestedReaction {
            dark: true,
            flipped: false,
            coordinates: Box::new(coordinates()),
            reaction: Box::new(mgngram_tl::generated::types::Reaction::ReactionEmoji {
                emoticon: "heart".to_owned(),
            }),
        };
        let mut area = MediaArea::from_raw(&reaction);
        assert_eq!(area.is_dark, Some(true));
        assert_eq!(area.is_flipped, None);
        assert_eq!(
            area.reaction.as_ref().and_then(|r| r.emoji.clone()),
            Some("heart".to_owned())
        );
        area.raw = None;
        assert_eq!(area.to_raw().expect("reaction rebuild"), Some(reaction));

        let url = RawMediaArea::MediaAreaUrl {
            coordinates: Box::new(coordinates()),
            url: "https://example.org".to_owned(),
        };
        assert_eq!(
            MediaArea::from_raw(&url).url.as_deref(),
            Some("https://example.org")
        );

        let venue = RawMediaArea::MediaAreaVenue {
            coordinates: Box::new(coordinates()),
            geo: Box::new(mgngram_tl::generated::types::GeoPoint::GeoPoint {
                long: 31.0,
                lat: 30.0,
                access_hash: 7,
                accuracy_radius: None,
            }),
            title: "Place".to_owned(),
            address: "Street".to_owned(),
            provider: "foursquare".to_owned(),
            venue_id: String::new(),
            venue_type: String::new(),
        };
        let area = MediaArea::from_raw(&venue);
        let parsed = area.venue.as_ref().expect("venue parses");
        assert_eq!(parsed.title, "Place");
        assert_eq!(parsed.foursquare_id, None);
        assert_eq!(area.to_raw().expect("venue raw"), Some(venue));

        let gift = RawMediaArea::MediaAreaStarGift {
            coordinates: Box::new(coordinates()),
            slug: "gift-slug".to_owned(),
        };
        let mut area = MediaArea::from_raw(&gift);
        assert_eq!(area.gift_slug.as_deref(), Some("gift-slug"));
        area.raw = None;
        assert_eq!(area.to_raw().expect("gift rebuild"), Some(gift));

        let location = RawMediaArea::MediaAreaGeoPoint {
            coordinates: Box::new(coordinates()),
            geo: Box::new(mgngram_tl::generated::types::GeoPoint::GeoPointEmpty),
            address: None,
        };
        let area = MediaArea::from_raw(&location);
        assert_eq!(area.area_type, MediaAreaType::Location);
        assert!(area.location.is_none(), "empty geo stays absent");
    }

    #[test]
    fn live_photo_parses_video_document_and_rejects_plain() {
        let document = RawDocument::Document {
            id: 555,
            access_hash: 777,
            file_reference: vec![1, 2],
            date: 1_700_000_000,
            mime_type: "video/mp4".to_owned(),
            size: 12_345,
            dc_id: 4,
            thumbs: None,
            video_thumbs: None,
            attributes: vec![Box::new(RawDocumentAttribute::DocumentAttributeVideo {
                round_message: false,
                supports_streaming: true,
                nosound: false,
                duration: 2.5,
                w: 720,
                h: 1280,
                preload_prefix_size: None,
                video_start_ts: None,
                video_codec: None,
            })],
        };
        let live = LivePhoto::from_raw(document.clone()).expect("live photo parses");
        assert_eq!((live.width, live.height), (720, 1280));
        assert_eq!(live.duration, 2.5);
        assert_eq!(live.mime_type.as_deref(), Some("video/mp4"));
        assert_eq!(live.file_size, Some(12_345));
        assert!(!live.file_id.is_empty() && !live.file_unique_id.is_empty());
        assert_eq!(live.to_raw(), Some(document));
        assert!(LivePhoto::from_raw(RawDocument::DocumentEmpty { id: 1 }).is_none());
    }

    #[test]
    fn story_view_resolves_user_and_keeps_absent_flags() {
        let raw = RawStoryView::StoryView {
            blocked: true,
            blocked_my_stories_from: false,
            user_id: 42,
            date: 1_700_000_000,
            reaction: Some(Box::new(
                mgngram_tl::generated::types::Reaction::ReactionEmoji {
                    emoticon: "fire".to_owned(),
                },
            )),
        };
        let view = StoryView::from_raw(&raw, &[]);
        assert_eq!(view.from_user_id, Some(42));
        assert!(view.from_user.is_none());
        assert_eq!(view.date, Some(1_700_000_000));
        assert_eq!(view.is_blocked, Some(true));
        assert_eq!(view.is_blocked_my_stories_from, None);
        let mut bare = view.clone();
        bare.raw = None;
        assert_eq!(bare.to_raw().expect("view rebuild"), Some(raw));

        let repost = RawStoryView::StoryViewPublicRepost {
            blocked: false,
            blocked_my_stories_from: true,
            peer_id: Box::new(RawPeer::PeerChannel { channel_id: 99 }),
            story: Box::new(mgngram_tl::generated::types::StoryItem::StoryItemDeleted { id: 3 }),
        };
        let view = StoryView::from_raw(&repost, &[]);
        assert_eq!(view.peer_id, Some(-1_000_000_000_099));
        assert_eq!(view.date, None);
        assert_eq!(view.to_raw().expect("repost raw"), Some(repost));
    }

    #[test]
    fn stealth_mode_zero_dates_stay_absent() {
        let raw = RawStoriesStealthMode::StoriesStealthMode {
            active_until_date: Some(1_700_000_000),
            cooldown_until_date: Some(0),
        };
        let mode = StoriesStealthMode::from_raw(&raw);
        assert_eq!(mode.active_until_date, Some(1_700_000_000));
        assert_eq!(mode.cooldown_until_date, None);
        assert_eq!(mode.to_raw(), raw);
    }

    fn chat_photo_raw() -> RawPhoto {
        RawPhoto::Photo {
            has_stickers: true,
            id: 888,
            access_hash: 999,
            file_reference: vec![3, 4],
            date: 1_700_000_000,
            sizes: vec![
                Box::new(mgngram_tl::generated::types::PhotoSize::PhotoSize {
                    r#type: "s".to_owned(),
                    w: 160,
                    h: 160,
                    size: 1000,
                }),
                Box::new(mgngram_tl::generated::types::PhotoSize::PhotoSize {
                    r#type: "x".to_owned(),
                    w: 640,
                    h: 640,
                    size: 5000,
                }),
            ],
            video_sizes: Some(vec![
                Box::new(RawVideoSize::VideoSize {
                    r#type: "v".to_owned(),
                    w: 320,
                    h: 320,
                    size: 9000,
                    video_start_ts: Some(0.5),
                }),
                Box::new(RawVideoSize::VideoSizeEmojiMarkup {
                    emoji_id: 123_456,
                    background_colors: vec![1],
                }),
            ]),
            dc_id: 2,
        }
    }

    #[test]
    fn animated_chat_photo_and_sticker_parse_from_photo() {
        let raw = chat_photo_raw();
        let animated = AnimatedChatPhoto::from_photo(&raw).expect("animated parses");
        assert_eq!(animated.length, 320);
        assert_eq!(animated.main_frame_timestamp, Some(0.5));
        assert_eq!(animated.animation.file_name, None);
        assert_eq!(animated.animation.mime_type.as_deref(), Some("video/mp4"));

        let RawPhoto::Photo { video_sizes, .. } = &raw else {
            panic!("photo");
        };
        let sticker = ChatPhotoSticker::from_video_sizes(video_sizes.as_deref().unwrap())
            .expect("sticker parses");
        assert_eq!(sticker.sticker_type, ChatPhotoStickerType::CustomEmoji);
        assert_eq!(sticker.custom_emoji_id.as_deref(), Some("123456"));

        let markup = vec![Box::new(RawVideoSize::VideoSizeStickerMarkup {
            stickerset: Box::new(RawInputStickerSet::InputStickerSetID {
                id: 11,
                access_hash: 22,
            }),
            sticker_id: 33,
            background_colors: vec![],
        })];
        let sticker = ChatPhotoSticker::from_video_sizes(&markup).expect("markup parses");
        assert_eq!(sticker.sticker_type, ChatPhotoStickerType::RegularOrMask);
        assert_eq!(sticker.sticker_id, Some(33));
        assert_eq!(sticker.sticker_set_id, Some(11));
        assert_eq!(sticker.set_name, None, "set name is client resolution");
    }

    #[test]
    fn chat_photo_from_full_photo_carries_animation_and_sticker() {
        let photo = crate::types::ChatPhoto::from_photo(chat_photo_raw(), 42, 777)
            .expect("chat photo parses");
        assert_eq!(photo.added_date, Some(1_700_000_000));
        assert!(photo.animation.is_some());
        assert!(photo.sticker.is_some());
        assert_ne!(photo.small_file_id, photo.big_file_id);
        assert_eq!(photo.small_photo_unique_id, photo.big_photo_unique_id);
        assert!(
            crate::types::ChatPhoto::from_photo(RawPhoto::PhotoEmpty { id: 1 }, 42, 777).is_none()
        );
    }
}
