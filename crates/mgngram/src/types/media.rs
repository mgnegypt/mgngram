//! Core message-media types: [`Photo`], [`Document`], [`Animation`],
//! [`Audio`], [`Voice`], [`Video`], [`VideoNote`], [`Sticker`] and the
//! small types they carry.
//!
//! Field extraction mirrors Kurigram's `_parse` methods at `778ab4d`.
//! The whole raw constructor is preserved in each type's `raw` field, so
//! conversion back to raw TL drops nothing the server sent, including
//! fields Kurigram does not expose by name. A type built by hand (no
//! `raw`) converts back by decoding its own `file_id`, which carries the
//! media id, access hash, DC and file reference; nothing is invented.
//!
//! Declared deviations from Kurigram, both from the no-invented-values
//! rule: a video with no filename attribute keeps `file_name: None`
//! instead of Kurigram's timestamped invented name, and a sticker set
//! name is never fetched here (that needs a client invoke); the raw
//! attribute keeps the set id and access hash for the client layer.

use crate::enums::{MaskPointType, StickerType};
use crate::file_id::{FileId, FileType, FileUniqueId, FileUniqueType, ThumbnailSource};
use mgngram_tl::generated::types::{
    Document as RawDocument, DocumentAttribute as RawDocumentAttribute,
    InputStickerSet as RawInputStickerSet, MaskCoords as RawMaskCoords, Photo as RawPhoto,
    PhotoSize as RawPhotoSize, VideoSize as RawVideoSize,
};

fn encode_file_id(
    file_type: FileType,
    dc_id: i32,
    media_id: i64,
    access_hash: i64,
    file_reference: &[u8],
) -> String {
    let mut id = FileId::new(file_type, dc_id);
    id.media_id = Some(media_id);
    id.access_hash = Some(access_hash);
    id.file_reference.extend_from_slice(file_reference);
    // Encoding a complete id cannot fail; Kurigram raises instead of
    // guessing, and an empty string would be a guess.
    id.encode().expect("complete file id encodes")
}

fn encode_photo_file_id(
    dc_id: i32,
    media_id: i64,
    access_hash: i64,
    file_reference: &[u8],
    thumbnail_size: &str,
) -> String {
    let mut id = FileId::new(FileType::Photo, dc_id);
    id.media_id = Some(media_id);
    id.access_hash = Some(access_hash);
    id.file_reference.extend_from_slice(file_reference);
    id.thumbnail_source = Some(ThumbnailSource::Thumbnail);
    id.thumbnail_file_type = Some(FileType::Photo as i32);
    thumbnail_size.clone_into(&mut id.thumbnail_size);
    id.volume_id = Some(0);
    id.local_id = Some(0);
    id.encode().expect("complete photo file id encodes")
}

fn encode_unique_id(media_id: i64) -> String {
    let mut id = FileUniqueId::new(FileUniqueType::Document);
    id.media_id = Some(media_id);
    id.encode().expect("complete file unique id encodes")
}

/// The document fields every document-backed media type shares.
struct DocumentCore {
    id: i64,
    access_hash: i64,
    file_reference: Vec<u8>,
    date: i32,
    mime_type: String,
    size: i64,
    dc_id: i32,
    attributes: Vec<RawDocumentAttribute>,
    thumbs: Option<Vec<Thumbnail>>,
}

fn document_core(raw: &RawDocument) -> Option<DocumentCore> {
    match raw {
        RawDocument::DocumentEmpty { .. } => None,
        RawDocument::Document {
            id,
            access_hash,
            file_reference,
            date,
            mime_type,
            size,
            dc_id,
            attributes,
            ..
        } => Some(DocumentCore {
            id: *id,
            access_hash: *access_hash,
            file_reference: file_reference.clone(),
            date: *date,
            mime_type: mime_type.clone(),
            size: *size,
            dc_id: *dc_id,
            attributes: attributes.iter().map(|a| (**a).clone()).collect(),
            thumbs: Thumbnail::parse_document(raw),
        }),
    }
}

impl DocumentCore {
    fn file_id(&self, file_type: FileType) -> String {
        encode_file_id(
            file_type,
            self.dc_id,
            self.id,
            self.access_hash,
            &self.file_reference,
        )
    }

    fn file_name(&self) -> Option<String> {
        self.attributes
            .iter()
            .find_map(|attribute| match attribute {
                RawDocumentAttribute::DocumentAttributeFilename { file_name } => {
                    Some(file_name.clone())
                }
                _ => None,
            })
    }

    fn video_attributes(&self) -> Option<VideoAttributes> {
        self.attributes
            .iter()
            .find_map(|attribute| match attribute {
                RawDocumentAttribute::DocumentAttributeVideo {
                    round_message: _,
                    supports_streaming,
                    duration,
                    w,
                    h,
                    video_codec,
                    ..
                } => Some(VideoAttributes {
                    supports_streaming: *supports_streaming,
                    duration: *duration,
                    width: *w,
                    height: *h,
                    codec: video_codec.clone(),
                }),
                _ => None,
            })
    }

    fn audio_attributes(&self) -> Option<AudioAttributes> {
        self.attributes
            .iter()
            .find_map(|attribute| match attribute {
                RawDocumentAttribute::DocumentAttributeAudio {
                    voice: _,
                    duration,
                    title,
                    performer,
                    waveform,
                } => Some(AudioAttributes {
                    duration: *duration,
                    title: title.clone(),
                    performer: performer.clone(),
                    waveform: waveform.clone(),
                }),
                _ => None,
            })
    }
}

#[derive(Clone)]
struct VideoAttributes {
    supports_streaming: bool,
    duration: f64,
    width: i32,
    height: i32,
    codec: Option<String>,
}

#[derive(Clone)]
struct AudioAttributes {
    duration: i32,
    title: Option<String>,
    performer: Option<String>,
    waveform: Option<Vec<u8>>,
}

/// Rebuild a raw document from a hand-built media type by decoding its
/// `file_id`. Returns `None` when the id does not decode or carries no
/// media id, instead of inventing the missing facts.
fn rebuild_document(
    file_id: &str,
    date: Option<i32>,
    mime_type: Option<&str>,
    file_size: Option<i64>,
    thumbs: Option<&[Thumbnail]>,
    attributes: Vec<RawDocumentAttribute>,
) -> Option<RawDocument> {
    let decoded = FileId::decode(file_id).ok()?;
    Some(RawDocument::Document {
        id: decoded.media_id?,
        access_hash: decoded.access_hash?,
        file_reference: decoded.file_reference,
        date: date.unwrap_or_default(),
        mime_type: mime_type.unwrap_or_default().to_owned(),
        size: file_size.unwrap_or_default(),
        thumbs: thumbs.map(|thumbs| {
            thumbs
                .iter()
                .filter_map(Thumbnail::to_raw_size)
                .map(Box::new)
                .collect()
        }),
        video_thumbs: None,
        dc_id: decoded.dc_id,
        attributes: attributes.into_iter().map(Box::new).collect(),
    })
}

fn filename_attribute(file_name: Option<&String>) -> Vec<RawDocumentAttribute> {
    file_name
        .map(
            |file_name| RawDocumentAttribute::DocumentAttributeFilename {
                file_name: file_name.clone(),
            },
        )
        .into_iter()
        .collect()
}

/// One size of a photo or a file/sticker thumbnail, Kurigram's
/// `Thumbnail`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    pub file_id: String,
    pub file_unique_id: String,
    pub width: i32,
    pub height: i32,
    pub file_size: i32,
}

impl Thumbnail {
    #[allow(clippy::too_many_arguments)] // Mirrors the raw size constructor fields.
    fn from_size(
        file_type: FileType,
        dc_id: i32,
        media_id: i64,
        access_hash: i64,
        file_reference: &[u8],
        size_type: &str,
        width: i32,
        height: i32,
        file_size: i32,
    ) -> Self {
        let mut id = FileId::new(file_type, dc_id);
        id.media_id = Some(media_id);
        id.access_hash = Some(access_hash);
        id.file_reference.extend_from_slice(file_reference);
        id.thumbnail_source = Some(ThumbnailSource::Thumbnail);
        id.thumbnail_file_type = Some(file_type as i32);
        size_type.clone_into(&mut id.thumbnail_size);
        id.volume_id = Some(0);
        id.local_id = Some(0);
        Self {
            file_id: id.encode().expect("complete thumbnail file id encodes"),
            file_unique_id: encode_unique_id(media_id),
            width,
            height,
            file_size,
        }
    }

    /// Kurigram's `Thumbnail._parse` for a photo: every `PhotoSize`
    /// except the largest, which is the photo itself.
    #[must_use]
    pub fn parse_photo(raw: &RawPhoto) -> Option<Vec<Self>> {
        let RawPhoto::Photo {
            id,
            access_hash,
            file_reference,
            sizes,
            dc_id,
            ..
        } = raw
        else {
            return None;
        };
        let mut raw_thumbs: Vec<(&String, i32, i32, i32)> = sizes
            .iter()
            .filter_map(|size| match &**size {
                RawPhotoSize::PhotoSize { r#type, w, h, size } => Some((r#type, *w, *h, *size)),
                _ => None,
            })
            .collect();
        raw_thumbs.sort_by_key(|(_, w, h, _)| i64::from(*w) * i64::from(*h));
        raw_thumbs.pop();
        let thumbs: Vec<Self> = raw_thumbs
            .into_iter()
            .map(|(size_type, w, h, size)| {
                Self::from_size(
                    FileType::Photo,
                    *dc_id,
                    *id,
                    *access_hash,
                    file_reference,
                    size_type,
                    w,
                    h,
                    size,
                )
            })
            .collect();
        (!thumbs.is_empty()).then_some(thumbs)
    }

    /// Kurigram's `Thumbnail._parse` for a document.
    #[must_use]
    pub fn parse_document(raw: &RawDocument) -> Option<Vec<Self>> {
        let RawDocument::Document {
            id,
            access_hash,
            file_reference,
            thumbs,
            dc_id,
            ..
        } = raw
        else {
            return None;
        };
        let thumbs: Vec<Self> = thumbs
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter_map(|size| match &**size {
                RawPhotoSize::PhotoSize { r#type, w, h, size } => Some(Self::from_size(
                    FileType::Thumbnail,
                    *dc_id,
                    *id,
                    *access_hash,
                    file_reference,
                    r#type,
                    *w,
                    *h,
                    *size,
                )),
                _ => None,
            })
            .collect();
        (!thumbs.is_empty()).then_some(thumbs)
    }

    fn to_raw_size(&self) -> Option<RawPhotoSize> {
        let decoded = FileId::decode(&self.file_id).ok()?;
        Some(RawPhotoSize::PhotoSize {
            r#type: decoded.thumbnail_size,
            w: self.width,
            h: self.height,
            size: self.file_size,
        })
    }
}

/// A stripped thumbnail, Kurigram's `StrippedThumbnail`. The raw size
/// type letter Kurigram drops is kept so raw conversion loses nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrippedThumbnail {
    pub data: Vec<u8>,
    pub size_type: String,
}

impl StrippedThumbnail {
    #[must_use]
    pub fn from_raw(raw: &RawPhotoSize) -> Option<Self> {
        match raw {
            RawPhotoSize::PhotoStrippedSize { r#type, bytes } => Some(Self {
                data: bytes.clone(),
                size_type: r#type.clone(),
            }),
            _ => None,
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawPhotoSize {
        RawPhotoSize::PhotoStrippedSize {
            r#type: self.size_type.clone(),
            bytes: self.data.clone(),
        }
    }
}

/// Where a mask sticker sits on a face, Kurigram's `MaskPosition`. A
/// point value Kurigram's enum cannot name is kept in `raw_point`.
#[derive(Debug, Clone, PartialEq)]
pub struct MaskPosition {
    pub point: Option<MaskPointType>,
    pub raw_point: i32,
    pub x_shift: f64,
    pub y_shift: f64,
    pub scale: f64,
}

impl MaskPosition {
    #[must_use]
    pub fn from_raw(raw: &RawMaskCoords) -> Self {
        let RawMaskCoords::MaskCoords { n, x, y, zoom } = raw;
        Self {
            point: MaskPointType::ALL
                .iter()
                .copied()
                .find(|point| point.value() == *n),
            raw_point: *n,
            x_shift: *x,
            y_shift: *y,
            scale: *zoom,
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawMaskCoords {
        RawMaskCoords::MaskCoords {
            n: self.point.map_or(self.raw_point, MaskPointType::value),
            x: self.x_shift,
            y: self.y_shift,
            zoom: self.scale,
        }
    }
}

/// A file ready to be downloaded, Kurigram's `File`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub file_id: String,
    pub file_unique_id: String,
    pub file_size: Option<i64>,
}

/// A photo, Kurigram's `Photo`.
#[derive(Debug, Clone, PartialEq)]
pub struct Photo {
    pub file_id: String,
    pub file_unique_id: String,
    pub width: i32,
    pub height: i32,
    pub file_size: i32,
    /// Unix timestamp, as Kurigram's datetime surface is not built yet.
    pub date: i32,
    pub ttl_seconds: Option<i32>,
    pub thumbs: Option<Vec<Thumbnail>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPhoto>>,
}

impl Photo {
    /// Kurigram's `Photo._parse`. A photo whose sizes are all stripped
    /// or path sizes carries no real dimensions and yields `None`,
    /// exactly as Kurigram returns `None` there.
    #[must_use]
    pub fn from_raw(raw: RawPhoto, ttl_seconds: Option<i32>) -> Option<Self> {
        let RawPhoto::Photo {
            id,
            access_hash,
            file_reference,
            date,
            sizes,
            dc_id,
            ..
        } = &raw
        else {
            return None;
        };
        let mut photos: Vec<(String, i32, i32, i32)> = Vec::new();
        for size in sizes {
            match &**size {
                RawPhotoSize::PhotoSize { r#type, w, h, size } => {
                    photos.push((r#type.clone(), *w, *h, *size));
                }
                RawPhotoSize::PhotoSizeProgressive {
                    r#type,
                    w,
                    h,
                    sizes,
                } => photos.push((
                    r#type.clone(),
                    *w,
                    *h,
                    sizes.iter().copied().max().unwrap_or_default(),
                )),
                _ => {}
            }
        }
        photos.sort_by_key(|(_, w, h, _)| i64::from(*w) * i64::from(*h));
        let (main_type, width, height, file_size) = photos.pop()?;
        Some(Self {
            file_id: encode_photo_file_id(*dc_id, *id, *access_hash, file_reference, &main_type),
            file_unique_id: encode_unique_id(*id),
            width,
            height,
            file_size,
            date: *date,
            ttl_seconds,
            thumbs: Thumbnail::parse_photo(&raw),
            raw: Some(Box::new(raw)),
        })
    }

    /// Back to raw TL: the preserved constructor when present, else a
    /// rebuild from the exposed fields and the decoded `file_id`.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawPhoto> {
        if let Some(raw) = &self.raw {
            return Some((**raw).clone());
        }
        let decoded = FileId::decode(&self.file_id).ok()?;
        let mut sizes: Vec<Box<RawPhotoSize>> = self
            .thumbs
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter_map(Thumbnail::to_raw_size)
            .map(Box::new)
            .collect();
        sizes.push(Box::new(RawPhotoSize::PhotoSize {
            r#type: decoded.thumbnail_size,
            w: self.width,
            h: self.height,
            size: self.file_size,
        }));
        Some(RawPhoto::Photo {
            has_stickers: false,
            id: decoded.media_id?,
            access_hash: decoded.access_hash?,
            file_reference: decoded.file_reference,
            date: self.date,
            sizes,
            video_sizes: None,
            dc_id: decoded.dc_id,
        })
    }
}

/// A generic file, Kurigram's `Document`.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub file_id: String,
    pub file_unique_id: String,
    pub file_name: Option<String>,
    pub mime_type: Option<String>,
    pub file_size: Option<i64>,
    pub date: Option<i32>,
    pub thumbs: Option<Vec<Thumbnail>>,
    pub raw: Option<Box<RawDocument>>,
}

impl Document {
    #[must_use]
    pub fn from_raw(raw: RawDocument) -> Option<Self> {
        let core = document_core(&raw)?;
        Some(Self {
            file_id: core.file_id(FileType::Document),
            file_unique_id: encode_unique_id(core.id),
            file_name: core.file_name(),
            mime_type: Some(core.mime_type.clone()),
            file_size: Some(core.size),
            date: Some(core.date),
            thumbs: core.thumbs.clone(),
            raw: Some(Box::new(raw)),
        })
    }

    #[must_use]
    pub fn to_raw(&self) -> Option<RawDocument> {
        if let Some(raw) = &self.raw {
            return Some((**raw).clone());
        }
        rebuild_document(
            &self.file_id,
            self.date,
            self.mime_type.as_deref(),
            self.file_size,
            self.thumbs.as_deref(),
            filename_attribute(self.file_name.as_ref()),
        )
    }
}

/// An animation file, Kurigram's `Animation`.
#[derive(Debug, Clone, PartialEq)]
pub struct Animation {
    pub file_id: String,
    pub file_unique_id: String,
    pub width: i32,
    pub height: i32,
    pub duration: f64,
    pub file_name: Option<String>,
    pub mime_type: Option<String>,
    pub file_size: Option<i64>,
    pub date: Option<i32>,
    pub thumbs: Option<Vec<Thumbnail>>,
    pub raw: Option<Box<RawDocument>>,
}

impl Animation {
    /// Kurigram's `Animation._parse`. Missing video attributes yield
    /// Kurigram's zero width, height and duration.
    #[must_use]
    pub fn from_raw(raw: RawDocument) -> Option<Self> {
        let core = document_core(&raw)?;
        let video = core.video_attributes();
        Some(Self {
            file_id: core.file_id(FileType::Animation),
            file_unique_id: encode_unique_id(core.id),
            width: video.as_ref().map_or(0, |v| v.width),
            height: video.as_ref().map_or(0, |v| v.height),
            duration: video.as_ref().map_or(0.0, |v| v.duration),
            file_name: core.file_name(),
            mime_type: Some(core.mime_type.clone()),
            file_size: Some(core.size),
            date: Some(core.date),
            thumbs: core.thumbs.clone(),
            raw: Some(Box::new(raw)),
        })
    }

    /// Kurigram's `Animation._parse_chat_animation`: the largest video
    /// size of a chat photo, with Kurigram's zero duration and
    /// `video/mp4` mime type defaults.
    #[must_use]
    pub fn from_chat_photo(raw: &RawPhoto, file_name: Option<String>) -> Option<Self> {
        let RawPhoto::Photo {
            id,
            access_hash,
            file_reference,
            date,
            video_sizes,
            dc_id,
            ..
        } = raw
        else {
            return None;
        };
        let mut videos: Vec<(&String, i32, i32, i32)> = video_sizes
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter_map(|size| match &**size {
                RawVideoSize::VideoSize {
                    r#type, w, h, size, ..
                } => Some((r#type, *w, *h, *size)),
                _ => None,
            })
            .collect();
        videos.sort_by_key(|(_, w, h, _)| i64::from(*w) * i64::from(*h));
        let (main_type, width, height, file_size) = videos.pop()?;
        Some(Self {
            file_id: encode_photo_file_id(*dc_id, *id, *access_hash, file_reference, main_type),
            file_unique_id: encode_unique_id(*id),
            width,
            height,
            duration: 0.0,
            file_name,
            mime_type: Some("video/mp4".to_owned()),
            file_size: Some(i64::from(file_size)),
            date: Some(*date),
            thumbs: None,
            raw: None,
        })
    }

    #[must_use]
    pub fn to_raw(&self) -> Option<RawDocument> {
        if let Some(raw) = &self.raw {
            return Some((**raw).clone());
        }
        let mut attributes = vec![
            RawDocumentAttribute::DocumentAttributeAnimated,
            RawDocumentAttribute::DocumentAttributeVideo {
                round_message: false,
                supports_streaming: false,
                nosound: false,
                duration: self.duration,
                w: self.width,
                h: self.height,
                preload_prefix_size: None,
                video_start_ts: None,
                video_codec: None,
            },
        ];
        attributes.extend(filename_attribute(self.file_name.as_ref()));
        rebuild_document(
            &self.file_id,
            self.date,
            self.mime_type.as_deref(),
            self.file_size,
            self.thumbs.as_deref(),
            attributes,
        )
    }
}

/// An audio file, Kurigram's `Audio`.
#[derive(Debug, Clone, PartialEq)]
pub struct Audio {
    pub file_id: String,
    pub file_unique_id: String,
    pub duration: i32,
    pub performer: Option<String>,
    pub title: Option<String>,
    pub file_name: Option<String>,
    pub mime_type: Option<String>,
    pub file_size: Option<i64>,
    pub date: Option<i32>,
    pub thumbs: Option<Vec<Thumbnail>>,
    pub raw: Option<Box<RawDocument>>,
}

impl Audio {
    #[must_use]
    pub fn from_raw(raw: RawDocument) -> Option<Self> {
        let core = document_core(&raw)?;
        let audio = core.audio_attributes()?;
        Some(Self {
            file_id: core.file_id(FileType::Audio),
            file_unique_id: encode_unique_id(core.id),
            duration: audio.duration,
            performer: audio.performer,
            title: audio.title,
            file_name: core.file_name(),
            mime_type: Some(core.mime_type.clone()),
            file_size: Some(core.size),
            date: Some(core.date),
            thumbs: core.thumbs.clone(),
            raw: Some(Box::new(raw)),
        })
    }

    #[must_use]
    pub fn to_raw(&self) -> Option<RawDocument> {
        if let Some(raw) = &self.raw {
            return Some((**raw).clone());
        }
        let mut attributes = vec![RawDocumentAttribute::DocumentAttributeAudio {
            voice: false,
            duration: self.duration,
            title: self.title.clone(),
            performer: self.performer.clone(),
            waveform: None,
        }];
        attributes.extend(filename_attribute(self.file_name.as_ref()));
        rebuild_document(
            &self.file_id,
            self.date,
            self.mime_type.as_deref(),
            self.file_size,
            self.thumbs.as_deref(),
            attributes,
        )
    }
}

/// A voice note, Kurigram's `Voice`.
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    pub file_id: String,
    pub file_unique_id: String,
    pub duration: i32,
    pub waveform: Option<Vec<u8>>,
    pub mime_type: Option<String>,
    pub file_size: Option<i64>,
    pub date: Option<i32>,
    pub ttl_seconds: Option<i32>,
    pub raw: Option<Box<RawDocument>>,
}

impl Voice {
    #[must_use]
    pub fn from_raw(raw: RawDocument, ttl_seconds: Option<i32>) -> Option<Self> {
        let core = document_core(&raw)?;
        let audio = core.audio_attributes()?;
        Some(Self {
            file_id: core.file_id(FileType::Voice),
            file_unique_id: encode_unique_id(core.id),
            duration: audio.duration,
            waveform: audio.waveform,
            mime_type: Some(core.mime_type.clone()),
            file_size: Some(core.size),
            date: Some(core.date),
            ttl_seconds,
            raw: Some(Box::new(raw)),
        })
    }

    #[must_use]
    pub fn to_raw(&self) -> Option<RawDocument> {
        if let Some(raw) = &self.raw {
            return Some((**raw).clone());
        }
        rebuild_document(
            &self.file_id,
            self.date,
            self.mime_type.as_deref(),
            self.file_size,
            None,
            vec![RawDocumentAttribute::DocumentAttributeAudio {
                voice: true,
                duration: self.duration,
                title: None,
                performer: None,
                waveform: self.waveform.clone(),
            }],
        )
    }
}

/// A video file, Kurigram's `Video`.
#[derive(Debug, Clone, PartialEq)]
pub struct Video {
    pub file_id: String,
    pub file_unique_id: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub codec: Option<String>,
    pub duration: f64,
    pub file_name: Option<String>,
    pub mime_type: Option<String>,
    pub file_size: Option<i64>,
    pub supports_streaming: Option<bool>,
    pub ttl_seconds: Option<i32>,
    pub date: Option<i32>,
    pub thumbs: Option<Vec<Thumbnail>>,
    pub video_cover: Option<Box<Photo>>,
    pub video_start_timestamp: Option<i32>,
    pub alternative_videos: Option<Vec<Video>>,
    pub raw: Option<Box<RawDocument>>,
}

impl Video {
    /// Kurigram's `Video._parse`, with the cover, start timestamp and
    /// alternative documents the media constructor carries.
    #[must_use]
    pub fn from_raw(
        raw: RawDocument,
        ttl_seconds: Option<i32>,
        video_cover: Option<RawPhoto>,
        video_start_timestamp: Option<i32>,
        alternative_documents: Option<Vec<RawDocument>>,
    ) -> Option<Self> {
        let core = document_core(&raw)?;
        let video = core.video_attributes()?;
        let alternatives: Vec<Video> = alternative_documents
            .unwrap_or_default()
            .into_iter()
            .filter_map(|document| {
                let alt_core = document_core(&document)?;
                alt_core.video_attributes()?;
                Video::from_raw(document, None, None, None, None)
            })
            .collect();
        Some(Self {
            file_id: core.file_id(FileType::Video),
            file_unique_id: encode_unique_id(core.id),
            width: Some(video.width),
            height: Some(video.height),
            codec: video.codec,
            duration: video.duration,
            file_name: core.file_name(),
            mime_type: Some(core.mime_type.clone()),
            file_size: Some(core.size),
            supports_streaming: Some(video.supports_streaming),
            ttl_seconds,
            date: Some(core.date),
            thumbs: core.thumbs.clone(),
            video_cover: video_cover
                .and_then(|cover| Photo::from_raw(cover, None))
                .map(Box::new),
            video_start_timestamp,
            alternative_videos: (!alternatives.is_empty()).then_some(alternatives),
            raw: Some(Box::new(raw)),
        })
    }

    #[must_use]
    pub fn to_raw(&self) -> Option<RawDocument> {
        if let Some(raw) = &self.raw {
            return Some((**raw).clone());
        }
        let mut attributes = vec![RawDocumentAttribute::DocumentAttributeVideo {
            round_message: false,
            supports_streaming: self.supports_streaming.unwrap_or_default(),
            nosound: false,
            duration: self.duration,
            w: self.width.unwrap_or_default(),
            h: self.height.unwrap_or_default(),
            preload_prefix_size: None,
            video_start_ts: None,
            video_codec: self.codec.clone(),
        }];
        attributes.extend(filename_attribute(self.file_name.as_ref()));
        rebuild_document(
            &self.file_id,
            self.date,
            self.mime_type.as_deref(),
            self.file_size,
            self.thumbs.as_deref(),
            attributes,
        )
    }
}

/// A video note, Kurigram's `VideoNote`.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoNote {
    pub file_id: String,
    pub file_unique_id: String,
    pub length: i32,
    pub duration: f64,
    pub mime_type: Option<String>,
    pub file_size: Option<i64>,
    pub date: Option<i32>,
    pub ttl_seconds: Option<i32>,
    pub thumbs: Option<Vec<Thumbnail>>,
    pub raw: Option<Box<RawDocument>>,
}

impl VideoNote {
    #[must_use]
    pub fn from_raw(raw: RawDocument, ttl_seconds: Option<i32>) -> Option<Self> {
        let core = document_core(&raw)?;
        let video = core.video_attributes()?;
        Some(Self {
            file_id: core.file_id(FileType::VideoNote),
            file_unique_id: encode_unique_id(core.id),
            length: video.width,
            duration: video.duration,
            mime_type: Some(core.mime_type.clone()),
            file_size: Some(core.size),
            date: Some(core.date),
            ttl_seconds,
            thumbs: core.thumbs.clone(),
            raw: Some(Box::new(raw)),
        })
    }

    #[must_use]
    pub fn to_raw(&self) -> Option<RawDocument> {
        if let Some(raw) = &self.raw {
            return Some((**raw).clone());
        }
        rebuild_document(
            &self.file_id,
            self.date,
            self.mime_type.as_deref(),
            self.file_size,
            self.thumbs.as_deref(),
            vec![RawDocumentAttribute::DocumentAttributeVideo {
                round_message: true,
                supports_streaming: false,
                nosound: false,
                duration: self.duration,
                w: self.length,
                h: self.length,
                preload_prefix_size: None,
                video_start_ts: None,
                video_codec: None,
            }],
        )
    }
}

/// A sticker, Kurigram's `Sticker`. Kurigram annotates
/// `premium_animation` as an `Animation` but actually builds a
/// `Sticker` for it; the observable type is kept here.
#[derive(Debug, Clone, PartialEq)]
pub struct Sticker {
    pub file_id: String,
    pub file_unique_id: String,
    pub sticker_type: StickerType,
    pub width: i32,
    pub height: i32,
    pub is_animated: bool,
    pub is_video: bool,
    pub file_name: Option<String>,
    pub mime_type: Option<String>,
    pub file_size: Option<i64>,
    pub date: Option<i32>,
    pub emoji: Option<String>,
    /// Resolved by the client layer through a sticker-set invoke;
    /// never fetched or guessed here.
    pub set_name: Option<String>,
    pub premium_animation: Option<Box<Sticker>>,
    pub mask_position: Option<MaskPosition>,
    pub custom_emoji_id: Option<String>,
    pub needs_repainting: Option<bool>,
    pub thumbs: Option<Vec<Thumbnail>>,
    pub raw: Option<Box<RawDocument>>,
}

impl Sticker {
    /// Kurigram's `Sticker._parse` without the client sticker-set
    /// fetch. Width and height fall back to Kurigram's 512 when no
    /// image-size or video attribute is present.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One pass over every sticker attribute kind.
    pub fn from_raw(raw: RawDocument) -> Option<Self> {
        let core = document_core(&raw)?;
        let mut sticker_type = StickerType::Regular;
        let mut emoji = None;
        let mut mask_position = None;
        let mut custom_emoji_id = None;
        let mut needs_repainting = None;
        for attribute in &core.attributes {
            match attribute {
                RawDocumentAttribute::DocumentAttributeSticker {
                    mask,
                    alt,
                    mask_coords,
                    ..
                } => {
                    emoji = (!alt.is_empty()).then(|| alt.clone());
                    if *mask {
                        sticker_type = StickerType::Mask;
                        mask_position = mask_coords.as_deref().map(MaskPosition::from_raw);
                    }
                }
                RawDocumentAttribute::DocumentAttributeCustomEmoji {
                    text_color, alt, ..
                } => {
                    sticker_type = StickerType::CustomEmoji;
                    emoji = (!alt.is_empty()).then(|| alt.clone());
                    custom_emoji_id = Some(core.id.to_string());
                    needs_repainting = Some(*text_color);
                }
                _ => {}
            }
        }
        let image_size = core
            .attributes
            .iter()
            .find_map(|attribute| match attribute {
                RawDocumentAttribute::DocumentAttributeImageSize { w, h } => Some((*w, *h)),
                _ => None,
            });
        let video = core.video_attributes();
        let (width, height) = image_size
            .or_else(|| video.as_ref().map(|v| (v.width, v.height)))
            .unwrap_or((512, 512));
        let premium_animation = match &raw {
            RawDocument::Document {
                video_thumbs: Some(video_thumbs),
                ..
            } => {
                let mut videos: Vec<(&String, i32, i32, i32)> = video_thumbs
                    .iter()
                    .filter_map(|size| match &**size {
                        RawVideoSize::VideoSize {
                            r#type, w, h, size, ..
                        } => Some((r#type, *w, *h, *size)),
                        _ => None,
                    })
                    .collect();
                videos.sort_by_key(|(_, w, h, _)| i64::from(*w) * i64::from(*h));
                videos.pop().map(|(_, w, h, size)| {
                    Box::new(Sticker {
                        file_id: core.file_id(FileType::Sticker),
                        file_unique_id: encode_unique_id(core.id),
                        sticker_type,
                        width: w,
                        height: h,
                        is_animated: false,
                        is_video: false,
                        file_name: Some(format!("Mask{}", core.file_name().unwrap_or_default())),
                        mime_type: Some("application/x-tgsticker".to_owned()),
                        file_size: Some(i64::from(size)),
                        date: None,
                        emoji: None,
                        set_name: None,
                        premium_animation: None,
                        mask_position: None,
                        custom_emoji_id: None,
                        needs_repainting: None,
                        thumbs: None,
                        raw: None,
                    })
                })
            }
            _ => None,
        };
        Some(Self {
            file_id: core.file_id(FileType::Sticker),
            file_unique_id: encode_unique_id(core.id),
            sticker_type,
            width,
            height,
            is_animated: core.mime_type == "application/x-tgsticker",
            is_video: core.mime_type == "video/webm",
            file_name: core.file_name(),
            mime_type: Some(core.mime_type.clone()),
            file_size: Some(core.size),
            date: Some(core.date),
            emoji,
            set_name: None,
            premium_animation,
            mask_position,
            custom_emoji_id,
            needs_repainting,
            thumbs: core.thumbs.clone(),
            raw: Some(Box::new(raw)),
        })
    }

    #[must_use]
    pub fn to_raw(&self) -> Option<RawDocument> {
        if let Some(raw) = &self.raw {
            return Some((**raw).clone());
        }
        let mut attributes = vec![RawDocumentAttribute::DocumentAttributeImageSize {
            w: self.width,
            h: self.height,
        }];
        match self.sticker_type {
            StickerType::Mask => attributes.push(RawDocumentAttribute::DocumentAttributeSticker {
                mask: true,
                alt: self.emoji.clone().unwrap_or_default(),
                stickerset: Box::new(RawInputStickerSet::InputStickerSetEmpty),
                mask_coords: self.mask_position.as_ref().map(|p| Box::new(p.to_raw())),
            }),
            StickerType::CustomEmoji => {
                attributes.push(RawDocumentAttribute::DocumentAttributeCustomEmoji {
                    free: false,
                    text_color: self.needs_repainting.unwrap_or_default(),
                    alt: self.emoji.clone().unwrap_or_default(),
                    stickerset: Box::new(RawInputStickerSet::InputStickerSetEmpty),
                });
            }
            StickerType::Regular => {
                attributes.push(RawDocumentAttribute::DocumentAttributeSticker {
                    mask: false,
                    alt: self.emoji.clone().unwrap_or_default(),
                    stickerset: Box::new(RawInputStickerSet::InputStickerSetEmpty),
                    mask_coords: None,
                });
            }
        }
        attributes.extend(filename_attribute(self.file_name.as_ref()));
        rebuild_document(
            &self.file_id,
            self.date,
            self.mime_type.as_deref(),
            self.file_size,
            self.thumbs.as_deref(),
            attributes,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_document(attributes: Vec<RawDocumentAttribute>) -> RawDocument {
        RawDocument::Document {
            id: 4242,
            access_hash: 777,
            file_reference: vec![1, 2, 3],
            date: 1_700_000_000,
            mime_type: "video/mp4".to_owned(),
            size: 123_456,
            thumbs: Some(vec![Box::new(RawPhotoSize::PhotoSize {
                r#type: "m".to_owned(),
                w: 320,
                h: 240,
                size: 9_999,
            })]),
            video_thumbs: None,
            dc_id: 4,
            attributes: attributes.into_iter().map(Box::new).collect(),
        }
    }

    fn filename(name: &str) -> RawDocumentAttribute {
        RawDocumentAttribute::DocumentAttributeFilename {
            file_name: name.to_owned(),
        }
    }

    #[test]
    fn photo_picks_largest_size_and_keeps_thumbs() {
        let raw = RawPhoto::Photo {
            has_stickers: true,
            id: 99,
            access_hash: 55,
            file_reference: vec![9],
            date: 1_700_000_000,
            sizes: vec![
                Box::new(RawPhotoSize::PhotoStrippedSize {
                    r#type: "i".to_owned(),
                    bytes: vec![1, 2],
                }),
                Box::new(RawPhotoSize::PhotoSize {
                    r#type: "s".to_owned(),
                    w: 100,
                    h: 75,
                    size: 500,
                }),
                Box::new(RawPhotoSize::PhotoSize {
                    r#type: "m".to_owned(),
                    w: 320,
                    h: 240,
                    size: 1_000,
                }),
                Box::new(RawPhotoSize::PhotoSizeProgressive {
                    r#type: "y".to_owned(),
                    w: 1280,
                    h: 960,
                    sizes: vec![5_000, 8_000],
                }),
            ],
            video_sizes: None,
            dc_id: 2,
        };
        let photo = Photo::from_raw(raw.clone(), Some(60)).unwrap();
        assert_eq!(
            (photo.width, photo.height, photo.file_size),
            (1280, 960, 8_000)
        );
        assert_eq!(photo.ttl_seconds, Some(60));
        assert_eq!(photo.thumbs.as_ref().unwrap().len(), 1);
        assert_eq!(photo.to_raw().unwrap(), raw);
        let decoded = FileId::decode(&photo.file_id).unwrap();
        assert_eq!(decoded.media_id, Some(99));
        assert_eq!(decoded.thumbnail_size, "y");
    }

    #[test]
    fn photo_without_real_sizes_is_none() {
        let raw = RawPhoto::Photo {
            has_stickers: false,
            id: 1,
            access_hash: 2,
            file_reference: Vec::new(),
            date: 0,
            sizes: vec![Box::new(RawPhotoSize::PhotoStrippedSize {
                r#type: "i".to_owned(),
                bytes: vec![1],
            })],
            video_sizes: None,
            dc_id: 2,
        };
        assert!(Photo::from_raw(raw, None).is_none());
        assert!(Photo::from_raw(RawPhoto::PhotoEmpty { id: 1 }, None).is_none());
    }

    #[test]
    fn document_roundtrip_preserves_everything() {
        let raw = raw_document(vec![filename("report.pdf")]);
        let document = Document::from_raw(raw.clone()).unwrap();
        assert_eq!(document.file_name.as_deref(), Some("report.pdf"));
        assert_eq!(document.file_size, Some(123_456));
        assert_eq!(document.thumbs.as_ref().unwrap()[0].width, 320);
        assert_eq!(document.to_raw().unwrap(), raw);
    }

    #[test]
    fn hand_built_document_rebuilds_from_file_id() {
        let raw = raw_document(vec![filename("a.bin")]);
        let mut document = Document::from_raw(raw).unwrap();
        document.raw = None;
        let rebuilt = document.to_raw().unwrap();
        let reparsed = Document::from_raw(rebuilt).unwrap();
        assert_eq!(reparsed.file_id, document.file_id);
        assert_eq!(reparsed.file_name, document.file_name);
        assert_eq!(reparsed.thumbs, document.thumbs);
    }

    #[test]
    fn animation_defaults_and_fields() {
        let raw = raw_document(vec![
            RawDocumentAttribute::DocumentAttributeAnimated,
            filename("loop.gif"),
        ]);
        let animation = Animation::from_raw(raw.clone()).unwrap();
        assert_eq!((animation.width, animation.height), (0, 0));
        assert_eq!(animation.duration, 0.0);
        assert_eq!(animation.to_raw().unwrap(), raw);
    }

    #[test]
    fn audio_and_voice_fields() {
        let audio_raw = raw_document(vec![
            RawDocumentAttribute::DocumentAttributeAudio {
                voice: false,
                duration: 187,
                title: Some("Song".to_owned()),
                performer: Some("Singer".to_owned()),
                waveform: None,
            },
            filename("song.mp3"),
        ]);
        let audio = Audio::from_raw(audio_raw.clone()).unwrap();
        assert_eq!(audio.duration, 187);
        assert_eq!(audio.performer.as_deref(), Some("Singer"));
        assert_eq!(audio.to_raw().unwrap(), audio_raw);

        let voice_raw = raw_document(vec![RawDocumentAttribute::DocumentAttributeAudio {
            voice: true,
            duration: 12,
            title: None,
            performer: None,
            waveform: Some(vec![7, 8, 9]),
        }]);
        let voice = Voice::from_raw(voice_raw.clone(), Some(30)).unwrap();
        assert_eq!(voice.waveform.as_deref(), Some(&[7, 8, 9][..]));
        assert_eq!(voice.ttl_seconds, Some(30));
        assert_eq!(voice.to_raw().unwrap(), voice_raw);
    }

    #[test]
    fn video_fields_cover_and_alternatives() {
        let video_attribute = RawDocumentAttribute::DocumentAttributeVideo {
            round_message: false,
            supports_streaming: true,
            nosound: false,
            duration: 61.5,
            w: 1920,
            h: 1080,
            preload_prefix_size: None,
            video_start_ts: None,
            video_codec: Some("h264".to_owned()),
        };
        let raw = raw_document(vec![video_attribute.clone()]);
        let alternative = raw_document(vec![video_attribute]);
        let video =
            Video::from_raw(raw.clone(), None, None, Some(5), Some(vec![alternative])).unwrap();
        assert_eq!(video.width, Some(1920));
        assert_eq!(video.codec.as_deref(), Some("h264"));
        assert_eq!(video.supports_streaming, Some(true));
        assert_eq!(video.video_start_timestamp, Some(5));
        assert_eq!(video.alternative_videos.as_ref().unwrap().len(), 1);
        // No filename attribute: absent stays absent, never invented.
        assert_eq!(video.file_name, None);
        assert_eq!(video.to_raw().unwrap(), raw);
    }

    #[test]
    fn video_note_length_and_roundtrip() {
        let raw = raw_document(vec![RawDocumentAttribute::DocumentAttributeVideo {
            round_message: true,
            supports_streaming: false,
            nosound: false,
            duration: 9.25,
            w: 384,
            h: 384,
            preload_prefix_size: None,
            video_start_ts: None,
            video_codec: None,
        }]);
        let note = VideoNote::from_raw(raw.clone(), None).unwrap();
        assert_eq!(note.length, 384);
        assert_eq!(note.duration, 9.25);
        assert_eq!(note.to_raw().unwrap(), raw);
    }

    #[test]
    fn sticker_mask_custom_emoji_and_fallback_size() {
        let mask_raw = raw_document(vec![
            RawDocumentAttribute::DocumentAttributeSticker {
                mask: true,
                alt: "x".to_owned(),
                stickerset: Box::new(RawInputStickerSet::InputStickerSetID {
                    id: 10,
                    access_hash: 20,
                }),
                mask_coords: Some(Box::new(RawMaskCoords::MaskCoords {
                    n: 2,
                    x: 0.5,
                    y: -0.25,
                    zoom: 1.5,
                })),
            },
            RawDocumentAttribute::DocumentAttributeImageSize { w: 512, h: 256 },
        ]);
        let sticker = Sticker::from_raw(mask_raw.clone()).unwrap();
        assert_eq!(sticker.sticker_type, StickerType::Mask);
        assert_eq!((sticker.width, sticker.height), (512, 256));
        let position = sticker.mask_position.as_ref().unwrap();
        assert_eq!(position.point, Some(MaskPointType::Mouth));
        assert!(
            matches!(position.to_raw(), RawMaskCoords::MaskCoords { zoom, .. } if zoom.to_bits() == 1.5_f64.to_bits())
        );
        assert_eq!(sticker.set_name, None);
        assert_eq!(sticker.to_raw().unwrap(), mask_raw);

        let emoji_raw = raw_document(vec![RawDocumentAttribute::DocumentAttributeCustomEmoji {
            free: false,
            text_color: true,
            alt: "y".to_owned(),
            stickerset: Box::new(RawInputStickerSet::InputStickerSetEmpty),
        }]);
        let sticker = Sticker::from_raw(emoji_raw).unwrap();
        assert_eq!(sticker.sticker_type, StickerType::CustomEmoji);
        assert_eq!(sticker.custom_emoji_id.as_deref(), Some("4242"));
        assert_eq!(sticker.needs_repainting, Some(true));
        assert_eq!((sticker.width, sticker.height), (512, 512));
    }

    #[test]
    fn stripped_thumbnail_and_mask_position_roundtrip() {
        let raw = RawPhotoSize::PhotoStrippedSize {
            r#type: "i".to_owned(),
            bytes: vec![3, 4, 5],
        };
        let stripped = StrippedThumbnail::from_raw(&raw).unwrap();
        assert_eq!(stripped.to_raw(), raw);

        let unknown = MaskPosition::from_raw(&RawMaskCoords::MaskCoords {
            n: 99,
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        });
        assert_eq!(unknown.point, None);
        assert!(matches!(
            unknown.to_raw(),
            RawMaskCoords::MaskCoords { n: 99, .. }
        ));
    }

    #[test]
    fn empty_document_is_none() {
        assert!(Document::from_raw(RawDocument::DocumentEmpty { id: 1 }).is_none());
        assert!(Audio::from_raw(raw_document(vec![])).is_none());
    }
}
