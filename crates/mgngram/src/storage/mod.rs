// Session storage, mirroring Kurigram's `pyrogram.storage` package: the
// session fields, the peers cache, update states, and the session-string
// format, with an in-memory engine here and SQLite in `sqlite`.

pub mod sqlite;

use std::collections::HashMap;

use mgngram_tl::generated::types::{InputPeer, Peer};

/// High-level peer id of a channel peer is offset by this, exactly as
/// Kurigram's `ZERO_CHANNEL_ID`.
pub const ZERO_CHANNEL_ID: i64 = -1_000_000_000_000;
const MAX_CHAT_ID: i64 = 999_999_999_999;
const MAX_USER_ID: i64 = (1 << 40) - 1;
const MAX_CHANNEL_ID: i64 = 1_000_000_000_000 - (1 << 31);
const ZERO_SECRET_CHAT_ID: i64 = -2_000_000_000_000;
const MAX_MONOFORUM_CHANNEL_ID: i64 = 3_000_000_000_000;

/// The non-raw (high-level) id of a TL peer: user ids stay positive, basic
/// group ids go negative, channel ids are offset by [`ZERO_CHANNEL_ID`].
#[must_use]
pub fn get_peer_id(peer: &Peer) -> i64 {
    match peer {
        Peer::PeerUser { user_id } => *user_id,
        Peer::PeerChat { chat_id } => -*chat_id,
        Peer::PeerChannel { channel_id } => ZERO_CHANNEL_ID - channel_id,
    }
}

/// The kind of a high-level peer id, mirroring Kurigram's `get_peer_type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerType {
    /// A user or bot.
    User,
    /// A basic group.
    Chat,
    /// A channel or supergroup.
    Channel,
    /// A secret chat.
    SecretChat,
    /// A monoforum channel.
    Monoforum,
}

/// Classifies a high-level peer id, or `None` when it is out of range.
#[must_use]
pub fn get_peer_type(peer_id: i64) -> Option<PeerType> {
    if peer_id < 0 {
        if peer_id >= -MAX_CHAT_ID {
            return Some(PeerType::Chat);
        }
        if peer_id >= ZERO_CHANNEL_ID - MAX_CHANNEL_ID && peer_id != ZERO_CHANNEL_ID {
            return Some(PeerType::Channel);
        }
        if peer_id >= ZERO_SECRET_CHAT_ID + (-1 << 31) && peer_id != ZERO_SECRET_CHAT_ID {
            return Some(PeerType::SecretChat);
        }
        if peer_id >= ZERO_CHANNEL_ID - MAX_MONOFORUM_CHANNEL_ID {
            return Some(PeerType::Monoforum);
        }
        None
    } else if peer_id > 0 && peer_id <= MAX_USER_ID {
        Some(PeerType::User)
    } else {
        None
    }
}

/// One cached peer: everything needed to rebuild its `InputPeer`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerRecord {
    /// High-level peer id.
    pub id: i64,
    /// Access hash (0 for basic groups).
    pub access_hash: i64,
    /// Kurigram peer type string: user, bot, group, direct, channel, forum,
    /// supergroup or community.
    pub peer_type: String,
    /// Phone number, when known.
    pub phone_number: Option<String>,
    /// Usernames, when known.
    pub usernames: Vec<String>,
}

impl PeerRecord {
    /// Rebuilds the TL `InputPeer` for this record.
    #[must_use]
    pub fn to_input_peer(&self) -> InputPeer {
        match self.peer_type.as_str() {
            "group" => InputPeer::InputPeerChat { chat_id: -self.id },
            "channel" | "direct" | "forum" | "supergroup" | "community" => {
                InputPeer::InputPeerChannel {
                    channel_id: ZERO_CHANNEL_ID - self.id,
                    access_hash: self.access_hash,
                }
            }
            _ => InputPeer::InputPeerUser {
                user_id: self.id,
                access_hash: self.access_hash,
            },
        }
    }
}

/// The pts/qts/date/seq state of one updates stream, mirroring Kurigram's
/// `UpdateState` dataclass. Id 0 is the common stream; channel ids key the
/// per-channel streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UpdateState {
    /// Stream id (0 for common, channel id otherwise).
    pub id: i64,
    /// Persistent timestamp.
    pub pts: Option<i32>,
    /// Qts for secret chats and bot updates.
    pub qts: Option<i32>,
    /// Date of the last update.
    pub date: Option<i32>,
    /// Sequence number.
    pub seq: Option<i32>,
}

/// The persisted session fields, mirroring Kurigram's storage session row.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SessionData {
    /// Data center id.
    pub dc_id: Option<i32>,
    /// API id.
    pub api_id: Option<i32>,
    /// Server address.
    pub server_address: Option<String>,
    /// Server port.
    pub port: Option<i32>,
    /// Whether this is a test DC session.
    pub test_mode: Option<bool>,
    /// The 256-byte authorization key.
    pub auth_key: Option<Vec<u8>>,
    /// Session creation date.
    pub date: Option<i32>,
    /// Logged-in user id.
    pub user_id: Option<i64>,
    /// Whether the logged-in account is a bot.
    pub is_bot: Option<bool>,
}

/// What can go wrong in a storage engine.
#[derive(Debug)]
pub enum StorageError {
    /// The underlying engine failed.
    Engine(String),
    /// A session string did not parse.
    BadSessionString(String),
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StorageError::Engine(what) => write!(f, "storage error: {what}"),
            StorageError::BadSessionString(what) => write!(f, "bad session string: {what}"),
        }
    }
}

impl std::error::Error for StorageError {}

/// A storage engine: session fields, peers cache and update states.
pub trait Storage {
    /// Opens the engine, creating its schema when needed.
    ///
    /// # Errors
    /// Returns an error when the engine cannot be opened.
    fn open(&mut self) -> Result<(), StorageError>;
    /// Flushes pending state.
    ///
    /// # Errors
    /// Returns an error when saving fails.
    fn save(&mut self) -> Result<(), StorageError>;
    /// Closes the engine.
    ///
    /// # Errors
    /// Returns an error when closing fails.
    fn close(&mut self) -> Result<(), StorageError>;
    /// Deletes the stored session entirely.
    ///
    /// # Errors
    /// Returns an error when deletion fails.
    fn delete(&mut self) -> Result<(), StorageError>;

    /// Reads the session fields.
    ///
    /// # Errors
    /// Returns an error when reading fails.
    fn session(&self) -> Result<SessionData, StorageError>;
    /// Writes the session fields.
    ///
    /// # Errors
    /// Returns an error when writing fails.
    fn set_session(&mut self, data: &SessionData) -> Result<(), StorageError>;

    /// Inserts or updates peers in the cache.
    ///
    /// # Errors
    /// Returns an error when writing fails.
    fn update_peers(&mut self, peers: &[PeerRecord]) -> Result<(), StorageError>;
    /// Looks a peer up by high-level id.
    ///
    /// # Errors
    /// Returns an error when reading fails.
    fn get_peer_by_id(&self, peer_id: i64) -> Result<Option<PeerRecord>, StorageError>;
    /// Looks a peer up by username (case-insensitive, no leading `@`).
    ///
    /// # Errors
    /// Returns an error when reading fails.
    fn get_peer_by_username(&self, username: &str) -> Result<Option<PeerRecord>, StorageError>;
    /// Looks a peer up by phone number.
    ///
    /// # Errors
    /// Returns an error when reading fails.
    fn get_peer_by_phone_number(
        &self,
        phone_number: &str,
    ) -> Result<Option<PeerRecord>, StorageError>;

    /// Reads update states, all of them or only the given stream ids.
    ///
    /// # Errors
    /// Returns an error when reading fails.
    fn get_update_states(&self, ids: Option<&[i64]>) -> Result<Vec<UpdateState>, StorageError>;
    /// Inserts or updates update states.
    ///
    /// # Errors
    /// Returns an error when writing fails.
    fn set_update_states(&mut self, states: &[UpdateState]) -> Result<(), StorageError>;
    /// Deletes update states by stream id.
    ///
    /// # Errors
    /// Returns an error when deleting fails.
    fn delete_update_states(&mut self, ids: &[i64]) -> Result<(), StorageError>;
}

/// In-memory storage: everything lives in hash maps and is gone on drop.
/// This is the engine tests and ephemeral bots use.
#[derive(Debug)]
pub struct MemoryStorage {
    session: SessionData,
    /// Cached peers with the unix time each was last refreshed, so the
    /// username TTL applies exactly like in SQLite.
    peers: HashMap<i64, (PeerRecord, i64)>,
    states: HashMap<i64, UpdateState>,
}

impl Default for MemoryStorage {
    fn default() -> Self {
        Self {
            // A fresh session starts on DC 2, exactly like SQLite and
            // Kurigram; `delete` resets to the same defaults.
            session: SessionData {
                dc_id: Some(2),
                server_address: Some("149.154.167.51".to_string()),
                port: Some(443),
                ..SessionData::default()
            },
            peers: HashMap::new(),
            states: HashMap::new(),
        }
    }
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            i64::try_from(duration.as_secs()).unwrap_or(i64::MAX)
        })
}

impl MemoryStorage {
    /// Creates an empty in-memory storage.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl Storage for MemoryStorage {
    fn open(&mut self) -> Result<(), StorageError> {
        Ok(())
    }
    fn save(&mut self) -> Result<(), StorageError> {
        Ok(())
    }
    fn close(&mut self) -> Result<(), StorageError> {
        Ok(())
    }
    fn delete(&mut self) -> Result<(), StorageError> {
        *self = Self::default();
        Ok(())
    }
    fn session(&self) -> Result<SessionData, StorageError> {
        Ok(self.session.clone())
    }
    fn set_session(&mut self, data: &SessionData) -> Result<(), StorageError> {
        validate_session(data)?;
        self.session = data.clone();
        Ok(())
    }
    fn update_peers(&mut self, peers: &[PeerRecord]) -> Result<(), StorageError> {
        let now = now_unix();
        for peer in peers {
            self.peers.insert(peer.id, (peer.clone(), now));
        }
        Ok(())
    }
    fn get_peer_by_id(&self, peer_id: i64) -> Result<Option<PeerRecord>, StorageError> {
        Ok(self.peers.get(&peer_id).map(|(peer, _)| peer.clone()))
    }
    fn get_peer_by_username(&self, username: &str) -> Result<Option<PeerRecord>, StorageError> {
        let wanted = username.trim_start_matches('@').to_lowercase();
        let now = now_unix();
        Ok(self
            .peers
            .values()
            .filter(|(_, refreshed)| (now - refreshed).abs() <= sqlite::USERNAME_TTL)
            .map(|(peer, _)| peer)
            .find(|peer| {
                peer.usernames
                    .iter()
                    .any(|name| name.to_lowercase() == wanted)
            })
            .cloned())
    }
    fn get_peer_by_phone_number(
        &self,
        phone_number: &str,
    ) -> Result<Option<PeerRecord>, StorageError> {
        Ok(self
            .peers
            .values()
            .map(|(peer, _)| peer)
            .find(|peer| peer.phone_number.as_deref() == Some(phone_number))
            .cloned())
    }
    fn get_update_states(&self, ids: Option<&[i64]>) -> Result<Vec<UpdateState>, StorageError> {
        let mut states: Vec<UpdateState> = match ids {
            Some(ids) => ids
                .iter()
                .filter_map(|id| self.states.get(id).copied())
                .collect(),
            None => self.states.values().copied().collect(),
        };
        states.sort_by_key(|state| state.id);
        Ok(states)
    }
    fn set_update_states(&mut self, states: &[UpdateState]) -> Result<(), StorageError> {
        // Partial updates merge: a field left None keeps its stored value,
        // matching Kurigram's COALESCE upsert.
        for state in states {
            let entry = self.states.entry(state.id).or_insert(UpdateState {
                id: state.id,
                ..UpdateState::default()
            });
            entry.pts = state.pts.or(entry.pts);
            entry.qts = state.qts.or(entry.qts);
            entry.date = state.date.or(entry.date);
            entry.seq = state.seq.or(entry.seq);
        }
        Ok(())
    }
    fn delete_update_states(&mut self, ids: &[i64]) -> Result<(), StorageError> {
        for id in ids {
            self.states.remove(id);
        }
        Ok(())
    }
}

// Session strings, byte-compatible with Kurigram: the current format packs
// `>BI?256sQ?` (dc_id, api_id, test_mode, auth_key, user_id, is_bot) and
// base64url-encodes it without padding. The two legacy formats
// (`>B?256sI?` and `>B?256sQ?`, no api_id) are still accepted on import so
// assistant string sessions created by Pyrogram/Kurigram keep working.

const SESSION_STRING_SIZE: usize = 263;
const SESSION_STRING_SIZE_64: usize = 267;
const SESSION_STRING_SIZE_CURRENT: usize = 1 + 4 + 1 + 256 + 8 + 1;

fn base64url_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[n as usize & 63] as char);
        }
    }
    out
}

fn base64url_decode(text: &str) -> Result<Vec<u8>, StorageError> {
    fn value(byte: u8) -> Option<u32> {
        match byte {
            b'A'..=b'Z' => Some(u32::from(byte - b'A')),
            b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
            b'-' | b'+' => Some(62),
            b'_' | b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = text.bytes().filter(|byte| *byte != b'=').collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        if chunk.len() == 1 {
            return Err(StorageError::BadSessionString(
                "truncated base64".to_string(),
            ));
        }
        let mut n: u32 = 0;
        for (index, byte) in chunk.iter().enumerate() {
            let v = value(*byte).ok_or_else(|| {
                StorageError::BadSessionString(format!("invalid base64 byte {byte}"))
            })?;
            n |= v << (18 - 6 * index);
        }
        out.push(u8::try_from(n >> 16).unwrap_or(0));
        if chunk.len() > 2 {
            out.push(u8::try_from((n >> 8) & 0xff).unwrap_or(0));
        }
        if chunk.len() > 3 {
            out.push(u8::try_from(n & 0xff).unwrap_or(0));
        }
    }
    Ok(out)
}

/// Validates session fields before they are stored or exported: a `dc_id`
/// outside the byte range the session string carries, a wrong-size auth
/// key, or an impossible port is refused loudly instead of being silently
/// mapped to a placeholder.
///
/// # Errors
/// Returns an error naming the invalid field.
pub fn validate_session(data: &SessionData) -> Result<(), StorageError> {
    if let Some(dc_id) = data.dc_id
        && !(1..=255).contains(&dc_id)
    {
        return Err(StorageError::BadSessionString(format!(
            "dc_id {dc_id} out of range 1..=255"
        )));
    }
    if let Some(auth_key) = &data.auth_key
        && auth_key.len() != 256
    {
        return Err(StorageError::BadSessionString(format!(
            "auth_key is {} bytes, expected 256",
            auth_key.len()
        )));
    }
    if let Some(port) = data.port
        && !(1..=65535).contains(&port)
    {
        return Err(StorageError::BadSessionString(format!(
            "port {port} out of range 1..=65535"
        )));
    }
    if let Some(api_id) = data.api_id
        && api_id < 0
    {
        return Err(StorageError::BadSessionString(format!(
            "api_id {api_id} is negative"
        )));
    }
    if let Some(user_id) = data.user_id
        && user_id <= 0
    {
        return Err(StorageError::BadSessionString(format!(
            "user_id {user_id} is not positive"
        )));
    }
    Ok(())
}

/// Exports session data as a Kurigram-compatible session string.
///
/// # Errors
/// Returns an error when a required field (`dc_id`, `auth_key`, `user_id`) is
/// missing or the auth key is not 256 bytes.
pub fn export_session_string(data: &SessionData) -> Result<String, StorageError> {
    validate_session(data)?;
    let dc_id = data
        .dc_id
        .ok_or_else(|| StorageError::BadSessionString("dc_id missing".to_string()))?;
    let auth_key = data
        .auth_key
        .as_ref()
        .ok_or_else(|| StorageError::BadSessionString("auth_key missing".to_string()))?;
    if auth_key.len() != 256 {
        return Err(StorageError::BadSessionString(format!(
            "auth_key is {} bytes, expected 256",
            auth_key.len()
        )));
    }
    let user_id = data
        .user_id
        .ok_or_else(|| StorageError::BadSessionString("user_id missing".to_string()))?;
    let mut packed = Vec::with_capacity(SESSION_STRING_SIZE_CURRENT);
    packed.push(
        u8::try_from(dc_id)
            .map_err(|_| StorageError::BadSessionString(format!("dc_id {dc_id} out of range")))?,
    );
    packed.extend_from_slice(&data.api_id.unwrap_or(0).to_be_bytes());
    packed.push(u8::from(data.test_mode.unwrap_or(false)));
    packed.extend_from_slice(auth_key);
    packed.extend_from_slice(&user_id.to_be_bytes());
    packed.push(u8::from(data.is_bot.unwrap_or(false)));
    Ok(base64url_encode(&packed))
}

/// Imports a session string in any of the three Kurigram/Pyrogram formats.
///
/// # Errors
/// Returns an error when the string is not valid base64 or its packed size
/// matches none of the known formats.
///
/// # Panics
/// Never in practice: field slices are read only after the packed length
/// matched a known format exactly.
pub fn import_session_string(text: &str) -> Result<SessionData, StorageError> {
    let packed = base64url_decode(text.trim())?;
    let read_key = |offset: usize| packed[offset..offset + 256].to_vec();
    let data = match packed.len() {
        SESSION_STRING_SIZE_CURRENT => SessionData {
            dc_id: Some(i32::from(packed[0])),
            api_id: Some(i32::from_be_bytes(packed[1..5].try_into().unwrap())),
            test_mode: Some(packed[5] != 0),
            auth_key: Some(read_key(6)),
            user_id: Some(i64::from_be_bytes(packed[262..270].try_into().unwrap())),
            is_bot: Some(packed[270] != 0),
            ..SessionData::default()
        },
        SESSION_STRING_SIZE_64 => SessionData {
            dc_id: Some(i32::from(packed[0])),
            test_mode: Some(packed[1] != 0),
            auth_key: Some(read_key(2)),
            user_id: Some(i64::from_be_bytes(packed[258..266].try_into().unwrap())),
            is_bot: Some(packed[266] != 0),
            ..SessionData::default()
        },
        SESSION_STRING_SIZE => SessionData {
            dc_id: Some(i32::from(packed[0])),
            test_mode: Some(packed[1] != 0),
            auth_key: Some(read_key(2)),
            // The oldest format packs user_id as unsigned `I`.
            user_id: Some(i64::from(u32::from_be_bytes(
                packed[258..262].try_into().unwrap(),
            ))),
            is_bot: Some(packed[262] != 0),
            ..SessionData::default()
        },
        other => {
            return Err(StorageError::BadSessionString(format!(
                "packed size {other} matches no known session string format"
            )));
        }
    };
    validate_session(&data)?;
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SessionData {
        SessionData {
            dc_id: Some(2),
            api_id: Some(12345),
            test_mode: Some(false),
            auth_key: Some(vec![7u8; 256]),
            user_id: Some(5_239_775_356),
            is_bot: Some(true),
            ..SessionData::default()
        }
    }

    #[test]
    fn session_string_roundtrip() {
        let data = sample();
        let text = export_session_string(&data).unwrap();
        assert!(!text.contains('='));
        let back = import_session_string(&text).unwrap();
        assert_eq!(back.dc_id, data.dc_id);
        assert_eq!(back.api_id, data.api_id);
        assert_eq!(back.auth_key, data.auth_key);
        assert_eq!(back.user_id, data.user_id);
        assert_eq!(back.is_bot, data.is_bot);
    }

    #[test]
    fn legacy_session_strings_import() {
        // >B?256sQ? legacy 64-bit format, packed by hand.
        let mut packed = vec![4u8, 0];
        packed.extend_from_slice(&[9u8; 256]);
        packed.extend_from_slice(&987_654_321i64.to_be_bytes());
        packed.push(0);
        assert_eq!(packed.len(), SESSION_STRING_SIZE_64);
        let data = import_session_string(&base64url_encode(&packed)).unwrap();
        assert_eq!(data.dc_id, Some(4));
        assert_eq!(data.user_id, Some(987_654_321));
        assert_eq!(data.api_id, None);

        // >B?256sI? oldest format.
        let mut packed = vec![1u8, 1];
        packed.extend_from_slice(&[3u8; 256]);
        packed.extend_from_slice(&424_242i32.to_be_bytes());
        packed.push(1);
        assert_eq!(packed.len(), SESSION_STRING_SIZE);
        let data = import_session_string(&base64url_encode(&packed)).unwrap();
        assert_eq!(data.user_id, Some(424_242));
        assert_eq!(data.test_mode, Some(true));
        assert_eq!(data.is_bot, Some(true));
    }

    #[test]
    fn bad_session_strings_are_refused() {
        assert!(import_session_string("not base64 !!!").is_err());
        assert!(import_session_string(&base64url_encode(&[1, 2, 3])).is_err());
        let mut data = sample();
        data.auth_key = Some(vec![0u8; 10]);
        assert!(export_session_string(&data).is_err());
    }

    #[test]
    fn peer_ids_match_kurigram() {
        assert_eq!(get_peer_id(&Peer::PeerUser { user_id: 42 }), 42);
        assert_eq!(get_peer_id(&Peer::PeerChat { chat_id: 42 }), -42);
        assert_eq!(
            get_peer_id(&Peer::PeerChannel { channel_id: 1234 }),
            -1_000_000_001_234
        );
        assert_eq!(get_peer_type(42), Some(PeerType::User));
        assert_eq!(get_peer_type(-42), Some(PeerType::Chat));
        assert_eq!(get_peer_type(-1_000_000_001_234), Some(PeerType::Channel));
        assert_eq!(get_peer_type(0), None);
        assert_eq!(
            get_peer_type(-2_000_000_000_001),
            Some(PeerType::SecretChat)
        );
        assert_eq!(get_peer_type(-3_500_000_000_000), Some(PeerType::Monoforum));
    }

    #[test]
    fn memory_storage_peers_and_states() {
        let mut storage = MemoryStorage::new();
        storage.open().unwrap();
        storage
            .update_peers(&[PeerRecord {
                id: 42,
                access_hash: 99,
                peer_type: "bot".to_string(),
                phone_number: Some("+201000000000".to_string()),
                usernames: vec!["MgNeGyPt".to_string()],
            }])
            .unwrap();
        assert_eq!(storage.get_peer_by_id(42).unwrap().unwrap().access_hash, 99);
        assert_eq!(
            storage
                .get_peer_by_username("@mgnegypt")
                .unwrap()
                .unwrap()
                .id,
            42
        );
        assert_eq!(
            storage
                .get_peer_by_phone_number("+201000000000")
                .unwrap()
                .unwrap()
                .id,
            42
        );
        assert!(storage.get_peer_by_id(43).unwrap().is_none());

        storage
            .set_update_states(&[
                UpdateState {
                    id: 0,
                    pts: Some(10),
                    qts: Some(3),
                    date: Some(100),
                    seq: Some(5),
                },
                UpdateState {
                    id: 777,
                    pts: Some(20),
                    ..UpdateState::default()
                },
            ])
            .unwrap();
        assert_eq!(storage.get_update_states(None).unwrap().len(), 2);
        assert_eq!(
            storage.get_update_states(Some(&[777])).unwrap()[0].pts,
            Some(20)
        );
        storage.delete_update_states(&[777]).unwrap();
        assert_eq!(storage.get_update_states(None).unwrap().len(), 1);
    }
    #[test]
    fn invalid_session_fields_are_refused() {
        let mut data = sample();
        data.dc_id = Some(0);
        assert!(export_session_string(&data).is_err());
        data.dc_id = Some(300);
        assert!(export_session_string(&data).is_err());
        data.dc_id = Some(-1);
        assert!(export_session_string(&data).is_err());
        let mut storage = MemoryStorage::new();
        storage.open().unwrap();
        assert!(storage.set_session(&data).is_err());
        // A dc_id byte of 0 inside an imported string is refused too.
        let mut packed = vec![0u8, 0];
        packed.extend_from_slice(&[9u8; 256]);
        packed.extend_from_slice(&42i64.to_be_bytes());
        packed.push(0);
        assert!(import_session_string(&base64url_encode(&packed)).is_err());
    }

    #[test]
    fn coderabbit_storage_fixes() {
        // "direct" peers are channel peers and keep their access hash.
        let direct = PeerRecord {
            id: -1_000_000_001_234,
            access_hash: 777,
            peer_type: "direct".to_string(),
            phone_number: None,
            usernames: vec![],
        };
        assert_eq!(
            direct.to_input_peer(),
            InputPeer::InputPeerChannel {
                channel_id: 1234,
                access_hash: 777,
            }
        );
        let group = PeerRecord {
            id: -99,
            peer_type: "group".to_string(),
            ..direct.clone()
        };
        assert_eq!(
            group.to_input_peer(),
            InputPeer::InputPeerChat { chat_id: 99 }
        );

        // Memory storage starts (and resets) on the fresh DC 2 defaults,
        // exactly like SQLite.
        let mut storage = MemoryStorage::new();
        storage.open().unwrap();
        let session = storage.session().unwrap();
        assert_eq!(session.dc_id, Some(2));
        assert_eq!(session.server_address.as_deref(), Some("149.154.167.51"));
        assert_eq!(session.port, Some(443));
        storage.set_session(&sample()).unwrap();
        storage.delete().unwrap();
        assert_eq!(storage.session().unwrap().dc_id, Some(2));

        // Username TTL applies in memory too; id/phone lookups survive it.
        storage
            .update_peers(&[PeerRecord {
                id: 42,
                access_hash: 1,
                peer_type: "user".to_string(),
                phone_number: Some("+201000000000".to_string()),
                usernames: vec!["someone".to_string()],
            }])
            .unwrap();
        assert!(storage.get_peer_by_username("someone").unwrap().is_some());
        storage.peers.get_mut(&42).unwrap().1 -= super::sqlite::USERNAME_TTL + 60;
        assert!(storage.get_peer_by_username("someone").unwrap().is_none());
        assert!(storage.get_peer_by_id(42).unwrap().is_some());
        assert!(
            storage
                .get_peer_by_phone_number("+201000000000")
                .unwrap()
                .is_some()
        );

        // Oldest session string: user_id is unsigned.
        let mut packed = vec![1u8, 0];
        packed.extend_from_slice(&[3u8; 256]);
        packed.extend_from_slice(&3_000_000_000u32.to_be_bytes());
        packed.push(0);
        let data = import_session_string(&base64url_encode(&packed)).unwrap();
        assert_eq!(data.user_id, Some(3_000_000_000));
    }
}
