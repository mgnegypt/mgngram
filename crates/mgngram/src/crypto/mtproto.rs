// MTProto message packing and unpacking, mirroring Kurigram's
// `pyrogram.crypto.mtproto`, including its security checks.

use std::collections::{HashSet, VecDeque};

use sha1::Sha1;
use sha2::{Digest, Sha256};

use mgngram_tl::core::Message;
use mgngram_tl::{TlDeserialize, TlSerialize};

use super::aes::{ige256_decrypt, ige256_encrypt};

/// The auth key id: the low 64 bits of SHA-1 of the auth key.
#[must_use]
pub fn auth_key_id(auth_key: &[u8; 256]) -> [u8; 8] {
    let hash = Sha1::digest(auth_key);
    let mut id = [0u8; 8];
    id.copy_from_slice(&hash[12..20]);
    id
}

/// Derives the AES key and IV for a message, per
/// <https://core.telegram.org/mtproto/description#defining-aes-key-and-initialization-vector>.
#[must_use]
pub fn kdf(auth_key: &[u8; 256], msg_key: &[u8; 16], outgoing: bool) -> ([u8; 32], [u8; 32]) {
    let x = if outgoing { 0 } else { 8 };
    let sha256_a = Sha256::digest([msg_key.as_slice(), &auth_key[x..x + 36]].concat());
    let sha256_b = Sha256::digest([&auth_key[x + 40..x + 76], msg_key.as_slice()].concat());

    let mut aes_key = [0u8; 32];
    aes_key[..8].copy_from_slice(&sha256_a[..8]);
    aes_key[8..24].copy_from_slice(&sha256_b[8..24]);
    aes_key[24..].copy_from_slice(&sha256_a[24..32]);

    let mut aes_iv = [0u8; 32];
    aes_iv[..8].copy_from_slice(&sha256_b[..8]);
    aes_iv[8..24].copy_from_slice(&sha256_a[8..24]);
    aes_iv[24..].copy_from_slice(&sha256_b[24..32]);

    (aes_key, aes_iv)
}

/// A packed message failed a security check, or was malformed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnpackError {
    /// The auth key id did not match.
    AuthKeyIdMismatch,
    /// The session id did not match.
    SessionIdMismatch,
    /// The `msg_key` did not match the SHA-256 of the decrypted data.
    MsgKeyMismatch,
    /// The padding length was outside 12..=1024 or not 4-aligned.
    InvalidPadding,
    /// The server message id was even.
    EvenMsgId,
    /// The server message id was not positive.
    NonPositiveMsgId,
    /// The server message id was already seen (replay).
    ReplayedMsgId,
    /// The server message id timestamp was outside the accepted window.
    MsgIdOutOfWindow,
    /// The data was truncated or the inner message did not parse.
    Malformed,
}

impl std::fmt::Display for UnpackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            UnpackError::AuthKeyIdMismatch => "auth key id mismatch",
            UnpackError::SessionIdMismatch => "session id mismatch",
            UnpackError::MsgKeyMismatch => "msg_key mismatch",
            UnpackError::InvalidPadding => "invalid MTProto padding",
            UnpackError::EvenMsgId => "server msg_id is even",
            UnpackError::NonPositiveMsgId => "server msg_id is not positive",
            UnpackError::ReplayedMsgId => "server msg_id was already seen",
            UnpackError::MsgIdOutOfWindow => "server msg_id timestamp out of window",
            UnpackError::Malformed => "malformed MTProto message",
        };
        write!(f, "{text}")
    }
}

impl std::error::Error for UnpackError {}

/// Constant-time byte equality for MAC and identifier comparisons
/// (issue #23 item 5). Length mismatch is public information and
/// returns immediately; equal-length inputs are compared in full.
#[must_use]
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter()
        .zip(b)
        .fold(0u8, |diff, (given, want)| diff | (given ^ want))
        == 0
}

/// How many recent server `msg_id`s the replay guard remembers.
pub const REPLAY_CACHE_CAPACITY: usize = 1024;

/// Bounded cache of recently seen server `msg_id`s (issue #23 item 6).
/// The receive loop owns one guard per session and calls
/// [`ReplayGuard::check_and_record`] for every unpacked message;
/// wiring that call lives in `session/session.rs`.
///
/// Eviction does not reopen the replay window: the guard retains a
/// floor at the highest evicted id and rejects every id at or below
/// it, so an id forgotten by the bounded history is still refused
/// while it sits inside the accepted time window. Ids above the
/// floor may arrive out of order (container children do), and an
/// unseen id at or below the floor is refused fail-closed, because
/// bounded history cannot tell it from a forgotten replay.
#[derive(Debug, Default)]
pub struct ReplayGuard {
    seen: HashSet<i64>,
    order: VecDeque<i64>,
    floor: i64,
}

impl ReplayGuard {
    /// Creates an empty guard.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records `msg_id`, rejecting it when it was already seen.
    ///
    /// # Errors
    ///
    /// Returns [`UnpackError::ReplayedMsgId`] for a repeated id and
    /// [`UnpackError::NonPositiveMsgId`] for a non-positive one.
    pub fn check_and_record(&mut self, msg_id: i64) -> Result<(), UnpackError> {
        if msg_id <= 0 {
            return Err(UnpackError::NonPositiveMsgId);
        }
        if self.seen.contains(&msg_id) || msg_id <= self.floor {
            return Err(UnpackError::ReplayedMsgId);
        }
        self.seen.insert(msg_id);
        self.order.push_back(msg_id);
        if self.order.len() > REPLAY_CACHE_CAPACITY
            && let Some(oldest) = self.order.pop_front()
        {
            self.seen.remove(&oldest);
            self.floor = self.floor.max(oldest);
        }
        Ok(())
    }
}

/// Validates a server `msg_id` timestamp against the accepted window
/// (issue #23 item 6): the high 32 bits are the server time in
/// seconds, accepted from 300 seconds in the past to 30 seconds in
/// the future relative to `now_seconds` (local time already adjusted
/// by the session time offset), per the `MTProto` security guidelines.
///
/// # Errors
///
/// Returns [`UnpackError::NonPositiveMsgId`] for a non-positive id
/// and [`UnpackError::MsgIdOutOfWindow`] outside the window.
pub fn validate_msg_id_time(msg_id: i64, now_seconds: i64) -> Result<(), UnpackError> {
    if msg_id <= 0 {
        return Err(UnpackError::NonPositiveMsgId);
    }
    let msg_time = msg_id >> 32;
    if msg_time < now_seconds - 300 || msg_time > now_seconds + 30 {
        return Err(UnpackError::MsgIdOutOfWindow);
    }
    Ok(())
}

/// Packs a message for sending: salt, session id, message, random padding,
/// encrypted with the derived AES-IGE key, prefixed with auth key id and
/// `msg_key`. Mirrors Kurigram's `mtproto.pack`.
///
/// # Panics
///
/// Panics if the operating system random source fails.
#[must_use]
pub fn pack(
    message: &Message,
    salt: i64,
    session_id: &[u8; 8],
    auth_key: &[u8; 256],
    auth_key_id: &[u8; 8],
) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(&salt.to_le_bytes());
    data.extend_from_slice(session_id);
    data.extend_from_slice(&message.to_bytes());

    let padding_len = (16 - (data.len() + 12) % 16) % 16 + 12;
    let mut padding = vec![0u8; padding_len];
    getrandom::fill(&mut padding).expect("OS random source");

    // 88 = 88 + 0 (outgoing message)
    let msg_key_large = Sha256::digest([&auth_key[88..120], &data, &padding].concat());
    let mut msg_key = [0u8; 16];
    msg_key.copy_from_slice(&msg_key_large[8..24]);
    let (aes_key, aes_iv) = kdf(auth_key, &msg_key, true);

    let mut plain = data;
    plain.extend_from_slice(&padding);
    let encrypted = ige256_encrypt(&plain, &aes_key, &aes_iv).expect("padded to 16");

    let mut out = Vec::with_capacity(8 + 16 + encrypted.len());
    out.extend_from_slice(auth_key_id);
    out.extend_from_slice(&msg_key);
    out.extend_from_slice(&encrypted);
    out
}

/// Unpacks a received message, verifying `msg_key` in constant time
/// immediately after decryption and before inspecting the session id
/// or parsing TL, then padding and `msg_id` validity.
///
/// # Errors
///
/// Returns [`UnpackError`] when a check fails or the data is malformed.
pub fn unpack(
    bytes: &[u8],
    session_id: &[u8; 8],
    auth_key: &[u8; 256],
    auth_key_id: &[u8; 8],
) -> Result<Message, UnpackError> {
    if bytes.len() < 24 || !constant_time_eq(&bytes[..8], auth_key_id) {
        return Err(UnpackError::AuthKeyIdMismatch);
    }
    let mut msg_key = [0u8; 16];
    msg_key.copy_from_slice(&bytes[8..24]);
    let (aes_key, aes_iv) = kdf(auth_key, &msg_key, false);
    let data =
        ige256_decrypt(&bytes[24..], &aes_key, &aes_iv).map_err(|_| UnpackError::Malformed)?;

    // Authenticate before inspecting any plaintext (issue #23 item 5):
    // checking the session id or parsing TL first would turn the
    // distinct errors into a decryption oracle (CVE-2021-41206 class).
    // 96 = 88 + 8 (incoming message)
    let expected = Sha256::digest([&auth_key[96..128], &data].concat());
    if !constant_time_eq(&msg_key, &expected[8..24]) {
        return Err(UnpackError::MsgKeyMismatch);
    }

    if data.len() < 32 {
        return Err(UnpackError::Malformed);
    }
    // Salt is data[..8]; the session id follows.
    if !constant_time_eq(&data[8..16], session_id) {
        return Err(UnpackError::SessionIdMismatch);
    }

    let mut reader = mgngram_tl::Reader::new(&data[16..]);
    let message = Message::deserialize(&mut reader).map_err(|_| UnpackError::Malformed)?;

    let payload = &data[32..];
    let padding_len = payload
        .len()
        .checked_sub(message.body.0.len())
        .ok_or(UnpackError::Malformed)?;
    if !(12..=1024).contains(&padding_len) || !message.body.0.len().is_multiple_of(4) {
        return Err(UnpackError::InvalidPadding);
    }
    if message.msg_id <= 0 {
        return Err(UnpackError::NonPositiveMsgId);
    }
    if message.msg_id % 2 == 0 {
        return Err(UnpackError::EvenMsgId);
    }
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::RawObject;

    fn sample() -> (Message, [u8; 8], [u8; 256], [u8; 8]) {
        let message = Message {
            msg_id: 7_000_000_001,
            seq_no: 1,
            body: RawObject(vec![1, 0, 0, 0, 42, 0, 0, 0]),
        };
        let session_id = [9u8; 8];
        let mut auth_key = [0u8; 256];
        for (i, byte) in auth_key.iter_mut().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            {
                *byte = i as u8;
            }
        }
        (message, session_id, auth_key, [3u8; 8])
    }

    #[test]
    fn pack_unpack_roundtrip_with_server_direction_keys() {
        // pack() uses the outgoing direction; to exercise unpack() the way a
        // server reply arrives, re-pack with the incoming offsets by swapping
        // through a manual construction is overkill: instead verify pack's
        // structure and that unpack rejects it on the msg_key check, then
        // build a server-direction packet with the same primitives.
        let (message, session_id, auth_key, key_id) = sample();
        let packed = pack(&message, 12345, &session_id, &auth_key, &key_id);
        assert_eq!(&packed[..8], &key_id);
        assert_eq!(packed.len() % 16, 8);
        // An outgoing packet must not unpack as an incoming one.
        assert!(unpack(&packed, &session_id, &auth_key, &key_id).is_err());

        // Server-direction packet: msg_key from auth_key[96..128], kdf
        // incoming. This is what unpack() accepts.
        let mut data = Vec::new();
        data.extend_from_slice(&12345i64.to_le_bytes());
        data.extend_from_slice(&session_id);
        data.extend_from_slice(&message.to_bytes());
        let padding_len = (16 - (data.len() + 12) % 16) % 16 + 12;
        data.extend(vec![0u8; padding_len]);
        let msg_key_large = Sha256::digest([&auth_key[96..128], &data].concat());
        let msg_key: [u8; 16] = msg_key_large[8..24].try_into().unwrap();
        let (aes_key, aes_iv) = kdf(&auth_key, &msg_key, false);
        let mut server_packet = Vec::new();
        server_packet.extend_from_slice(&key_id);
        server_packet.extend_from_slice(&msg_key);
        server_packet.extend_from_slice(&ige256_encrypt(&data, &aes_key, &aes_iv).unwrap());

        assert_eq!(
            unpack(&server_packet, &session_id, &auth_key, &key_id).unwrap(),
            message
        );
        assert_eq!(
            unpack(&server_packet, &[1u8; 8], &auth_key, &key_id),
            Err(UnpackError::SessionIdMismatch)
        );
        assert_eq!(
            unpack(&server_packet, &session_id, &auth_key, &[1u8; 8]),
            Err(UnpackError::AuthKeyIdMismatch)
        );
    }

    #[test]
    fn kdf_directions_differ() {
        let (_, _, auth_key, _) = sample();
        let msg_key = [5u8; 16];
        assert_ne!(
            kdf(&auth_key, &msg_key, true),
            kdf(&auth_key, &msg_key, false)
        );
    }

    fn server_packet(
        message: &Message,
        session_id: [u8; 8],
        auth_key: &[u8; 256],
        key_id: [u8; 8],
    ) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&12345i64.to_le_bytes());
        data.extend_from_slice(&session_id);
        data.extend_from_slice(&message.to_bytes());
        let padding_len = (16 - (data.len() + 12) % 16) % 16 + 12;
        data.extend(vec![0u8; padding_len]);
        let msg_key_large = Sha256::digest([&auth_key[96..128], &data].concat());
        let msg_key: [u8; 16] = msg_key_large[8..24].try_into().unwrap();
        let (aes_key, aes_iv) = kdf(auth_key, &msg_key, false);
        let mut packet = Vec::new();
        packet.extend_from_slice(&key_id);
        packet.extend_from_slice(&msg_key);
        packet.extend_from_slice(&ige256_encrypt(&data, &aes_key, &aes_iv).unwrap());
        packet
    }

    #[test]
    fn msg_key_is_verified_before_session_id_is_inspected() {
        // Oracle check (issue #23 item 5): a packet whose session id is
        // wrong AND whose msg_key is wrong must fail as MsgKeyMismatch;
        // answering SessionIdMismatch first leaks plaintext structure
        // before authentication.
        let (message, session_id, auth_key, key_id) = sample();
        let mut packet = server_packet(&message, [1u8; 8], &auth_key, key_id);
        packet[8] ^= 0xff; // corrupt msg_key
        assert_eq!(
            unpack(&packet, &session_id, &auth_key, &key_id),
            Err(UnpackError::MsgKeyMismatch)
        );
    }

    #[test]
    fn negative_odd_msg_id_is_rejected() {
        let (mut message, session_id, auth_key, key_id) = sample();
        message.msg_id = -7;
        let packet = server_packet(&message, session_id, &auth_key, key_id);
        assert!(unpack(&packet, &session_id, &auth_key, &key_id).is_err());
    }

    #[test]
    fn body_not_multiple_of_four_is_rejected() {
        let (mut message, session_id, auth_key, key_id) = sample();
        message.body = RawObject(vec![1, 0, 0, 0, 42, 0]);
        let packet = server_packet(&message, session_id, &auth_key, key_id);
        assert_eq!(
            unpack(&packet, &session_id, &auth_key, &key_id),
            Err(UnpackError::InvalidPadding)
        );
    }

    #[test]
    fn replay_guard_rejects_repeated_and_non_positive_ids() {
        let mut guard = ReplayGuard::new();
        assert_eq!(guard.check_and_record(101), Ok(()));
        assert_eq!(guard.check_and_record(103), Ok(()));
        assert_eq!(guard.check_and_record(101), Err(UnpackError::ReplayedMsgId));
        assert_eq!(
            guard.check_and_record(-1),
            Err(UnpackError::NonPositiveMsgId)
        );
        // The cache is bounded, but eviction must not reopen the
        // replay window: after capacity newer ids, the oldest ids
        // are forgotten by the set yet still rejected by the floor,
        // and an unseen id below the floor is refused fail-closed.
        for i in 0..REPLAY_CACHE_CAPACITY {
            #[allow(clippy::cast_possible_wrap)]
            let id = 1_000_000 + (i as i64) * 2 + 1;
            assert_eq!(guard.check_and_record(id), Ok(()));
        }
        assert_eq!(
            guard.check_and_record(101),
            Err(UnpackError::ReplayedMsgId),
            "a forgotten id must stay rejected"
        );
        assert_eq!(
            guard.check_and_record(99),
            Err(UnpackError::ReplayedMsgId),
            "an unseen id below the floor is refused fail-closed"
        );
        // Out-of-order ids above the floor still record: container
        // children are not required to arrive in id order.
        assert_eq!(guard.check_and_record(3_000_003), Ok(()));
        assert_eq!(guard.check_and_record(3_000_001), Ok(()));
    }

    #[test]
    fn msg_id_time_window_is_enforced() {
        let now = 1_700_000_000i64;
        let at = |seconds: i64| (seconds << 32) | 1;
        assert_eq!(validate_msg_id_time(at(now), now), Ok(()));
        assert_eq!(validate_msg_id_time(at(now - 300), now), Ok(()));
        assert_eq!(validate_msg_id_time(at(now + 30), now), Ok(()));
        assert_eq!(
            validate_msg_id_time(at(now - 301), now),
            Err(UnpackError::MsgIdOutOfWindow)
        );
        assert_eq!(
            validate_msg_id_time(at(now + 31), now),
            Err(UnpackError::MsgIdOutOfWindow)
        );
        assert_eq!(
            validate_msg_id_time(-1, now),
            Err(UnpackError::NonPositiveMsgId)
        );
    }

    #[test]
    fn constant_time_eq_matches_slice_equality() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
        assert!(constant_time_eq(b"", b""));
    }
}
