//! Telegram `file_id` and `file_unique_id` encoding and decoding.
//!
//! This mirrors Kurigram's `pyrogram/file_id.py` at upstream `778ab4d`
//! byte for byte, including the document layout's extra version pair and
//! the pre-minor-32 photo layout with `volume_id` and `local_id`.
//!
//! Two upstream encode paths cannot roundtrip and are fixed at the root
//! here instead of copied: a web-location `FileId` (Kurigram writes a
//! media id its own decoder never reads, shifting the access hash) and a
//! web `FileUniqueId` (Kurigram packs the URL with a struct format that
//! truncates it). Both encode here in exactly the layout Kurigram's
//! decoders read, and the tests prove decode-then-encode identity on
//! vectors built in that layout. Every other path is proven against
//! vectors recorded from Kurigram's own encoder.

use std::fmt;

/// Minor version from which photo file ids carry neither `volume_id` nor
/// `local_id` outside the legacy thumbnail sources.
pub const NO_VOLUME_AND_LOCAL_ID_MINOR: i32 = 32;

const WEB_LOCATION_FLAG: i32 = 1 << 24;
const FILE_REFERENCE_FLAG: i32 = 1 << 25;
/// Largest accepted decoded `file_id`/`file_unique_id`, before and after
/// RLE expansion. Real ids are a few hundred bytes; the cap only stops
/// decompression bombs.
pub const MAX_DECODED_FILE_ID: usize = 64 * 1024;

/// Known file types, with Kurigram's values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum FileType {
    Thumbnail = 0,
    ChatPhoto = 1,
    Photo = 2,
    Voice = 3,
    Video = 4,
    Document = 5,
    Encrypted = 6,
    Temp = 7,
    Sticker = 8,
    Audio = 9,
    Animation = 10,
    EncryptedThumbnail = 11,
    Wallpaper = 12,
    VideoNote = 13,
    SecureRaw = 14,
    Secure = 15,
    Background = 16,
    DocumentAsFile = 17,
}

impl FileType {
    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Thumbnail,
        Self::ChatPhoto,
        Self::Photo,
        Self::Voice,
        Self::Video,
        Self::Document,
        Self::Encrypted,
        Self::Temp,
        Self::Sticker,
        Self::Audio,
        Self::Animation,
        Self::EncryptedThumbnail,
        Self::Wallpaper,
        Self::VideoNote,
        Self::SecureRaw,
        Self::Secure,
        Self::Background,
        Self::DocumentAsFile,
    ];

    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Thumbnail => "THUMBNAIL",
            Self::ChatPhoto => "CHAT_PHOTO",
            Self::Photo => "PHOTO",
            Self::Voice => "VOICE",
            Self::Video => "VIDEO",
            Self::Document => "DOCUMENT",
            Self::Encrypted => "ENCRYPTED",
            Self::Temp => "TEMP",
            Self::Sticker => "STICKER",
            Self::Audio => "AUDIO",
            Self::Animation => "ANIMATION",
            Self::EncryptedThumbnail => "ENCRYPTED_THUMBNAIL",
            Self::Wallpaper => "WALLPAPER",
            Self::VideoNote => "VIDEO_NOTE",
            Self::SecureRaw => "SECURE_RAW",
            Self::Secure => "SECURE",
            Self::Background => "BACKGROUND",
            Self::DocumentAsFile => "DOCUMENT_AS_FILE",
        }
    }

    /// Photo-like ids carry extra thumbnail-source info; the rest are
    /// documents, exactly Kurigram's `PHOTO_TYPES` split.
    #[must_use]
    pub const fn is_photo(self) -> bool {
        matches!(
            self,
            Self::Thumbnail
                | Self::ChatPhoto
                | Self::Photo
                | Self::Wallpaper
                | Self::EncryptedThumbnail
        )
    }

    const fn from_value(value: i32) -> Option<Self> {
        Some(match value {
            0 => Self::Thumbnail,
            1 => Self::ChatPhoto,
            2 => Self::Photo,
            3 => Self::Voice,
            4 => Self::Video,
            5 => Self::Document,
            6 => Self::Encrypted,
            7 => Self::Temp,
            8 => Self::Sticker,
            9 => Self::Audio,
            10 => Self::Animation,
            11 => Self::EncryptedThumbnail,
            12 => Self::Wallpaper,
            13 => Self::VideoNote,
            14 => Self::SecureRaw,
            15 => Self::Secure,
            16 => Self::Background,
            17 => Self::DocumentAsFile,
            _ => return None,
        })
    }
}

/// Known thumbnail sources, with `TDLib`'s `PhotoSizeSource` values as
/// Kurigram records them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ThumbnailSource {
    Legacy = 0,
    Thumbnail = 1,
    ChatPhotoSmall = 2,
    ChatPhotoBig = 3,
    StickerSetThumbnail = 4,
    FullLegacy = 5,
    ChatPhotoSmallLegacy = 6,
    ChatPhotoBigLegacy = 7,
    StickerSetThumbnailLegacy = 8,
    StickerSetThumbnailVersion = 9,
}

impl ThumbnailSource {
    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Legacy,
        Self::Thumbnail,
        Self::ChatPhotoSmall,
        Self::ChatPhotoBig,
        Self::StickerSetThumbnail,
        Self::FullLegacy,
        Self::ChatPhotoSmallLegacy,
        Self::ChatPhotoBigLegacy,
        Self::StickerSetThumbnailLegacy,
        Self::StickerSetThumbnailVersion,
    ];

    const fn from_value(value: i32) -> Option<Self> {
        Some(match value {
            0 => Self::Legacy,
            1 => Self::Thumbnail,
            2 => Self::ChatPhotoSmall,
            3 => Self::ChatPhotoBig,
            4 => Self::StickerSetThumbnail,
            5 => Self::FullLegacy,
            6 => Self::ChatPhotoSmallLegacy,
            7 => Self::ChatPhotoBigLegacy,
            8 => Self::StickerSetThumbnailLegacy,
            9 => Self::StickerSetThumbnailVersion,
            _ => return None,
        })
    }
}

/// Known file unique types, with Kurigram's values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum FileUniqueType {
    Web = 0,
    Photo = 1,
    Document = 2,
    Secure = 3,
    Encrypted = 4,
    Temp = 5,
}

impl FileUniqueType {
    const fn from_value(value: i32) -> Option<Self> {
        Some(match value {
            0 => Self::Web,
            1 => Self::Photo,
            2 => Self::Document,
            3 => Self::Secure,
            4 => Self::Encrypted,
            5 => Self::Temp,
            _ => return None,
        })
    }
}

/// A named `file_id` failure. Kurigram raises `ValueError` with the same
/// facts in the message; nothing here panics or guesses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileIdError {
    /// The string is not valid URL-safe base64.
    InvalidBase64,
    /// The decoded bytes end before a required field.
    Truncated,
    /// Unknown `file_type` value, with the original id.
    UnknownFileType { value: i32, file_id: String },
    /// Unknown `thumbnail_source` value, with the original id.
    UnknownThumbnailSource { value: i32, file_id: String },
    /// Unknown `file_unique_type` value, with the original id.
    UnknownFileUniqueType { value: i32, file_id: String },
    /// Kurigram has no decoder for this unique type.
    UnknownUniqueDecoder { value: i32, file_id: String },
    /// Kurigram has no encoder for this unique type.
    UnknownUniqueEncoder { value: i32 },
    /// A field the layout requires was not set.
    MissingField(&'static str),
    /// A version outside the byte range the trailing version bytes carry.
    VersionOutOfRange { major: i32, minor: i32 },
    /// A TL bytes/string value longer than the 3-byte length can carry.
    ValueTooLong,
    /// The decoded id expands past the accepted size cap.
    DecodedTooLong,
    /// A TL bytes length marker of 255, which TL reserves.
    InvalidBytesMarker,
    /// `thumbnail_size` is not exactly one character.
    InvalidThumbnailSize,
    /// The stored thumbnail size is not a valid character code.
    InvalidThumbnailSizeCode(i32),
}

impl fmt::Display for FileIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBase64 => write!(f, "invalid base64 in file_id"),
            Self::Truncated => write!(f, "truncated file_id"),
            Self::UnknownFileType { value, file_id } => {
                write!(f, "Unknown file_type {value} of file_id {file_id}")
            }
            Self::UnknownThumbnailSource { value, file_id } => {
                write!(f, "Unknown thumbnail_source {value} of file_id {file_id}")
            }
            Self::UnknownFileUniqueType { value, file_id } => {
                write!(
                    f,
                    "Unknown file_unique_type {value} of file_unique_id {file_id}"
                )
            }
            Self::UnknownUniqueDecoder { value, file_id } => {
                write!(
                    f,
                    "Unknown decoder for file_unique_type {value} of file_unique_id {file_id}"
                )
            }
            Self::UnknownUniqueEncoder { value } => {
                write!(f, "Unknown encoder for file_unique_type {value}")
            }
            Self::MissingField(name) => write!(f, "missing field {name} for file_id encode"),
            Self::VersionOutOfRange { major, minor } => {
                write!(
                    f,
                    "file_id version {major}.{minor} out of signed-byte range"
                )
            }
            Self::ValueTooLong => {
                write!(f, "value longer than 0xffffff bytes cannot be encoded")
            }
            Self::DecodedTooLong => write!(f, "decoded file_id exceeds the size cap"),
            Self::InvalidBytesMarker => write!(f, "reserved TL bytes length marker 255"),
            Self::InvalidThumbnailSize => {
                write!(f, "thumbnail_size must be exactly one character")
            }
            Self::InvalidThumbnailSizeCode(code) => {
                write!(f, "invalid thumbnail_size character code {code}")
            }
        }
    }
}

impl std::error::Error for FileIdError {}

/// A decoded Telegram `file_id`, field for field as Kurigram's `FileId`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileId {
    pub major: i32,
    pub minor: i32,
    pub file_type: FileType,
    pub dc_id: i32,
    pub file_reference: Vec<u8>,
    pub url: Option<String>,
    pub media_id: Option<i64>,
    pub access_hash: Option<i64>,
    pub volume_id: Option<i64>,
    pub thumbnail_source: Option<ThumbnailSource>,
    pub thumbnail_file_type: Option<i32>,
    pub thumbnail_size: String,
    pub secret: Option<i64>,
    pub local_id: Option<i32>,
    pub chat_id: Option<i64>,
    pub chat_access_hash: Option<i64>,
    pub sticker_set_id: Option<i64>,
    pub sticker_set_access_hash: Option<i64>,
    pub sticker_set_version: Option<i32>,
}

impl FileId {
    /// Kurigram's current major version.
    pub const MAJOR: i32 = 4;
    /// Kurigram's current minor version.
    pub const MINOR: i32 = 30;

    /// A file id of the given type on the given DC, at Kurigram's current
    /// version, with every other field absent.
    #[must_use]
    pub fn new(file_type: FileType, dc_id: i32) -> Self {
        Self {
            major: Self::MAJOR,
            minor: Self::MINOR,
            file_type,
            dc_id,
            file_reference: Vec::new(),
            url: None,
            media_id: None,
            access_hash: None,
            volume_id: None,
            thumbnail_source: None,
            thumbnail_file_type: None,
            thumbnail_size: String::new(),
            secret: None,
            local_id: None,
            chat_id: None,
            chat_access_hash: None,
            sticker_set_id: None,
            sticker_set_access_hash: None,
            sticker_set_version: None,
        }
    }

    /// Decode a `file_id` string, Kurigram's `FileId.decode`.
    ///
    /// # Errors
    /// A named [`FileIdError`] for invalid base64, truncation, or an
    /// unknown file type or thumbnail source.
    pub fn decode(file_id: &str) -> Result<Self, FileIdError> {
        let decoded = decode_bounded(file_id)?;
        let mut reader = Reader::new(&decoded);
        let major = i32::from(reader.last_byte()?);
        let (minor, body_len) = if major < 4 {
            (0, decoded.len() - 1)
        } else {
            if decoded.len() < 2 {
                return Err(FileIdError::Truncated);
            }
            (i32::from(decoded[decoded.len() - 2]), decoded.len() - 2)
        };
        reader.limit(body_len);

        let raw_file_type = reader.i32()?;
        let dc_id = reader.i32()?;
        let has_web_location = raw_file_type & WEB_LOCATION_FLAG != 0;
        let has_file_reference = raw_file_type & FILE_REFERENCE_FLAG != 0;
        let file_type_value = raw_file_type & !WEB_LOCATION_FLAG & !FILE_REFERENCE_FLAG;
        let file_type =
            FileType::from_value(file_type_value).ok_or_else(|| FileIdError::UnknownFileType {
                value: file_type_value,
                file_id: file_id.to_owned(),
            })?;

        let mut result = Self::new(file_type, dc_id);
        result.major = major;
        result.minor = minor;

        if has_web_location {
            result.url = Some(reader.tl_string()?);
            result.access_hash = Some(reader.i64()?);
            return Ok(result);
        }

        if has_file_reference {
            result.file_reference = reader.tl_bytes()?;
        }
        result.media_id = Some(reader.i64()?);
        result.access_hash = Some(reader.i64()?);

        if file_type.is_photo() {
            let has_volume_and_local_id = minor < NO_VOLUME_AND_LOCAL_ID_MINOR;
            let volume_id = if has_volume_and_local_id {
                Some(reader.i64()?)
            } else {
                None
            };
            let source_value = if major < 4 { 0 } else { reader.i32()? };
            let source = ThumbnailSource::from_value(source_value).ok_or_else(|| {
                FileIdError::UnknownThumbnailSource {
                    value: source_value,
                    file_id: file_id.to_owned(),
                }
            })?;
            result.thumbnail_source = Some(source);
            read_photo_tail(&mut reader, source, &mut result)?;
            if has_volume_and_local_id {
                result.volume_id = volume_id;
                result.local_id = Some(reader.i32()?);
            }
        }
        Ok(result)
    }

    /// Encode at this id's own version, Kurigram's `FileId.encode`.
    ///
    /// # Errors
    /// A named [`FileIdError`] when a field the layout requires is absent
    /// or the version is out of range.
    pub fn encode(&self) -> Result<String, FileIdError> {
        self.encode_with(self.major, self.minor)
    }

    /// Encode at an explicit version, Kurigram's `encode(major=, minor=)`.
    ///
    /// # Errors
    /// A named [`FileIdError`] when a field the layout requires is absent
    /// or the version is out of range.
    pub fn encode_with(&self, major: i32, minor: i32) -> Result<String, FileIdError> {
        if !(0..=255).contains(&major) || !(0..=255).contains(&minor) {
            return Err(FileIdError::VersionOutOfRange { major, minor });
        }
        let mut buffer = Vec::new();
        let mut file_type = self.file_type as i32;
        let has_url = self.url.is_some();
        if has_url {
            file_type |= WEB_LOCATION_FLAG;
        }
        if !self.file_reference.is_empty() {
            file_type |= FILE_REFERENCE_FLAG;
        }
        buffer.extend_from_slice(&file_type.to_le_bytes());
        buffer.extend_from_slice(&self.dc_id.to_le_bytes());

        if has_url {
            // The layout Kurigram's decoder reads: URL, then access hash.
            write_tl_bytes(
                &mut buffer,
                self.url.as_deref().unwrap_or_default().as_bytes(),
            )?;
            buffer.extend_from_slice(&required(self.access_hash, "access_hash")?.to_le_bytes());
            buffer.extend_from_slice(&[minor.to_le_bytes()[0], major.to_le_bytes()[0]]);
            return Ok(b64_encode(&rle_encode(&buffer)));
        }

        if !self.file_reference.is_empty() {
            write_tl_bytes(&mut buffer, &self.file_reference)?;
        }
        buffer.extend_from_slice(&required(self.media_id, "media_id")?.to_le_bytes());
        buffer.extend_from_slice(&required(self.access_hash, "access_hash")?.to_le_bytes());

        if self.file_type.is_photo() {
            let has_volume_and_local_id = minor < NO_VOLUME_AND_LOCAL_ID_MINOR;
            if has_volume_and_local_id {
                buffer.extend_from_slice(&required(self.volume_id, "volume_id")?.to_le_bytes());
            }
            if major >= 4 {
                let source = required(self.thumbnail_source, "thumbnail_source")?;
                buffer.extend_from_slice(&(source as i32).to_le_bytes());
            }
            write_photo_tail(&mut buffer, self)?;
            if has_volume_and_local_id {
                buffer.extend_from_slice(&required(self.local_id, "local_id")?.to_le_bytes());
            }
        } else if self.file_reference.is_empty() {
            // Kurigram's document layout carries the version pair twice:
            // once as int32s here, once as the trailing signed bytes. The
            // int32 pair is written only when no flag was ORed into the
            // type word, because Kurigram tests the flagged value against
            // its document-type set; the recorded vectors prove both.
            buffer.extend_from_slice(&minor.to_le_bytes());
            buffer.extend_from_slice(&major.to_le_bytes());
        }
        buffer.extend_from_slice(&[minor.to_le_bytes()[0], major.to_le_bytes()[0]]);
        Ok(b64_encode(&rle_encode(&buffer)))
    }
}

/// A decoded Telegram `file_unique_id`, as Kurigram's `FileUniqueId`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileUniqueId {
    pub file_unique_type: FileUniqueType,
    pub url: Option<String>,
    pub media_id: Option<i64>,
    pub volume_id: Option<i64>,
    pub local_id: Option<i32>,
}

impl FileUniqueId {
    /// A unique id of the given type with every other field absent.
    #[must_use]
    pub fn new(file_unique_type: FileUniqueType) -> Self {
        Self {
            file_unique_type,
            url: None,
            media_id: None,
            volume_id: None,
            local_id: None,
        }
    }

    /// Decode a `file_unique_id` string, Kurigram's `FileUniqueId.decode`.
    ///
    /// # Errors
    /// A named [`FileIdError`] for invalid base64, truncation, an unknown
    /// type, or a type Kurigram has no decoder for (secure, encrypted,
    /// temp).
    pub fn decode(file_unique_id: &str) -> Result<Self, FileIdError> {
        let decoded = decode_bounded(file_unique_id)?;
        let mut reader = Reader::new(&decoded);
        let value = reader.i32()?;
        let file_unique_type = FileUniqueType::from_value(value).ok_or_else(|| {
            FileIdError::UnknownFileUniqueType {
                value,
                file_id: file_unique_id.to_owned(),
            }
        })?;
        let mut result = Self::new(file_unique_type);
        match file_unique_type {
            FileUniqueType::Web => {
                result.url = Some(reader.tl_string()?);
                Ok(result)
            }
            FileUniqueType::Photo => {
                result.volume_id = Some(reader.i64()?);
                result.local_id = Some(reader.i32()?);
                reader.require_end()?;
                Ok(result)
            }
            FileUniqueType::Document => {
                result.media_id = Some(reader.i64()?);
                reader.require_end()?;
                Ok(result)
            }
            FileUniqueType::Secure | FileUniqueType::Encrypted | FileUniqueType::Temp => {
                Err(FileIdError::UnknownUniqueDecoder {
                    value,
                    file_id: file_unique_id.to_owned(),
                })
            }
        }
    }

    /// Encode, Kurigram's `FileUniqueId.encode`. The web layout is the one
    /// Kurigram's decoder reads; see the module note.
    ///
    /// # Errors
    /// A named [`FileIdError`] for a missing field or a type Kurigram has
    /// no encoder for (secure, encrypted, temp).
    pub fn encode(&self) -> Result<String, FileIdError> {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&(self.file_unique_type as i32).to_le_bytes());
        match self.file_unique_type {
            FileUniqueType::Web => {
                write_tl_bytes(
                    &mut buffer,
                    required(self.url.as_deref(), "url")?.as_bytes(),
                )?;
            }
            FileUniqueType::Photo => {
                buffer.extend_from_slice(&required(self.volume_id, "volume_id")?.to_le_bytes());
                buffer.extend_from_slice(&required(self.local_id, "local_id")?.to_le_bytes());
            }
            FileUniqueType::Document => {
                buffer.extend_from_slice(&required(self.media_id, "media_id")?.to_le_bytes());
            }
            FileUniqueType::Secure | FileUniqueType::Encrypted | FileUniqueType::Temp => {
                return Err(FileIdError::UnknownUniqueEncoder {
                    value: self.file_unique_type as i32,
                });
            }
        }
        Ok(b64_encode(&rle_encode(&buffer)))
    }
}

fn required<T>(value: Option<T>, name: &'static str) -> Result<T, FileIdError> {
    value.ok_or(FileIdError::MissingField(name))
}

fn read_photo_tail(
    reader: &mut Reader<'_>,
    source: ThumbnailSource,
    result: &mut FileId,
) -> Result<(), FileIdError> {
    match source {
        ThumbnailSource::Legacy => {
            result.secret = Some(reader.i64()?);
        }
        ThumbnailSource::Thumbnail => {
            result.thumbnail_file_type = Some(reader.i32()?);
            let code = reader.i32()?;
            let ch = u32::try_from(code)
                .ok()
                .and_then(char::from_u32)
                .ok_or(FileIdError::InvalidThumbnailSizeCode(code))?;
            result.thumbnail_size = ch.to_string();
        }
        ThumbnailSource::ChatPhotoSmall | ThumbnailSource::ChatPhotoBig => {
            result.chat_id = Some(reader.i64()?);
            result.chat_access_hash = Some(reader.i64()?);
        }
        ThumbnailSource::StickerSetThumbnail => {
            result.sticker_set_id = Some(reader.i64()?);
            result.sticker_set_access_hash = Some(reader.i64()?);
        }
        ThumbnailSource::FullLegacy => {
            result.volume_id = Some(reader.i64()?);
            result.secret = Some(reader.i64()?);
            result.local_id = Some(reader.i32()?);
        }
        ThumbnailSource::ChatPhotoSmallLegacy | ThumbnailSource::ChatPhotoBigLegacy => {
            result.chat_id = Some(reader.i64()?);
            result.chat_access_hash = Some(reader.i64()?);
            result.volume_id = Some(reader.i64()?);
            result.local_id = Some(reader.i32()?);
        }
        ThumbnailSource::StickerSetThumbnailLegacy => {
            result.sticker_set_id = Some(reader.i64()?);
            result.sticker_set_access_hash = Some(reader.i64()?);
            result.volume_id = Some(reader.i64()?);
            result.local_id = Some(reader.i32()?);
        }
        ThumbnailSource::StickerSetThumbnailVersion => {
            result.sticker_set_id = Some(reader.i64()?);
            result.sticker_set_access_hash = Some(reader.i64()?);
            result.sticker_set_version = Some(reader.i32()?);
        }
    }
    Ok(())
}

fn write_photo_tail(buffer: &mut Vec<u8>, file_id: &FileId) -> Result<(), FileIdError> {
    // Before major 4 there is no source tag on the wire and Kurigram
    // writes the legacy tail; a missing source means the same here.
    match file_id.thumbnail_source.unwrap_or(ThumbnailSource::Legacy) {
        ThumbnailSource::Legacy => {
            buffer.extend_from_slice(&required(file_id.secret, "secret")?.to_le_bytes());
        }
        ThumbnailSource::Thumbnail => {
            buffer.extend_from_slice(
                &required(file_id.thumbnail_file_type, "thumbnail_file_type")?.to_le_bytes(),
            );
            let mut chars = file_id.thumbnail_size.chars();
            let ch = chars.next().ok_or(FileIdError::InvalidThumbnailSize)?;
            if chars.next().is_some() {
                return Err(FileIdError::InvalidThumbnailSize);
            }
            let code = i32::try_from(ch as u32).map_err(|_| FileIdError::InvalidThumbnailSize)?;
            buffer.extend_from_slice(&code.to_le_bytes());
        }
        ThumbnailSource::ChatPhotoSmall | ThumbnailSource::ChatPhotoBig => {
            buffer.extend_from_slice(&required(file_id.chat_id, "chat_id")?.to_le_bytes());
            buffer.extend_from_slice(
                &required(file_id.chat_access_hash, "chat_access_hash")?.to_le_bytes(),
            );
        }
        ThumbnailSource::StickerSetThumbnail => {
            buffer.extend_from_slice(
                &required(file_id.sticker_set_id, "sticker_set_id")?.to_le_bytes(),
            );
            buffer.extend_from_slice(
                &required(file_id.sticker_set_access_hash, "sticker_set_access_hash")?
                    .to_le_bytes(),
            );
        }
        ThumbnailSource::FullLegacy => {
            buffer.extend_from_slice(&required(file_id.volume_id, "volume_id")?.to_le_bytes());
            buffer.extend_from_slice(&required(file_id.secret, "secret")?.to_le_bytes());
            buffer.extend_from_slice(&required(file_id.local_id, "local_id")?.to_le_bytes());
        }
        ThumbnailSource::ChatPhotoSmallLegacy | ThumbnailSource::ChatPhotoBigLegacy => {
            buffer.extend_from_slice(&required(file_id.chat_id, "chat_id")?.to_le_bytes());
            buffer.extend_from_slice(
                &required(file_id.chat_access_hash, "chat_access_hash")?.to_le_bytes(),
            );
            buffer.extend_from_slice(&required(file_id.volume_id, "volume_id")?.to_le_bytes());
            buffer.extend_from_slice(&required(file_id.local_id, "local_id")?.to_le_bytes());
        }
        ThumbnailSource::StickerSetThumbnailLegacy => {
            buffer.extend_from_slice(
                &required(file_id.sticker_set_id, "sticker_set_id")?.to_le_bytes(),
            );
            buffer.extend_from_slice(
                &required(file_id.sticker_set_access_hash, "sticker_set_access_hash")?
                    .to_le_bytes(),
            );
            buffer.extend_from_slice(&required(file_id.volume_id, "volume_id")?.to_le_bytes());
            buffer.extend_from_slice(&required(file_id.local_id, "local_id")?.to_le_bytes());
        }
        ThumbnailSource::StickerSetThumbnailVersion => {
            buffer.extend_from_slice(
                &required(file_id.sticker_set_id, "sticker_set_id")?.to_le_bytes(),
            );
            buffer.extend_from_slice(
                &required(file_id.sticker_set_access_hash, "sticker_set_access_hash")?
                    .to_le_bytes(),
            );
            buffer.extend_from_slice(
                &required(file_id.sticker_set_version, "sticker_set_version")?.to_le_bytes(),
            );
        }
    }
    Ok(())
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    end: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            end: data.len(),
        }
    }

    fn limit(&mut self, end: usize) {
        self.end = end;
    }

    fn last_byte(&self) -> Result<u8, FileIdError> {
        self.data.last().copied().ok_or(FileIdError::Truncated)
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], FileIdError> {
        let end = self
            .pos
            .checked_add(count)
            .filter(|end| *end <= self.end)
            .ok_or(FileIdError::Truncated)?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn i32(&mut self) -> Result<i32, FileIdError> {
        Ok(i32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }

    fn i64(&mut self) -> Result<i64, FileIdError> {
        Ok(i64::from_le_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        ))
    }

    fn tl_bytes(&mut self) -> Result<Vec<u8>, FileIdError> {
        let first = self.take(1)?[0];
        if first == 255 {
            return Err(FileIdError::InvalidBytesMarker);
        }
        let (length, padding) = if first == 254 {
            let raw = self.take(3)?;
            let length = usize::from(raw[0]) | usize::from(raw[1]) << 8 | usize::from(raw[2]) << 16;
            (length, (4 - length % 4) % 4)
        } else {
            let length = usize::from(first);
            (length, (3 - length % 4) % 4)
        };
        let value = self.take(length)?.to_vec();
        self.take(padding)?;
        Ok(value)
    }

    fn tl_string(&mut self) -> Result<String, FileIdError> {
        // Kurigram decodes with errors="replace".
        Ok(String::from_utf8_lossy(&self.tl_bytes()?).into_owned())
    }

    fn require_end(&self) -> Result<(), FileIdError> {
        if self.pos == self.end {
            Ok(())
        } else {
            Err(FileIdError::Truncated)
        }
    }
}

fn write_tl_bytes(buffer: &mut Vec<u8>, value: &[u8]) -> Result<(), FileIdError> {
    if value.len() > 0x00ff_ffff {
        return Err(FileIdError::ValueTooLong);
    }
    if value.len() <= 253 {
        buffer.push(u8::try_from(value.len()).unwrap_or(253));
        buffer.extend_from_slice(value);
        buffer.resize(buffer.len() + (4 - (value.len() + 1) % 4) % 4, 0);
    } else {
        buffer.push(254);
        buffer.extend_from_slice(&value.len().to_le_bytes()[..3]);
        buffer.extend_from_slice(value);
        buffer.resize(buffer.len() + (4 - value.len() % 4) % 4, 0);
    }
    Ok(())
}

/// Zero-value RLE encoding, Kurigram's `rle_encode`.
#[must_use]
pub fn rle_encode(data: &[u8]) -> Vec<u8> {
    let mut result = Vec::new();
    let mut zeros = 0usize;
    for &byte in data {
        if byte == 0 {
            zeros += 1;
        } else {
            while zeros > 0 {
                let run = zeros.min(255);
                result.push(0);
                result.push(u8::try_from(run).unwrap_or(u8::MAX));
                zeros -= run;
            }
            result.push(byte);
        }
    }
    while zeros > 0 {
        let run = zeros.min(255);
        result.push(0);
        result.push(u8::try_from(run).unwrap_or(u8::MAX));
        zeros -= run;
    }
    result
}

/// Zero-value RLE decoding, Kurigram's `rle_decode`, bounded to
/// [`MAX_DECODED_FILE_ID`] bytes of output.
///
/// # Errors
/// [`FileIdError::DecodedTooLong`] when the expansion exceeds the cap.
pub fn rle_decode(data: &[u8]) -> Result<Vec<u8>, FileIdError> {
    rle_decode_bounded(data, MAX_DECODED_FILE_ID)
}

/// Zero-value RLE decoding with an explicit output cap.
///
/// # Errors
/// [`FileIdError::DecodedTooLong`] when the expansion exceeds `max_len`.
pub fn rle_decode_bounded(data: &[u8], max_len: usize) -> Result<Vec<u8>, FileIdError> {
    let mut result = Vec::new();
    let mut zero = false;
    for &byte in data {
        if byte == 0 {
            zero = true;
            continue;
        }
        let added = if zero { usize::from(byte) } else { 1 };
        if result
            .len()
            .checked_add(added)
            .is_none_or(|len| len > max_len)
        {
            return Err(FileIdError::DecodedTooLong);
        }
        if zero {
            result.resize(result.len() + added, 0);
            zero = false;
        } else {
            result.push(byte);
        }
    }
    Ok(result)
}

fn decode_bounded(file_id: &str) -> Result<Vec<u8>, FileIdError> {
    if file_id.len() > MAX_DECODED_FILE_ID {
        return Err(FileIdError::DecodedTooLong);
    }
    let raw = b64_decode(file_id)?;
    if raw.len() > MAX_DECODED_FILE_ID {
        return Err(FileIdError::DecodedTooLong);
    }
    rle_decode(&raw)
}

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// URL-safe base64 without padding, Kurigram's `b64_encode`.
#[must_use]
pub fn b64_encode(data: &[u8]) -> String {
    let mut result = String::new();
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2]);
        result.push(B64_ALPHABET[(n >> 18) as usize & 63] as char);
        result.push(B64_ALPHABET[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            result.push(B64_ALPHABET[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            result.push(B64_ALPHABET[n as usize & 63] as char);
        }
    }
    result
}

/// URL-safe base64 without padding, Kurigram's `b64_decode`.
///
/// # Errors
/// [`FileIdError::InvalidBase64`] for a character outside the alphabet or
/// an impossible length.
pub fn b64_decode(data: &str) -> Result<Vec<u8>, FileIdError> {
    let bytes = data.trim_end_matches('=').as_bytes();
    if bytes.len() % 4 == 1 {
        return Err(FileIdError::InvalidBase64);
    }
    let mut values = Vec::with_capacity(bytes.len());
    for &byte in bytes {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return Err(FileIdError::InvalidBase64),
        };
        values.push(value);
    }
    let mut result = Vec::new();
    for chunk in values.chunks(4) {
        let mut n = 0u32;
        for (index, &value) in chunk.iter().enumerate() {
            n |= u32::from(value) << (18 - 6 * index);
        }
        result.push(u8::try_from((n >> 16) & 0xff).unwrap_or(0));
        if chunk.len() > 2 {
            result.push(u8::try_from((n >> 8) & 0xff).unwrap_or(0));
        }
        if chunk.len() > 3 {
            result.push(u8::try_from(n & 0xff).unwrap_or(0));
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Vectors recorded from Kurigram's own encoder at 778ab4d.
    fn document(file_type: FileType) -> FileId {
        let mut id = FileId::new(file_type, 4);
        id.media_id = Some(1_234_567_890_123);
        id.access_hash = Some(-9_876_543_210_987);
        id.file_reference = vec![1, 2, 0, 3];
        id
    }

    #[test]
    fn document_types_match_kurigram_vectors() {
        let vectors = [
            (
                FileType::Voice,
                "AwACAgQAAwQBAgABAwADywT7cR8BAAIVeiZwBPf__x4E",
            ),
            (
                FileType::Video,
                "BAACAgQAAwQBAgABAwADywT7cR8BAAIVeiZwBPf__x4E",
            ),
            (
                FileType::Document,
                "BQACAgQAAwQBAgABAwADywT7cR8BAAIVeiZwBPf__x4E",
            ),
            (
                FileType::Encrypted,
                "BgACAgQAAwQBAgABAwADywT7cR8BAAIVeiZwBPf__x4E",
            ),
            (
                FileType::Temp,
                "BwACAgQAAwQBAgABAwADywT7cR8BAAIVeiZwBPf__x4E",
            ),
            (
                FileType::Sticker,
                "CAACAgQAAwQBAgABAwADywT7cR8BAAIVeiZwBPf__x4E",
            ),
            (
                FileType::Audio,
                "CQACAgQAAwQBAgABAwADywT7cR8BAAIVeiZwBPf__x4E",
            ),
            (
                FileType::Animation,
                "CgACAgQAAwQBAgABAwADywT7cR8BAAIVeiZwBPf__x4E",
            ),
            (
                FileType::VideoNote,
                "DQACAgQAAwQBAgABAwADywT7cR8BAAIVeiZwBPf__x4E",
            ),
            (
                FileType::SecureRaw,
                "DgACAgQAAwQBAgABAwADywT7cR8BAAIVeiZwBPf__x4E",
            ),
            (
                FileType::Secure,
                "DwACAgQAAwQBAgABAwADywT7cR8BAAIVeiZwBPf__x4E",
            ),
            (
                FileType::Background,
                "EAACAgQAAwQBAgABAwADywT7cR8BAAIVeiZwBPf__x4E",
            ),
            (
                FileType::DocumentAsFile,
                "EQACAgQAAwQBAgABAwADywT7cR8BAAIVeiZwBPf__x4E",
            ),
        ];
        for (file_type, vector) in vectors {
            let id = document(file_type);
            assert_eq!(id.encode().unwrap(), vector, "{}", file_type.name());
            assert_eq!(FileId::decode(vector).unwrap(), id, "{}", file_type.name());
        }
    }

    #[test]
    fn document_without_reference_matches_kurigram() {
        let mut id = FileId::new(FileType::Video, 2);
        id.media_id = Some(42);
        id.access_hash = Some(43);
        assert_eq!(id.encode().unwrap(), "BAADAgADKgAHKwAHHgADBAADHgQ");
        assert_eq!(FileId::decode("BAADAgADKgAHKwAHHgADBAADHgQ").unwrap(), id);
    }

    fn photo(minor: i32, source: ThumbnailSource) -> FileId {
        let mut id = FileId::new(FileType::Photo, 4);
        id.minor = minor;
        id.media_id = Some(555);
        id.access_hash = Some(666);
        id.volume_id = Some(777);
        id.local_id = Some(888);
        id.thumbnail_source = Some(source);
        id.secret = Some(999);
        id.thumbnail_file_type = Some(2);
        id.thumbnail_size = "m".to_owned();
        id.chat_id = Some(111);
        id.chat_access_hash = Some(222);
        id.sticker_set_id = Some(333);
        id.sticker_set_access_hash = Some(444);
        id.sticker_set_version = Some(3);
        id.file_reference = b"ref".to_vec();
        id
    }

    #[test]
    fn photo_sources_match_kurigram_vectors_both_layouts() {
        let minor30 = [
            "AgACAgQAAwNyZWYrAgAGmgIABgkDAArnAwAGeAMAAh4E",
            "AgACAgQAAwNyZWYrAgAGmgIABgkDAAYBAAMCAANtAAN4AwACHgQ",
            "AgACAgQAAwNyZWYrAgAGmgIABgkDAAYCAANvAAfeAAd4AwACHgQ",
            "AgACAgQAAwNyZWYrAgAGmgIABgkDAAYDAANvAAfeAAd4AwACHgQ",
            "AgACAgQAAwNyZWYrAgAGmgIABgkDAAYEAANNAQAGvAEABngDAAIeBA",
            "AgACAgQAAwNyZWYrAgAGmgIABgkDAAYFAAMJAwAG5wMABngDAAJ4AwACHgQ",
            "AgACAgQAAwNyZWYrAgAGmgIABgkDAAYGAANvAAfeAAcJAwAGeAMAAngDAAIeBA",
            "AgACAgQAAwNyZWYrAgAGmgIABgkDAAYHAANvAAfeAAcJAwAGeAMAAngDAAIeBA",
            "AgACAgQAAwNyZWYrAgAGmgIABgkDAAYIAANNAQAGvAEABgkDAAZ4AwACeAMAAh4E",
            "AgACAgQAAwNyZWYrAgAGmgIABgkDAAYJAANNAQAGvAEABgMAA3gDAAIeBA",
        ];
        let minor32 = [
            "AgACAgQAAwNyZWYrAgAGmgIACucDAAYgBA",
            "AgACAgQAAwNyZWYrAgAGmgIABgEAAwIAA20AAyAE",
            "AgACAgQAAwNyZWYrAgAGmgIABgIAA28AB94AByAE",
            "AgACAgQAAwNyZWYrAgAGmgIABgMAA28AB94AByAE",
            "AgACAgQAAwNyZWYrAgAGmgIABgQAA00BAAa8AQAGIAQ",
            "AgACAgQAAwNyZWYrAgAGmgIABgUAAwkDAAbnAwAGeAMAAiAE",
            "AgACAgQAAwNyZWYrAgAGmgIABgYAA28AB94ABwkDAAZ4AwACIAQ",
            "AgACAgQAAwNyZWYrAgAGmgIABgcAA28AB94ABwkDAAZ4AwACIAQ",
            "AgACAgQAAwNyZWYrAgAGmgIABggAA00BAAa8AQAGCQMABngDAAIgBA",
            "AgACAgQAAwNyZWYrAgAGmgIABgkAA00BAAa8AQAGAwADIAQ",
        ];
        for (index, &source) in ThumbnailSource::ALL.iter().enumerate() {
            for (minor, vector) in [(30, minor30[index]), (32, minor32[index])] {
                let id = photo(minor, source);
                assert_eq!(id.encode().unwrap(), vector, "{source:?} minor {minor}");
                let decoded = FileId::decode(vector).unwrap();
                assert_eq!(
                    decoded.encode().unwrap(),
                    vector,
                    "{source:?} minor {minor}"
                );
                assert_eq!(decoded.thumbnail_source, Some(source));
                assert_eq!(decoded.media_id, Some(555));
                assert_eq!(decoded.file_reference, b"ref");
            }
        }
    }

    #[test]
    fn photo_types_match_kurigram_vectors() {
        let vectors = [
            (
                FileType::Thumbnail,
                "AAQBAAMKAAcUAAceAAcDAAMyAAc8AAcoAAMeBA",
            ),
            (
                FileType::ChatPhoto,
                "AQADAQADCgAHFAAHHgAHAwADMgAHPAAHKAADHgQ",
            ),
            (
                FileType::Wallpaper,
                "DAADAQADCgAHFAAHHgAHAwADMgAHPAAHKAADHgQ",
            ),
            (
                FileType::EncryptedThumbnail,
                "CwADAQADCgAHFAAHHgAHAwADMgAHPAAHKAADHgQ",
            ),
        ];
        for (file_type, vector) in vectors {
            let mut id = FileId::new(file_type, 1);
            id.media_id = Some(10);
            id.access_hash = Some(20);
            id.volume_id = Some(30);
            id.local_id = Some(40);
            id.thumbnail_source = Some(ThumbnailSource::ChatPhotoBig);
            id.chat_id = Some(50);
            id.chat_access_hash = Some(60);
            assert_eq!(id.encode().unwrap(), vector, "{}", file_type.name());
            assert_eq!(FileId::decode(vector).unwrap(), id);
        }
    }

    #[test]
    fn major_three_layouts_match_kurigram() {
        let mut photo_id = FileId::new(FileType::Photo, 4);
        photo_id.major = 3;
        photo_id.minor = 0;
        photo_id.media_id = Some(555);
        photo_id.access_hash = Some(666);
        photo_id.volume_id = Some(777);
        photo_id.local_id = Some(888);
        photo_id.thumbnail_source = Some(ThumbnailSource::Legacy);
        photo_id.secret = Some(999);
        assert_eq!(
            photo_id.encode().unwrap(),
            "AgADBAADKwIABpoCAAYJAwAG5wMABngDAAMD"
        );
        assert_eq!(
            FileId::decode("AgADBAADKwIABpoCAAYJAwAG5wMABngDAAMD").unwrap(),
            photo_id
        );

        let mut doc = FileId::new(FileType::Document, 4);
        doc.major = 3;
        doc.minor = 0;
        doc.media_id = Some(555);
        doc.access_hash = Some(666);
        assert_eq!(doc.encode().unwrap(), "BQADBAADKwIABpoCAAoDAAQD");
        assert_eq!(FileId::decode("BQADBAADKwIABpoCAAoDAAQD").unwrap(), doc);
    }

    #[test]
    fn recorded_real_photo_id_roundtrips() {
        // The id Kurigram's own comment records, minor 54 layout.
        let vector =
            "AgACAgIAAxkBAAIENGfeY4AfRquwTL2LpDrzqvFMVNt_AAIG9DEbXX3wSq3oI7t_PqQGAQADAgADbQADNgQ";
        let decoded = FileId::decode(vector).unwrap();
        assert_eq!(decoded.major, 4);
        assert_eq!(decoded.minor, 54);
        assert_eq!(decoded.file_type, FileType::Photo);
        assert_eq!(decoded.dc_id, 2);
        assert_eq!(decoded.media_id, Some(5_399_953_792_058_913_798));
        assert_eq!(decoded.access_hash, Some(478_576_178_729_576_621));
        assert_eq!(decoded.thumbnail_source, Some(ThumbnailSource::Thumbnail));
        assert_eq!(decoded.thumbnail_file_type, Some(2));
        assert_eq!(decoded.thumbnail_size, "m");
        assert_eq!(decoded.encode().unwrap(), vector);
    }

    #[test]
    fn web_location_uses_the_layout_the_decoder_reads() {
        let vector = "BQACAQUAAxlodHRwczovL2V4YW1wbGUuY29tL2EuanBnAAIJAwAGHgQ";
        let decoded = FileId::decode(vector).unwrap();
        assert_eq!(decoded.url.as_deref(), Some("https://example.com/a.jpg"));
        assert_eq!(decoded.access_hash, Some(777));
        assert_eq!(decoded.media_id, None);
        assert_eq!(decoded.encode().unwrap(), vector);
    }

    #[test]
    fn unique_ids_match_kurigram_and_roundtrip() {
        let mut photo = FileUniqueId::new(FileUniqueType::Photo);
        photo.volume_id = Some(123_456);
        photo.local_id = Some(789);
        assert_eq!(photo.encode().unwrap(), "AQADQOIBAAUVAwAC");
        assert_eq!(FileUniqueId::decode("AQADQOIBAAUVAwAC").unwrap(), photo);

        let mut doc = FileUniqueId::new(FileUniqueType::Document);
        doc.media_id = Some(987_654_321);
        assert_eq!(doc.encode().unwrap(), "AgADsWjeOgAE");
        assert_eq!(FileUniqueId::decode("AgADsWjeOgAE").unwrap(), doc);

        let web = "AAQVaHR0cHM6Ly9leGFtcGxlLmNvbS94AAI";
        let decoded = FileUniqueId::decode(web).unwrap();
        assert_eq!(decoded.url.as_deref(), Some("https://example.com/x"));
        assert_eq!(decoded.encode().unwrap(), web);
    }

    #[test]
    fn decode_errors_are_named() {
        assert_eq!(
            FileId::decode("YwADBAADAQAHAgAHHgQ"),
            Err(FileIdError::UnknownFileType {
                value: 99,
                file_id: "YwADBAADAQAHAgAHHgQ".to_owned(),
            })
        );
        assert_eq!(
            FileId::decode("AgADBAADKwIABpoCAAYJAwAGYwAD5wMABngDAAIeBA"),
            Err(FileIdError::UnknownThumbnailSource {
                value: 99,
                file_id: "AgADBAADKwIABpoCAAYJAwAGYwAD5wMABngDAAIeBA".to_owned(),
            })
        );
        assert_eq!(FileId::decode(""), Err(FileIdError::Truncated));
        assert_eq!(FileId::decode("!!!"), Err(FileIdError::InvalidBase64));
        assert_eq!(FileId::decode("Ag"), Err(FileIdError::Truncated));
        assert!(matches!(
            FileUniqueId::decode("AwAD"),
            Err(FileIdError::UnknownUniqueDecoder { value: 3, .. })
        ));
    }

    #[test]
    fn encode_errors_are_named() {
        let id = FileId::new(FileType::Document, 4);
        assert_eq!(id.encode(), Err(FileIdError::MissingField("media_id")));
        let mut id = document(FileType::Document);
        id.major = 300;
        assert_eq!(
            id.encode(),
            Err(FileIdError::VersionOutOfRange {
                major: 300,
                minor: 30,
            })
        );
        let secure = FileUniqueId::new(FileUniqueType::Secure);
        assert_eq!(
            secure.encode(),
            Err(FileIdError::UnknownUniqueEncoder { value: 3 })
        );
    }

    #[test]
    fn rle_and_base64_roundtrip() {
        for data in [
            &b""[..],
            b"\x00",
            b"\x00\x00\x01\x00\x02\x00\x00\x00",
            b"hello",
            &[7u8; 300],
        ] {
            assert_eq!(rle_decode(&rle_encode(data)).unwrap(), data);
            assert_eq!(b64_decode(&b64_encode(data)).unwrap(), data);
        }
        assert_eq!(b64_encode(b"\xfb\xff"), "-_8");
        assert_eq!(b64_decode("-_8").unwrap(), b"\xfb\xff");
    }

    #[test]
    fn high_version_bytes_and_empty_web_url_roundtrip() {
        let mut id = document(FileType::Document);
        id.major = 255;
        id.minor = 200;
        let encoded = id.encode().unwrap();
        assert_eq!(FileId::decode(&encoded).unwrap(), id);

        let mut web = FileId::new(FileType::Document, 5);
        web.url = Some(String::new());
        web.access_hash = Some(777);
        let encoded = web.encode().unwrap();
        assert_eq!(FileId::decode(&encoded).unwrap(), web);
    }

    #[test]
    fn oversized_tl_value_is_a_named_error() {
        let mut id = document(FileType::Document);
        id.file_reference = vec![9u8; 1 << 24];
        assert_eq!(id.encode(), Err(FileIdError::ValueTooLong));
    }

    #[test]
    fn negative_version_is_rejected_on_encode() {
        let mut id = document(FileType::Document);
        id.major = -1;
        assert!(id.encode().is_err());
        let mut id = document(FileType::Document);
        id.minor = -1;
        assert!(id.encode().is_err());
    }

    #[test]
    fn rle_bomb_is_rejected_on_decode() {
        let bomb = b64_encode(&[0u8, 255].repeat(1000));
        assert!(FileId::decode(&bomb).is_err());
        assert!(FileUniqueId::decode(&bomb).is_err());
    }

    #[test]
    fn tl_bytes_255_marker_is_rejected_on_decode() {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&(WEB_LOCATION_FLAG | 5).to_le_bytes());
        buffer.extend_from_slice(&4i32.to_le_bytes());
        buffer.push(255);
        buffer.extend_from_slice(&[3, 0, 0]);
        buffer.extend_from_slice(b"abc");
        buffer.push(0);
        buffer.extend_from_slice(&777i64.to_le_bytes());
        buffer.extend_from_slice(&[30, 4]);
        let encoded = b64_encode(&rle_encode(&buffer));
        assert!(FileId::decode(&encoded).is_err());
    }

    #[test]
    fn long_file_reference_uses_long_tl_bytes() {
        let mut id = document(FileType::Document);
        id.file_reference = vec![9u8; 300];
        let encoded = id.encode().unwrap();
        assert_eq!(FileId::decode(&encoded).unwrap(), id);
    }
}
