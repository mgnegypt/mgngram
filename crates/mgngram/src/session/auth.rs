// Auth key creation, mirroring Kurigram's `pyrogram.session.auth.Auth`:
// the MTProto DH handshake from <https://core.telegram.org/mtproto/auth_key>

use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

use sha1::{Digest, Sha1};

use mgngram_tl::generated::functions::{ReqDHParams, ReqPqMulti, SetClientDHParams};
use mgngram_tl::generated::types::{
    ClientDHInnerData, PQInnerData, ResPQ, ServerDHInnerData, ServerDHParams,
    SetClientDHParamsAnswer,
};
use mgngram_tl::{Reader, TlDeserialize, TlSerialize};

use crate::connection::proxy::Proxy;
use crate::connection::transport::{TcpTransport, TransportKind};
use crate::crypto::{aes, prime, rsa};

/// The result of a successful auth key creation.
#[derive(Clone)]
pub struct AuthKey {
    /// The 256-byte auth key.
    pub key: [u8; 256],
    /// The initial server salt.
    pub server_salt: i64,
    /// Server time minus local time, in seconds, when known. A
    /// fresh handshake measures it; a restored auth key carries
    /// `None` until the session bootstraps it from the first
    /// authenticated server message, so a stored session never
    /// pretends the clocks agree.
    pub time_offset: Option<f64>,
}

impl std::fmt::Debug for AuthKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The auth key itself never prints (issue #23).
        f.debug_struct("AuthKey")
            .field("key", &"<redacted>")
            .field("server_salt", &self.server_salt)
            .field("time_offset", &self.time_offset)
            .finish()
    }
}

/// Creates a new auth key against the given DC address, retrying the whole
/// handshake up to 5 times as Kurigram does.
///
/// # Errors
///
/// Returns an I/O error when the handshake fails after all retries.
///
/// # Panics
///
/// Panics if the operating system random source fails.
pub async fn create_auth_key(
    address: (&str, u16),
    dc_id: i16,
    proxy: Option<&Proxy>,
) -> io::Result<AuthKey> {
    let mut last_error = None;
    for _ in 0..5 {
        match create_once(address, dc_id, proxy).await {
            Ok(auth_key) => return Ok(auth_key),
            Err(error) => {
                last_error = Some(error);
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
        }
    }
    Err(last_error.expect("at least one attempt"))
}

/// Parses `server_DH_inner_data` from the decrypted DH answer. The answer
/// is padded with random bytes to a multiple of 16 after the object, as in
/// Kurigram, so trailing padding is expected and ignored here; the SHA1
/// check over the re-serialized object still authenticates the content.
fn parse_server_dh_inner_data(bytes: &[u8]) -> io::Result<ServerDHInnerData> {
    let mut reader = Reader::new(bytes);
    ServerDHInnerData::deserialize(&mut reader).map_err(|_| invalid("bad server_DH_inner_data"))
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

fn now_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |duration| duration.as_secs_f64())
}

fn msg_id(server_time: f64) -> i64 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let id = (server_time * 4_294_967_296.0) as i64;
    id & !0b11
}

async fn invoke_unencrypted<T: TlSerialize>(
    transport: &mut TcpTransport,
    query: &T,
    server_time: f64,
) -> io::Result<Vec<u8>> {
    let body = query.to_bytes();
    let mut packet = Vec::with_capacity(20 + body.len());
    packet.extend_from_slice(&[0u8; 8]);
    packet.extend_from_slice(&msg_id(server_time).to_le_bytes());
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
    packet.extend_from_slice(&(body.len() as i32).to_le_bytes());
    packet.extend_from_slice(&body);
    transport.send(&packet).await?;
    let response = transport
        .recv()
        .await?
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed"))?;
    if response.len() < 20 {
        return Err(invalid("unencrypted response too short"));
    }
    Ok(response[20..].to_vec())
}

#[allow(clippy::too_many_lines)]
async fn create_once(
    address: (&str, u16),
    dc_id: i16,
    proxy: Option<&Proxy>,
) -> io::Result<AuthKey> {
    let mut transport =
        TcpTransport::connect(address, TransportKind::Abridged, proxy, dc_id).await?;

    // Step 1-2: req_pq_multi -> resPQ
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).expect("OS random source");
    let response = invoke_unencrypted(&mut transport, &ReqPqMulti { nonce }, now_seconds()).await?;
    let ResPQ::ResPQ {
        nonce: response_nonce,
        server_nonce,
        pq,
        server_public_key_fingerprints,
    } = ResPQ::from_bytes(&response).map_err(|_| invalid("bad resPQ"))?;
    if response_nonce != nonce {
        return Err(invalid("resPQ nonce mismatch"));
    }
    let fingerprint = server_public_key_fingerprints
        .iter()
        .copied()
        .find(|candidate| rsa::server_public_key(*candidate).is_some())
        .ok_or_else(|| invalid("no known server public key fingerprint"))?;

    // Step 3: factor pq. resPQ is unencrypted, so every field is
    // untrusted: pq must fit in u64, factor into two u32 primes, and
    // multiply back to itself (issue #23).
    if pq.is_empty() || pq.len() > 8 {
        return Err(invalid("resPQ pq length out of range"));
    }
    let pq_value = pq
        .iter()
        .fold(0u64, |acc, byte| (acc << 8) | u64::from(*byte));
    let factor = prime::decompose(pq_value).ok_or_else(|| invalid("resPQ pq is not factorable"))?;
    let (p, q) = if factor < pq_value / factor {
        (factor, pq_value / factor)
    } else {
        (pq_value / factor, factor)
    };
    if p <= 1 || p >= q || p.checked_mul(q) != Some(pq_value) {
        return Err(invalid("resPQ pq factors invalid"));
    }
    let p_bytes = u32::try_from(p)
        .map_err(|_| invalid("resPQ p out of range"))?
        .to_be_bytes();
    let q_bytes = u32::try_from(q)
        .map_err(|_| invalid("resPQ q out of range"))?
        .to_be_bytes();

    // Step 4: p_q_inner_data, RSA-encrypted
    let mut new_nonce = [0u8; 32];
    getrandom::fill(&mut new_nonce).expect("OS random source");
    let inner = PQInnerData::PQInnerData {
        pq: pq.clone(),
        p: p_bytes.to_vec(),
        q: q_bytes.to_vec(),
        nonce,
        server_nonce,
        new_nonce,
    }
    .to_bytes();
    let mut data_with_hash = Sha1::digest(&inner).to_vec();
    data_with_hash.extend_from_slice(&inner);
    if data_with_hash.len() > 255 {
        return Err(invalid("p_q_inner_data too long"));
    }
    let padding_len = (255 - data_with_hash.len() % 255) % 255;
    let mut padding = vec![0u8; padding_len];
    getrandom::fill(&mut padding).expect("OS random source");
    data_with_hash.extend_from_slice(&padding);
    let encrypted_data =
        rsa::encrypt(&data_with_hash, fingerprint).map_err(|_| invalid("RSA encryption failed"))?;

    // Step 5: req_DH_params -> server_DH_params_ok
    let response = invoke_unencrypted(
        &mut transport,
        &ReqDHParams {
            nonce,
            server_nonce,
            p: p_bytes.to_vec(),
            q: q_bytes.to_vec(),
            public_key_fingerprint: fingerprint,
            encrypted_data: encrypted_data.to_vec(),
        },
        now_seconds(),
    )
    .await?;
    let ServerDHParams::ServerDHParamsOk {
        nonce: dh_nonce,
        server_nonce: dh_server_nonce,
        encrypted_answer,
    } = ServerDHParams::from_bytes(&response).map_err(|_| invalid("bad server_DH_params"))?
    else {
        return Err(invalid("server_DH_params_fail"));
    };
    if dh_nonce != nonce || dh_server_nonce != server_nonce {
        return Err(invalid("server_DH_params nonce mismatch"));
    }

    let tmp_aes_key = {
        let mut key = [0u8; 32];
        key[..20].copy_from_slice(&Sha1::digest(
            [new_nonce.as_slice(), &server_nonce].concat(),
        ));
        key[20..]
            .copy_from_slice(&Sha1::digest([server_nonce.as_slice(), &new_nonce].concat())[..12]);
        key
    };
    let tmp_aes_iv = {
        let mut iv = [0u8; 32];
        iv[..8]
            .copy_from_slice(&Sha1::digest([server_nonce.as_slice(), &new_nonce].concat())[12..]);
        iv[8..28].copy_from_slice(&Sha1::digest([new_nonce.as_slice(), &new_nonce].concat()));
        iv[28..].copy_from_slice(&new_nonce[..4]);
        iv
    };

    let answer_with_hash = aes::ige256_decrypt(&encrypted_answer, &tmp_aes_key, &tmp_aes_iv)
        .map_err(|_| invalid("bad encrypted DH answer length"))?;
    if answer_with_hash.len() < 20 {
        return Err(invalid("DH answer too short"));
    }
    let ServerDHInnerData::ServerDHInnerData {
        nonce: inner_nonce,
        server_nonce: inner_server_nonce,
        g,
        dh_prime,
        g_a,
        server_time,
    } = parse_server_dh_inner_data(&answer_with_hash[20..])?;
    if inner_nonce != nonce || inner_server_nonce != server_nonce {
        return Err(invalid("server_DH_inner_data nonce mismatch"));
    }
    let time_offset = f64::from(server_time) - now_seconds();

    // Security checks: prime equality, SHA1 of the answer, then g and
    // g_a validation. The SHA1 authenticates the fields, so it is
    // verified before any of them are acted on (issue #23).
    if dh_prime != prime::dh_prime_bytes() {
        return Err(invalid("DH prime mismatch"));
    }
    let prime_bytes = &dh_prime;
    let answer = ServerDHInnerData::ServerDHInnerData {
        nonce,
        server_nonce,
        g,
        dh_prime: dh_prime.clone(),
        g_a: g_a.clone(),
        server_time,
    }
    .to_bytes();
    if answer_with_hash[..20] != Sha1::digest(&answer)[..] {
        return Err(invalid("DH answer SHA1 mismatch"));
    }
    if !is_valid_g(g, prime_bytes) || !check_dh_range(&g_a, prime_bytes) {
        return Err(invalid("DH g/g_a validation failed"));
    }

    // Step 6: client_DH_inner_data, AES-IGE encrypted
    let mut b = [0u8; 256];
    getrandom::fill(&mut b).expect("OS random source");
    let g_b = prime::modpow_bytes(&g.to_be_bytes(), &b, prime_bytes);
    if !check_dh_range(&g_b, prime_bytes) {
        return Err(invalid("DH g_b validation failed"));
    }
    let client_inner = ClientDHInnerData::ClientDHInnerData {
        nonce,
        server_nonce,
        retry_id: 0,
        g_b: g_b.clone(),
    }
    .to_bytes();
    let mut client_with_hash = Sha1::digest(&client_inner).to_vec();
    client_with_hash.extend_from_slice(&client_inner);
    let padding_len = (16 - client_with_hash.len() % 16) % 16;
    let mut padding = vec![0u8; padding_len];
    getrandom::fill(&mut padding).expect("OS random source");
    client_with_hash.extend_from_slice(&padding);
    let encrypted_client = aes::ige256_encrypt(&client_with_hash, &tmp_aes_key, &tmp_aes_iv)
        .map_err(|_| invalid("client DH encryption failed"))?;

    let response = invoke_unencrypted(
        &mut transport,
        &SetClientDHParams {
            nonce,
            server_nonce,
            encrypted_data: encrypted_client,
        },
        now_seconds() + time_offset,
    )
    .await?;
    let answer = SetClientDHParamsAnswer::from_bytes(&response)
        .map_err(|_| invalid("bad set_client_DH_params answer"))?;
    let SetClientDHParamsAnswer::DhGenOk {
        nonce: gen_nonce,
        server_nonce: gen_server_nonce,
        new_nonce_hash1,
    } = answer
    else {
        return Err(invalid("dh_gen_retry/dh_gen_fail"));
    };
    if gen_nonce != nonce || gen_server_nonce != server_nonce {
        return Err(invalid("dh_gen_ok nonce mismatch"));
    }

    // Step 7-9: auth key and initial salt. dh_gen_ok is unencrypted,
    // so new_nonce_hash1 must prove the server derived the same auth
    // key before it is accepted (issue #23).
    let auth_key_bytes = prime::modpow_bytes(&g_a, &b, prime_bytes);
    let key: [u8; 256] = auth_key_bytes
        .as_slice()
        .try_into()
        .map_err(|_| invalid("DH auth key length invalid"))?;
    if !verify_new_nonce_hash1(&new_nonce, &key, &new_nonce_hash1) {
        return Err(invalid("dh_gen_ok new_nonce_hash1 mismatch"));
    }
    let mut salt_bytes = [0u8; 8];
    for index in 0..8 {
        salt_bytes[index] = new_nonce[index] ^ server_nonce[index];
    }
    Ok(AuthKey {
        key,
        server_salt: i64::from_le_bytes(salt_bytes),
        time_offset: Some(time_offset),
    })
}

/// DH public-value range check: `2^(2048-64) < value < prime -
/// 2^(2048-64)`, compared as big-endian 256-byte strings. Values that
/// are empty or longer than 256 bytes are rejected, never sliced
/// (issue #23).
fn check_dh_range(value: &[u8], prime_bytes: &[u8]) -> bool {
    if value.is_empty() || value.len() > 256 || prime_bytes.len() != 256 {
        return false;
    }
    let mut lower = [0u8; 256];
    lower[7] = 1; // 2^(2048-64) as a 256-byte big-endian integer
    let mut upper = prime_bytes.to_vec();
    // upper -= 2^(2048-64)
    let mut borrow = 1u16;
    for index in (0..=7).rev() {
        let byte = u16::from(upper[index]);
        if byte >= borrow {
            upper[index] = u8::try_from(byte - borrow).expect("fits");
            borrow = 0;
        } else {
            upper[index] = u8::try_from(byte + 256 - borrow).expect("fits");
            borrow = 1;
        }
    }
    let mut padded = [0u8; 256];
    padded[256 - value.len()..].copy_from_slice(value);
    padded > lower && padded[..] < upper[..]
}

/// `MTProto` DH generator rules: `g` in 2..=7 and a quadratic residue
/// modulo the prime, expressed as the prime's residue conditions from
/// <https://core.telegram.org/mtproto/auth_key> (issue #23).
fn is_valid_g(g: i32, prime_bytes: &[u8]) -> bool {
    let residue = |modulus: u32| -> u32 {
        prime_bytes
            .iter()
            .fold(0u32, |acc, byte| (acc * 256 + u32::from(*byte)) % modulus)
    };
    match g {
        2 => residue(8) == 7,
        3 => residue(3) == 2,
        4 => true,
        5 => matches!(residue(5), 1 | 4),
        6 => matches!(residue(24), 19 | 23),
        7 => matches!(residue(7), 3 | 5 | 6),
        _ => false,
    }
}

/// Verifies `new_nonce_hash1` from the unencrypted `dh_gen_ok`:
/// `SHA1(new_nonce || 0x01 || SHA1(auth_key)[..8])[4..20]`, compared
/// in constant time (issue #23).
fn verify_new_nonce_hash1(new_nonce: &[u8; 32], auth_key: &[u8; 256], hash: &[u8]) -> bool {
    if hash.len() != 16 {
        return false;
    }
    let aux_hash = &Sha1::digest(auth_key)[..8];
    let expected = Sha1::digest([new_nonce.as_slice(), &[1u8], aux_hash].concat());
    hash.iter()
        .zip(&expected[4..20])
        .fold(0u8, |diff, (given, want)| diff | (given ^ want))
        == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_dh_inner_data_tolerates_answer_padding() {
        let inner = ServerDHInnerData::ServerDHInnerData {
            nonce: [1u8; 16],
            server_nonce: [2u8; 16],
            g: 3,
            dh_prime: vec![7u8; 256],
            g_a: vec![9u8; 256],
            server_time: 1_700_000_000,
        };
        let mut bytes = inner.to_bytes();
        // The decrypted DH answer pads the object to a multiple of 16.
        let padding = (16 - (20 + bytes.len()) % 16) % 16;
        bytes.extend(std::iter::repeat_n(0xABu8, padding.max(1)));
        let parsed = parse_server_dh_inner_data(&bytes).expect("padded inner data parses");
        assert_eq!(parsed, inner);
    }

    #[test]
    fn dh_range_rejects_oversized_g_a_and_uses_2048_minus_64_bound() {
        // Issue #23 item 3: g_a longer than 256 bytes panicked in the
        // padding slice, and the bound was 2^(2048-72), not 2^(2048-64).
        let prime = prime::dh_prime_bytes();
        assert!(!check_dh_range(&[1u8; 257], &prime));
        assert!(!check_dh_range(&[], &prime));
        let mut lower = [0u8; 256];
        lower[7] = 1; // exactly 2^(2048-64): not strictly greater
        assert!(!check_dh_range(&lower, &prime));
        lower[255] = 1;
        assert!(check_dh_range(&lower, &prime));
        // prime - 2^(2048-64) is not strictly smaller; one less is.
        let mut upper = prime.clone();
        let mut borrow = 1u16;
        for index in (0..=7).rev() {
            let byte = u16::from(upper[index]);
            if byte >= borrow {
                upper[index] = u8::try_from(byte - borrow).expect("fits");
                borrow = 0;
            } else {
                upper[index] = u8::try_from(byte + 256 - borrow).expect("fits");
                borrow = 1;
            }
        }
        assert!(!check_dh_range(&upper, &prime));
        upper[255] -= 1;
        assert!(check_dh_range(&upper, &prime));
    }

    #[test]
    fn dh_g_must_be_a_valid_generator_for_the_prime() {
        // Issue #23 item 3: MTProto generator rules for the current
        // prime admit g = 3, 4, 7 only.
        let prime = prime::dh_prime_bytes();
        for g in [3, 4, 7] {
            assert!(is_valid_g(g, &prime), "g={g}");
        }
        for g in [-3, 0, 1, 2, 5, 6, 8] {
            assert!(!is_valid_g(g, &prime), "g={g}");
        }
    }

    #[test]
    fn new_nonce_hash1_is_verified_against_the_auth_key() {
        // Issue #23 item 1: dh_gen_ok is unencrypted; its
        // new_nonce_hash1 must prove the server derived the same key.
        let new_nonce = [7u8; 32];
        let auth_key = [9u8; 256];
        let aux_hash = &Sha1::digest(auth_key)[..8];
        let expected =
            Sha1::digest([new_nonce.as_slice(), &[1u8], aux_hash].concat())[4..20].to_vec();
        assert!(verify_new_nonce_hash1(&new_nonce, &auth_key, &expected));
        let mut tampered = expected.clone();
        tampered[0] ^= 1;
        assert!(!verify_new_nonce_hash1(&new_nonce, &auth_key, &tampered));
        assert!(!verify_new_nonce_hash1(&new_nonce, &[8u8; 256], &expected));
        assert!(!verify_new_nonce_hash1(
            &new_nonce,
            &auth_key,
            &expected[..15]
        ));
    }
    #[test]
    fn auth_key_debug_redacts_the_key() {
        let auth = AuthKey {
            key: [0xab; 256],
            server_salt: 7,
            time_offset: Some(0.0),
        };
        let debug = format!("{auth:?}");
        assert!(!debug.contains("171"), "{debug}");
    }
}
