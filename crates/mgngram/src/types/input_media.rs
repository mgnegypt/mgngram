//! Input media types, Kurigram's `InputMedia` family at `778ab4d`.
//!
//! Write-side types: Kurigram's `write(client)` uploads local files
//! through the client, maps HTTP URLs to the external constructors,
//! and decodes file ids with `get_input_media_from_file_id` against
//! the expected file type. Uploading is client work for the methods
//! phase: here fields stay explicit, the whole raw constructor is
//! preserved when received, URL and file-id media convert exactly,
//! and a local path yields `None` rather than an invented upload.
//! Constructors Kurigram's family does not name are preserved whole
//! in [`InputMedia::Other`].

use crate::enums::ParseMode;
use crate::file_id::{FileId, FileType};
use crate::types::MessageEntity;
use mgngram_tl::generated::types::{
    InputDocument as RawInputDocument, InputGeoPoint as RawInputGeoPoint,
    InputMedia as RawInputMedia, InputPhoto as RawInputPhoto,
};

fn is_url(media: &str) -> bool {
    media.starts_with("http://") || media.starts_with("https://")
}

fn decode_expected(media: &str, expected: FileType) -> Result<Option<FileId>, String> {
    let Ok(file_id) = FileId::decode(media) else {
        return Ok(None);
    };
    if file_id.file_type != expected {
        return Err(format!(
            "media file id is not {expected:?}: {:?}",
            file_id.file_type
        ));
    }
    Ok(Some(file_id))
}

fn input_photo(file_id: FileId) -> Result<RawInputPhoto, String> {
    Ok(RawInputPhoto::InputPhoto {
        id: file_id.media_id.ok_or("media file id has no media id")?,
        access_hash: file_id
            .access_hash
            .ok_or("media file id has no access hash")?,
        file_reference: file_id.file_reference,
    })
}

fn input_document(file_id: FileId) -> Result<RawInputDocument, String> {
    Ok(RawInputDocument::InputDocument {
        id: file_id.media_id.ok_or("media file id has no media id")?,
        access_hash: file_id
            .access_hash
            .ok_or("media file id has no access hash")?,
        file_reference: file_id.file_reference,
    })
}

/// Photo media conversion shared by photo and live photo.
fn photo_raw(
    media: &str,
    has_spoiler: Option<bool>,
    live_photo: bool,
) -> Result<Option<RawInputMedia>, String> {
    if is_url(media) {
        if live_photo {
            return Ok(None);
        }
        return Ok(Some(RawInputMedia::InputMediaPhotoExternal {
            spoiler: has_spoiler.unwrap_or(false),
            url: media.to_owned(),
            ttl_seconds: None,
        }));
    }
    match decode_expected(media, FileType::Photo)? {
        Some(file_id) => Ok(Some(RawInputMedia::InputMediaPhoto {
            spoiler: has_spoiler.unwrap_or(false),
            live_photo,
            id: Box::new(input_photo(file_id)?),
            ttl_seconds: None,
            video: None,
        })),
        None => Ok(None),
    }
}

/// Document media conversion shared by the document-like types.
fn document_raw(
    media: &str,
    expected: FileType,
    has_spoiler: Option<bool>,
) -> Result<Option<RawInputMedia>, String> {
    if is_url(media) {
        return Ok(Some(RawInputMedia::InputMediaDocumentExternal {
            spoiler: has_spoiler.unwrap_or(false),
            url: media.to_owned(),
            ttl_seconds: None,
            video_cover: None,
            video_timestamp: None,
        }));
    }
    match decode_expected(media, expected)? {
        Some(file_id) => Ok(Some(RawInputMedia::InputMediaDocument {
            spoiler: has_spoiler.unwrap_or(false),
            id: Box::new(input_document(file_id)?),
            video_cover: None,
            video_timestamp: None,
            ttl_seconds: None,
            query: None,
        })),
        None => Ok(None),
    }
}

macro_rules! media_struct {
    ($name:ident, $doc:literal, $(#[$meta:meta] pub $field:ident: $ty:ty),* $(,)?) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct $name {
            /// Media path, HTTP URL, or file id, as in Kurigram.
            pub media: String,
            /// Caption, empty when none was given.
            pub caption: String,
            /// Caption parse mode, absent when none was given.
            pub parse_mode: Option<ParseMode>,
            /// Caption entities, absent when none were given.
            pub caption_entities: Option<Vec<MessageEntity>>,
            $(
                #[$meta]
                pub $field: $ty,
            )*
            /// Whole raw constructor as received.
            pub raw: Option<Box<RawInputMedia>>,
        }

        impl $name {
            #[must_use]
            pub fn new(media: String) -> Self {
                Self {
                    media,
                    ..Self::default()
                }
            }
        }
    };
}

media_struct!(
    InputMediaPhoto,
    "A photo to be sent inside an album, Kurigram's `InputMediaPhoto`.",
    /// Whether the photo is covered with a spoiler animation.
    pub has_spoiler: Option<bool>
);
media_struct!(
    InputMediaAnimation,
    "An animation to be sent inside an album, Kurigram's `InputMediaAnimation`.",
    /// Thumbnail path, absent when none was given.
    pub thumb: Option<String>,
    /// Animation width, 0 when unknown as in Kurigram.
    pub width: i32,
    /// Animation height, 0 when unknown as in Kurigram.
    pub height: i32,
    /// Animation duration in seconds, 0 when unknown.
    pub duration: i32,
    /// Whether the animation is covered with a spoiler animation.
    pub has_spoiler: Option<bool>,
    /// File name, absent when none was given.
    pub file_name: Option<String>
);
media_struct!(
    InputMediaAudio,
    "An audio file to be sent inside an album, Kurigram's `InputMediaAudio`.",
    /// Thumbnail path, absent when none was given.
    pub thumb: Option<String>,
    /// Audio duration in seconds, 0 when unknown.
    pub duration: i32,
    /// Performer, empty when none was given.
    pub performer: String,
    /// Title, empty when none was given.
    pub title: String,
    /// File name, absent when none was given.
    pub file_name: Option<String>
);
media_struct!(
    InputMediaDocument,
    "A document to be sent inside an album, Kurigram's `InputMediaDocument`.",
    /// Thumbnail path, absent when none was given.
    pub thumb: Option<String>,
    /// File name, absent when none was given.
    pub file_name: Option<String>
);
/// A video to be sent inside an album, Kurigram's `InputMediaVideo`.
#[derive(Debug, Clone, PartialEq)]
pub struct InputMediaVideo {
    /// Media path, HTTP URL, or file id, as in Kurigram.
    pub media: String,
    /// Caption, empty when none was given.
    pub caption: String,
    /// Caption parse mode, absent when none was given.
    pub parse_mode: Option<ParseMode>,
    /// Caption entities, absent when none were given.
    pub caption_entities: Option<Vec<MessageEntity>>,
    /// Thumbnail path, absent when none was given.
    pub thumb: Option<String>,
    /// Video width, 0 when unknown as in Kurigram.
    pub width: i32,
    /// Video height, 0 when unknown as in Kurigram.
    pub height: i32,
    /// Video duration in seconds, 0 when unknown.
    pub duration: i32,
    /// File name, absent when none was given.
    pub file_name: Option<String>,
    /// Whether the video supports streaming; Kurigram defaults true.
    pub supports_streaming: bool,
    /// Whether the video is covered with a spoiler animation.
    pub has_spoiler: Option<bool>,
    /// Whether the video has no sound.
    pub no_sound: Option<bool>,
    /// Video start timestamp, absent when none was given.
    pub video_start_timestamp: Option<i32>,
    /// Video cover path, URL, or file id, absent when none given.
    pub video_cover: Option<String>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputMedia>>,
}

impl Default for InputMediaVideo {
    fn default() -> Self {
        Self {
            media: String::new(),
            caption: String::new(),
            parse_mode: None,
            caption_entities: None,
            thumb: None,
            width: 0,
            height: 0,
            duration: 0,
            file_name: None,
            supports_streaming: true,
            has_spoiler: None,
            no_sound: None,
            video_start_timestamp: None,
            video_cover: None,
            raw: None,
        }
    }
}

impl InputMediaVideo {
    #[must_use]
    pub fn new(media: String) -> Self {
        Self {
            media,
            ..Self::default()
        }
    }
}
media_struct!(
    InputMediaVoiceNote,
    "A voice note to be sent, Kurigram's `InputMediaVoiceNote`.",
    /// Voice duration in seconds, 0 when unknown.
    pub duration: i32
);
media_struct!(
    InputMediaLivePhoto,
    "A live photo to be sent, Kurigram's `InputMediaLivePhoto`.",
    /// Static photo path, URL, or file id paired with the video.
    pub photo: String,
    /// Thumbnail path, absent when none was given.
    pub thumb: Option<String>,
    /// Whether the caption is shown above the media.
    pub show_caption_above_media: Option<bool>,
    /// Whether the live photo is covered with a spoiler animation.
    pub has_spoiler: Option<bool>
);

impl InputMediaPhoto {
    /// Raw constructor: preserved raw, external URL, or decoded
    /// photo file id; `None` for a local path awaiting upload.
    ///
    /// # Errors
    /// A named error when a decoded photo file id lacks its media
    /// id or access hash.
    pub fn to_raw(&self) -> Result<Option<RawInputMedia>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        photo_raw(&self.media, self.has_spoiler, false)
    }
}

impl InputMediaLivePhoto {
    /// Raw constructor from the static photo file id with the
    /// live-photo flag, as Kurigram writes it; `None` while either
    /// side still needs client upload.
    ///
    /// # Errors
    /// A named error when a decoded photo file id lacks its media
    /// id or access hash.
    pub fn to_raw(&self) -> Result<Option<RawInputMedia>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        if is_url(&self.media) || is_url(&self.photo) {
            return Ok(None);
        }
        let (Some(video), Some(photo)) = (
            decode_expected(&self.media, FileType::Video)?,
            decode_expected(&self.photo, FileType::Photo)?,
        ) else {
            return Ok(None);
        };
        Ok(Some(RawInputMedia::InputMediaPhoto {
            spoiler: self.has_spoiler.unwrap_or(false),
            live_photo: true,
            id: Box::new(input_photo(photo)?),
            ttl_seconds: None,
            video: Some(Box::new(input_document(video)?)),
        }))
    }
}

macro_rules! document_to_raw {
    ($name:ident, $expected:expr, $spoiler:expr) => {
        impl $name {
            /// Raw constructor: preserved raw, external URL, or
            /// decoded file id of the expected type; `None` for a
            /// local path awaiting client upload.
            ///
            /// # Errors
            /// A named error when a decoded file id lacks its
            /// media id or access hash.
            pub fn to_raw(&self) -> Result<Option<RawInputMedia>, String> {
                if let Some(raw) = &self.raw {
                    return Ok(Some((**raw).clone()));
                }
                document_raw(&self.media, $expected, $spoiler(self))
            }
        }
    };
}

document_to_raw!(
    InputMediaAnimation,
    FileType::Animation,
    |s: &InputMediaAnimation| s.has_spoiler
);
document_to_raw!(InputMediaAudio, FileType::Audio, |_: &InputMediaAudio| None);
document_to_raw!(
    InputMediaDocument,
    FileType::Document,
    |_: &InputMediaDocument| None
);
impl InputMediaVideo {
    /// Convert to the raw constructor, preserving a received raw
    /// whole and yielding `None` for a local path awaiting upload.
    ///
    /// # Errors
    ///
    /// A named error when a decoded file id has the wrong type or
    /// lacks its media id or access hash.
    pub fn to_raw(&self) -> Result<Option<RawInputMedia>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        let cover = match &self.video_cover {
            None => None,
            Some(cover) if is_url(cover) => return Ok(None),
            Some(cover) => match decode_expected(cover, FileType::Photo)? {
                Some(file_id) => Some(Box::new(input_photo(file_id)?)),
                None => return Ok(None),
            },
        };
        if is_url(&self.media) {
            return Ok(Some(RawInputMedia::InputMediaDocumentExternal {
                spoiler: self.has_spoiler.unwrap_or(false),
                url: self.media.clone(),
                ttl_seconds: None,
                video_cover: cover,
                video_timestamp: self.video_start_timestamp,
            }));
        }
        match decode_expected(&self.media, FileType::Video)? {
            Some(file_id) => Ok(Some(RawInputMedia::InputMediaDocument {
                spoiler: self.has_spoiler.unwrap_or(false),
                id: Box::new(input_document(file_id)?),
                video_cover: cover,
                video_timestamp: self.video_start_timestamp,
                ttl_seconds: None,
                query: None,
            })),
            None => Ok(None),
        }
    }
}

document_to_raw!(
    InputMediaVoiceNote,
    FileType::Voice,
    |_: &InputMediaVoiceNote| None
);

/// A sticker to be sent, Kurigram's `InputMediaSticker`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputMediaSticker {
    /// Media path, HTTP URL, or file id, as in Kurigram.
    pub media: String,
    /// Emoji associated with the sticker, empty when none given.
    pub emoji: String,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputMedia>>,
}

impl InputMediaSticker {
    #[must_use]
    pub fn new(media: String) -> Self {
        Self {
            media,
            ..Self::default()
        }
    }

    /// Raw constructor: preserved raw, external URL, or decoded
    /// sticker file id; `None` for a local path awaiting upload.
    ///
    /// # Errors
    /// A named error when a decoded sticker file id lacks its
    /// media id or access hash.
    pub fn to_raw(&self) -> Result<Option<RawInputMedia>, String> {
        if let Some(raw) = &self.raw {
            return Ok(Some((**raw).clone()));
        }
        document_raw(&self.media, FileType::Sticker, None)
    }
}

/// A link to be sent, Kurigram's `InputMediaLink`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputMediaLink {
    /// URL of the link.
    pub url: String,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputMedia>>,
}

impl InputMediaLink {
    #[must_use]
    pub fn new(url: String) -> Self {
        Self { url, raw: None }
    }

    /// Raw `InputMediaWebPage` for the URL, as Kurigram writes it;
    /// preserved raw wins when present.
    #[must_use]
    pub fn to_raw(&self) -> RawInputMedia {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawInputMedia::InputMediaWebPage {
            force_large_media: false,
            force_small_media: false,
            optional: false,
            url: self.url.clone(),
        }
    }
}

/// A location to be sent, Kurigram's `InputMediaLocation`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputMediaLocation {
    /// Longitude, absent when none was given.
    pub longitude: Option<f64>,
    /// Latitude, absent when none was given.
    pub latitude: Option<f64>,
    /// Accuracy radius, absent when none was given.
    pub accuracy_radius: Option<i32>,
    /// Address, absent when none was given.
    pub address: Option<String>,
    /// Live period in seconds, absent for a static location.
    pub live_period: Option<i32>,
    /// Heading, absent when none was given.
    pub heading: Option<i32>,
    /// Proximity alert radius, absent when none was given.
    pub proximity_alert_radius: Option<i32>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputMedia>>,
}

impl InputMediaLocation {
    /// Raw geo point, or geo live when a live period was given,
    /// exactly as Kurigram writes it: absent coordinates stay
    /// absent in the fields and become the empty geo point only
    /// when both are absent; Kurigram's `or 0` for a single absent
    /// coordinate is not copied, that case is a named error.
    ///
    /// # Errors
    /// A named error when exactly one coordinate is present.
    pub fn to_raw(&self) -> Result<RawInputMedia, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let geo_point = match (self.latitude, self.longitude) {
            (Some(lat), Some(long)) => RawInputGeoPoint::InputGeoPoint {
                lat,
                long,
                accuracy_radius: self.accuracy_radius,
            },
            (None, None) => RawInputGeoPoint::InputGeoPointEmpty,
            _ => return Err("latitude and longitude must be given together".to_owned()),
        };
        if let Some(period) = self.live_period {
            return Ok(RawInputMedia::InputMediaGeoLive {
                stopped: false,
                geo_point: Box::new(geo_point),
                heading: self.heading,
                period: Some(period),
                proximity_notification_radius: self.proximity_alert_radius,
            });
        }
        Ok(RawInputMedia::InputMediaGeoPoint {
            geo_point: Box::new(geo_point),
        })
    }
}

/// A venue to be sent, Kurigram's `InputMediaVenue`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputMediaVenue {
    /// Latitude of the venue, absent when none was given.
    pub latitude: Option<f64>,
    /// Longitude of the venue, absent when none was given.
    pub longitude: Option<f64>,
    /// Title of the venue.
    pub title: String,
    /// Address of the venue.
    pub address: String,
    /// Foursquare identifier, absent when none was given.
    pub foursquare_id: Option<String>,
    /// Foursquare type, absent when none was given.
    pub foursquare_type: Option<String>,
    /// Google place identifier, absent when none was given.
    pub google_place_id: Option<String>,
    /// Google place type, absent when none was given.
    pub google_place_type: Option<String>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputMedia>>,
}

impl InputMediaVenue {
    /// Raw venue, provider chosen exactly as Kurigram: Google
    /// places win over Foursquare, empty strings when neither.
    /// Absent coordinates stay the empty geo point; Kurigram's
    /// `or 0` for a single absent coordinate is not copied.
    ///
    /// # Errors
    /// A named error when exactly one coordinate is present.
    pub fn to_raw(&self) -> Result<RawInputMedia, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let geo_point = match (self.latitude, self.longitude) {
            (Some(lat), Some(long)) => RawInputGeoPoint::InputGeoPoint {
                lat,
                long,
                accuracy_radius: None,
            },
            (None, None) => RawInputGeoPoint::InputGeoPointEmpty,
            _ => return Err("latitude and longitude must be given together".to_owned()),
        };
        let (provider, venue_id, venue_type) =
            if self.google_place_id.is_some() || self.google_place_type.is_some() {
                (
                    "gplaces",
                    self.google_place_id.clone().unwrap_or_default(),
                    self.google_place_type.clone().unwrap_or_default(),
                )
            } else if self.foursquare_id.is_some() || self.foursquare_type.is_some() {
                (
                    "foursquare",
                    self.foursquare_id.clone().unwrap_or_default(),
                    self.foursquare_type.clone().unwrap_or_default(),
                )
            } else {
                ("", String::new(), String::new())
            };
        Ok(RawInputMedia::InputMediaVenue {
            geo_point: Box::new(geo_point),
            title: self.title.clone(),
            address: self.address.clone(),
            provider: provider.to_owned(),
            venue_id,
            venue_type,
        })
    }
}

/// Content of a media message to be sent, Kurigram's `InputMedia`
/// base class with one variant per named subclass.
#[derive(Debug, Clone, PartialEq)]
pub enum InputMedia {
    /// Kurigram's `InputMediaAnimation`.
    Animation(InputMediaAnimation),
    /// Kurigram's `InputMediaAudio`.
    Audio(InputMediaAudio),
    /// Kurigram's `InputMediaDocument`.
    Document(InputMediaDocument),
    /// Kurigram's `InputMediaLink`.
    Link(InputMediaLink),
    /// Kurigram's `InputMediaLivePhoto`.
    LivePhoto(InputMediaLivePhoto),
    /// Kurigram's `InputMediaLocation`.
    Location(InputMediaLocation),
    /// Kurigram's `InputMediaPhoto`.
    Photo(InputMediaPhoto),
    /// Kurigram's `InputMediaSticker`.
    Sticker(InputMediaSticker),
    /// Kurigram's `InputMediaVenue`.
    Venue(InputMediaVenue),
    /// Kurigram's `InputMediaVideo`.
    Video(InputMediaVideo),
    /// Kurigram's `InputMediaVoiceNote`.
    VoiceNote(InputMediaVoiceNote),
    /// A raw constructor Kurigram's family does not name here,
    /// preserved whole instead of being dropped.
    Other(Box<RawInputMedia>),
}

impl InputMedia {
    /// Classify a raw constructor into the named subclass where
    /// Kurigram has one, preserving the whole raw either way and
    /// filling every field the constructor itself carries, so a
    /// classified value never shows empty fields for data the raw
    /// holds. Document constructors stay [`InputMedia::Other`]:
    /// the raw alone cannot say which document-like subclass
    /// (animation, audio, video, ...) it came from.
    #[must_use]
    pub fn from_raw(raw: RawInputMedia) -> Self {
        fn coords(geo_point: &RawInputGeoPoint) -> (Option<f64>, Option<f64>, Option<i32>) {
            match geo_point {
                RawInputGeoPoint::InputGeoPoint {
                    lat,
                    long,
                    accuracy_radius,
                } => (Some(*lat), Some(*long), *accuracy_radius),
                RawInputGeoPoint::InputGeoPointEmpty => (None, None, None),
            }
        }
        match &raw {
            RawInputMedia::InputMediaPhoto {
                spoiler,
                live_photo: true,
                ..
            } => Self::LivePhoto(InputMediaLivePhoto {
                has_spoiler: Some(*spoiler),
                raw: Some(Box::new(raw)),
                ..InputMediaLivePhoto::default()
            }),
            RawInputMedia::InputMediaPhoto { spoiler, .. } => Self::Photo(InputMediaPhoto {
                has_spoiler: Some(*spoiler),
                raw: Some(Box::new(raw)),
                ..InputMediaPhoto::default()
            }),
            RawInputMedia::InputMediaPhotoExternal { spoiler, url, .. } => {
                Self::Photo(InputMediaPhoto {
                    media: url.clone(),
                    has_spoiler: Some(*spoiler),
                    raw: Some(Box::new(raw)),
                    ..InputMediaPhoto::default()
                })
            }
            RawInputMedia::InputMediaGeoPoint { geo_point } => {
                let (latitude, longitude, accuracy_radius) = coords(geo_point);
                Self::Location(InputMediaLocation {
                    latitude,
                    longitude,
                    accuracy_radius,
                    raw: Some(Box::new(raw)),
                    ..InputMediaLocation::default()
                })
            }
            RawInputMedia::InputMediaGeoLive {
                geo_point,
                heading,
                period,
                proximity_notification_radius,
                ..
            } => {
                let (latitude, longitude, accuracy_radius) = coords(geo_point);
                Self::Location(InputMediaLocation {
                    latitude,
                    longitude,
                    accuracy_radius,
                    live_period: *period,
                    heading: *heading,
                    proximity_alert_radius: *proximity_notification_radius,
                    raw: Some(Box::new(raw)),
                    ..InputMediaLocation::default()
                })
            }
            RawInputMedia::InputMediaVenue {
                geo_point,
                title,
                address,
                provider,
                venue_id,
                venue_type,
            } => {
                let (latitude, longitude, _) = coords(geo_point);
                let (google, foursquare) = match provider.as_str() {
                    "gplaces" => (Some((venue_id.clone(), venue_type.clone())), None),
                    "foursquare" => (None, Some((venue_id.clone(), venue_type.clone()))),
                    _ => (None, None),
                };
                Self::Venue(InputMediaVenue {
                    latitude,
                    longitude,
                    title: title.clone(),
                    address: address.clone(),
                    foursquare_id: foursquare.as_ref().map(|(id, _)| id.clone()),
                    foursquare_type: foursquare.map(|(_, kind)| kind),
                    google_place_id: google.as_ref().map(|(id, _)| id.clone()),
                    google_place_type: google.map(|(_, kind)| kind),
                    raw: Some(Box::new(raw)),
                })
            }
            RawInputMedia::InputMediaWebPage { url, .. } => Self::Link(InputMediaLink {
                url: url.clone(),
                raw: Some(Box::new(raw)),
            }),
            _ => Self::Other(Box::new(raw)),
        }
    }

    /// Raw constructor for the named subclass; `None` while a
    /// local file still needs client upload.
    ///
    /// # Errors
    /// A named error from the subclass conversion.
    pub fn to_raw(&self) -> Result<Option<RawInputMedia>, String> {
        match self {
            Self::Animation(value) => value.to_raw(),
            Self::Audio(value) => value.to_raw(),
            Self::Document(value) => value.to_raw(),
            Self::Link(value) => Ok(Some(value.to_raw())),
            Self::LivePhoto(value) => value.to_raw(),
            Self::Location(value) => value.to_raw().map(Some),
            Self::Photo(value) => value.to_raw(),
            Self::Sticker(value) => value.to_raw(),
            Self::Venue(value) => value.to_raw().map(Some),
            Self::Video(value) => value.to_raw(),
            Self::VoiceNote(value) => value.to_raw(),
            Self::Other(raw) => Ok(Some((**raw).clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_media_maps_to_external_constructors() {
        let photo = InputMediaPhoto {
            has_spoiler: Some(true),
            ..InputMediaPhoto::new("https://example.com/a.jpg".to_owned())
        };
        assert_eq!(
            photo.to_raw().unwrap(),
            Some(RawInputMedia::InputMediaPhotoExternal {
                spoiler: true,
                url: "https://example.com/a.jpg".to_owned(),
                ttl_seconds: None,
            })
        );
        let video = InputMediaVideo::new("http://example.com/a.mp4".to_owned());
        assert!(video.supports_streaming);
        assert!(matches!(
            video.to_raw().unwrap(),
            Some(RawInputMedia::InputMediaDocumentExternal { .. })
        ));
    }

    #[test]
    fn local_path_waits_for_client_upload() {
        let photo = InputMediaPhoto::new("/tmp/a.jpg".to_owned());
        assert_eq!(photo.to_raw().unwrap(), None);
        let document = InputMediaDocument::new("/tmp/a.pdf".to_owned());
        assert_eq!(document.to_raw().unwrap(), None);
    }

    #[test]
    fn link_location_and_venue_write_like_kurigram() {
        let link = InputMediaLink::new("https://example.com".to_owned());
        assert!(matches!(
            link.to_raw(),
            RawInputMedia::InputMediaWebPage { .. }
        ));

        let live = InputMediaLocation {
            latitude: Some(1.5),
            longitude: Some(2.5),
            live_period: Some(60),
            heading: Some(90),
            ..InputMediaLocation::default()
        };
        assert!(matches!(
            live.to_raw().unwrap(),
            RawInputMedia::InputMediaGeoLive {
                period: Some(60),
                heading: Some(90),
                ..
            }
        ));

        let empty = InputMediaLocation::default();
        assert_eq!(
            empty.to_raw().unwrap(),
            RawInputMedia::InputMediaGeoPoint {
                geo_point: Box::new(RawInputGeoPoint::InputGeoPointEmpty),
            }
        );
        let half = InputMediaLocation {
            latitude: Some(1.5),
            ..InputMediaLocation::default()
        };
        assert!(half.to_raw().is_err());

        let venue = InputMediaVenue {
            latitude: Some(1.5),
            longitude: Some(2.5),
            title: "t".to_owned(),
            address: "a".to_owned(),
            foursquare_id: Some("f".to_owned()),
            google_place_id: Some("g".to_owned()),
            ..InputMediaVenue::default()
        };
        assert!(matches!(
            venue.to_raw().unwrap(),
            RawInputMedia::InputMediaVenue { provider, venue_id, .. }
                if provider == "gplaces" && venue_id == "g"
        ));
        let half = InputMediaVenue {
            latitude: Some(1.5),
            ..InputMediaVenue::default()
        };
        assert!(half.to_raw().is_err());
    }

    fn encoded(file_type: FileType, media_id: i64) -> String {
        let mut id = FileId::new(file_type, 2);
        id.media_id = Some(media_id);
        id.access_hash = Some(99);
        id.volume_id = Some(777);
        id.local_id = Some(888);
        id.thumbnail_source = Some(crate::file_id::ThumbnailSource::Legacy);
        id.secret = Some(999);
        id.encode().unwrap()
    }

    #[test]
    fn live_photo_video_cover_and_wrong_type_regressions() {
        use mgngram_tl::{TlDeserialize, TlSerialize};

        let live = InputMediaLivePhoto {
            photo: encoded(FileType::Photo, 11),
            ..InputMediaLivePhoto::new(encoded(FileType::Video, 22))
        };
        let raw = live.to_raw().unwrap().unwrap();
        assert!(matches!(
            raw,
            RawInputMedia::InputMediaPhoto {
                live_photo: true,
                video: Some(_),
                ..
            }
        ));
        // The live-photo flag and the video share flag bit 2, so
        // the serialized form must roundtrip whole.
        assert_eq!(RawInputMedia::from_bytes(&raw.to_bytes()).unwrap(), raw);
        let wrong = InputMediaLivePhoto {
            photo: encoded(FileType::Photo, 11),
            ..InputMediaLivePhoto::new(encoded(FileType::Photo, 22))
        };
        assert!(wrong.to_raw().unwrap_err().contains("not Video"));
        assert_eq!(
            InputMediaLivePhoto::new("/tmp/v.mp4".into())
                .to_raw()
                .unwrap(),
            None
        );

        for media in [
            "https://example.com/v.mp4".to_owned(),
            encoded(FileType::Video, 33),
        ] {
            let video = InputMediaVideo {
                video_cover: Some(encoded(FileType::Photo, 44)),
                video_start_timestamp: Some(7),
                ..InputMediaVideo::new(media)
            };
            let raw = video.to_raw().unwrap().unwrap();
            assert!(format!("{raw:?}").contains("video_timestamp: Some(7)"));
            assert!(format!("{raw:?}").contains("id: 44"));
        }
        let wrong = InputMediaPhoto::new(encoded(FileType::Video, 55));
        assert!(wrong.to_raw().unwrap_err().contains("not Photo"));
        assert_eq!(
            InputMediaPhoto::new("/tmp/a.jpg".into()).to_raw().unwrap(),
            None
        );
    }

    #[test]
    fn raw_roundtrips_through_base_enum() {
        let raw = RawInputMedia::InputMediaDice {
            emoticon: "\u{1f3b2}".to_owned(),
        };
        let value = InputMedia::from_raw(raw.clone());
        assert!(matches!(value, InputMedia::Other(_)));
        assert_eq!(value.to_raw().unwrap(), Some(raw));

        let raw = RawInputMedia::InputMediaWebPage {
            force_large_media: true,
            force_small_media: false,
            optional: false,
            url: "https://example.com".to_owned(),
        };
        let value = InputMedia::from_raw(raw.clone());
        assert!(matches!(value, InputMedia::Link(_)));
        assert_eq!(value.to_raw().unwrap(), Some(raw));
    }

    #[test]
    fn from_raw_fills_carried_fields() {
        let raw = RawInputMedia::InputMediaPhotoExternal {
            spoiler: true,
            url: "https://example.com/a.jpg".to_owned(),
            ttl_seconds: None,
        };
        let InputMedia::Photo(photo) = InputMedia::from_raw(raw) else {
            panic!("photo external must classify as Photo");
        };
        assert_eq!(photo.media, "https://example.com/a.jpg");
        assert_eq!(photo.has_spoiler, Some(true));

        let raw = RawInputMedia::InputMediaPhoto {
            spoiler: false,
            live_photo: true,
            id: Box::new(RawInputPhoto::InputPhotoEmpty),
            ttl_seconds: None,
            video: None,
        };
        assert!(matches!(
            InputMedia::from_raw(raw),
            InputMedia::LivePhoto(_)
        ));

        let raw = RawInputMedia::InputMediaGeoLive {
            stopped: false,
            geo_point: Box::new(RawInputGeoPoint::InputGeoPoint {
                lat: 1.5,
                long: 2.5,
                accuracy_radius: Some(10),
            }),
            heading: Some(90),
            period: Some(60),
            proximity_notification_radius: Some(100),
        };
        let InputMedia::Location(location) = InputMedia::from_raw(raw.clone()) else {
            panic!("geo live must classify as Location");
        };
        assert_eq!(location.latitude, Some(1.5));
        assert_eq!(location.longitude, Some(2.5));
        assert_eq!(location.accuracy_radius, Some(10));
        assert_eq!(location.live_period, Some(60));
        assert_eq!(location.heading, Some(90));
        assert_eq!(location.proximity_alert_radius, Some(100));
        assert_eq!(location.to_raw().unwrap(), raw);

        let raw = RawInputMedia::InputMediaVenue {
            geo_point: Box::new(RawInputGeoPoint::InputGeoPointEmpty),
            title: "t".to_owned(),
            address: "a".to_owned(),
            provider: "foursquare".to_owned(),
            venue_id: "f".to_owned(),
            venue_type: "food".to_owned(),
        };
        let InputMedia::Venue(venue) = InputMedia::from_raw(raw.clone()) else {
            panic!("venue must classify as Venue");
        };
        assert_eq!(venue.latitude, None);
        assert_eq!(venue.longitude, None);
        assert_eq!(venue.title, "t");
        assert_eq!(venue.foursquare_id.as_deref(), Some("f"));
        assert_eq!(venue.foursquare_type.as_deref(), Some("food"));
        assert_eq!(venue.to_raw().unwrap(), raw);
    }

    #[test]
    fn sticker_emoji_is_retained_and_wrong_type_errors() {
        // The emoji only reaches the wire as the uploaded
        // document's sticker attribute, which is client upload
        // work; the field itself is never dropped here.
        let sticker = InputMediaSticker {
            emoji: "\u{1f3b2}".to_owned(),
            ..InputMediaSticker::new(encoded(FileType::Sticker, 66))
        };
        assert_eq!(sticker.emoji, "\u{1f3b2}");
        assert!(matches!(
            sticker.to_raw().unwrap(),
            Some(RawInputMedia::InputMediaDocument { .. })
        ));
        let wrong = InputMediaSticker::new(encoded(FileType::Photo, 77));
        assert!(wrong.to_raw().unwrap_err().contains("not Sticker"));
        let local = InputMediaSticker {
            emoji: "\u{1f525}".to_owned(),
            ..InputMediaSticker::new("/tmp/a.webp".to_owned())
        };
        assert_eq!(local.to_raw().unwrap(), None);
        assert_eq!(local.emoji, "\u{1f525}");
    }
}
