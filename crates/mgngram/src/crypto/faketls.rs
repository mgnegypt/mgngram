// The fake-TLS greeting an ee-prefixed `MTProxy` secret asks for, ported from
// Kurigram's `pyrogram.crypto.faketls`, which ports TDLib's TlsInit.cpp:
// every byte string, extension, and random length is TDLib's so the greeting
// is indistinguishable from a current Chrome ClientHello.

use num_bigint::BigUint;

use super::mtproto::constant_time_eq;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

const GREASE_SIZE: usize = 7;
const PADDING_TARGET_OFFSET: usize = 513;
const RANDOM_OFFSET: usize = 11;
const RANDOM_SIZE: usize = 32;

fn ech_payload_size() -> usize {
    static SIZE: OnceLock<usize> = OnceLock::new();
    *SIZE.get_or_init(|| [144, 176, 208, 240][random_below(4)])
}

fn random_bytes(length: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; length];
    getrandom::fill(&mut bytes).expect("OS random source");
    bytes
}

fn random_below(bound: usize) -> usize {
    // Rejection sampling, like Python's secrets.randbelow.
    let bits = bound.bit_width();
    loop {
        let mut raw = [0u8; 8];
        getrandom::fill(&mut raw).expect("OS random source");
        #[allow(clippy::cast_possible_truncation)]
        let value = (u64::from_le_bytes(raw) >> (64 - bits)) as usize;
        if value < bound {
            return value;
        }
    }
}

enum Op {
    String(&'static [u8]),
    Random(usize),
    Zero(usize),
    Domain,
    Grease(usize),
    BeginScope,
    EndScope,
    Key,
    MlKem768Key,
    Permutation(Vec<Vec<Op>>),
    Padding,
}

fn client_hello_ops() -> Vec<Op> {
    use Op::{
        BeginScope, Domain, EndScope, Grease, Key, MlKem768Key, Padding, Permutation, Random,
        String as S, Zero,
    };
    vec![
        S(b"\x16\x03\x01"),
        BeginScope,
        S(b"\x01\x00"),
        BeginScope,
        S(b"\x03\x03"),
        Zero(RANDOM_SIZE),
        S(b"\x20"),
        Random(32),
        S(b"\x00\x20"),
        Grease(0),
        S(b"\x13\x01\x13\x02\x13\x03\xc0\x2b\xc0\x2f\xc0\x2c\xc0\x30\xcc\xa9\xcc\xa8\xc0\x13\xc0\x14\x00\x9c\x00\x9d\x00\x2f\x00\x35\x01\x00"),
        BeginScope,
        Grease(2),
        S(b"\x00\x00"),
        Permutation(vec![
            vec![
                S(b"\x00\x00"),
                BeginScope,
                BeginScope,
                S(b"\x00"),
                BeginScope,
                Domain,
                EndScope,
                EndScope,
                EndScope,
            ],
            vec![S(b"\x00\x05\x00\x05\x01\x00\x00\x00\x00")],
            vec![
                S(b"\x00\x0a\x00\x0c\x00\x0a"),
                Grease(4),
                S(b"\x11\xec\x00\x1d\x00\x17\x00\x18"),
            ],
            vec![S(b"\x00\x0b\x00\x02\x01\x00")],
            vec![S(b"\x00\x0d\x00\x18\x00\x16\x09\x04\x09\x05\x09\x06\x04\x03\x08\x04\x04\x01\x05\x03\x08\x05\x05\x01\x08\x06\x06\x01")],
            vec![S(b"\x00\x10\x00\x0e\x00\x0c\x02h2\x08http/1.1")],
            vec![S(b"\x00\x12\x00\x00")],
            vec![S(b"\x00\x17\x00\x00")],
            vec![S(b"\x00\x1b\x00\x03\x02\x00\x02")],
            vec![S(b"\x00\x23\x00\x00")],
            vec![S(b"\x00\x2b\x00\x07\x06"), Grease(6), S(b"\x03\x04\x03\x03")],
            vec![S(b"\x00\x2d\x00\x02\x01\x01")],
            vec![
                S(b"\x00\x33\x04\xef\x04\xed"),
                Grease(4),
                S(b"\x00\x01\x00\x11\xec\x04\xc0"),
                MlKem768Key,
                Key,
                S(b"\x00\x1d\x00\x20"),
                Key,
            ],
            vec![S(b"\x44\xcd\x00\x05\x00\x03\x02h2")],
            vec![
                S(b"\xfe\x0d"),
                BeginScope,
                S(b"\x00\x00\x01\x00\x01"),
                Random(1),
                S(b"\x00\x20"),
                Key,
                BeginScope,
                Random(ech_payload_size()),
                EndScope,
                EndScope,
            ],
            vec![S(b"\xff\x01\x00\x01\x00")],
        ]),
        Grease(3),
        S(b"\x00\x01\x00"),
        Padding,
        EndScope,
        EndScope,
        EndScope,
    ]
}

fn generate_grease() -> [u8; GREASE_SIZE] {
    let mut grease = [0u8; GREASE_SIZE];
    getrandom::fill(&mut grease).expect("OS random source");
    for byte in &mut grease {
        *byte = (*byte & 0xf0) + 0x0a;
    }
    for index in (1..GREASE_SIZE).step_by(2) {
        if grease[index] == grease[index - 1] {
            grease[index] ^= 0x10;
        }
    }
    grease
}

fn curve25519_prime() -> BigUint {
    (BigUint::from(1u8) << 255usize) - BigUint::from(19u8)
}

fn curve25519_y_squared(x: &BigUint, prime: &BigUint) -> BigUint {
    ((x + BigUint::from(486_662u32)) * x + BigUint::from(1u8)) * x % prime
}

fn curve25519_double_x(x: &BigUint, prime: &BigUint) -> BigUint {
    let denominator = curve25519_y_squared(x, prime) * BigUint::from(4u8) % prime;
    let numerator = (x * x - BigUint::from(1u8)).modpow(&BigUint::from(2u8), prime);
    numerator * denominator.modpow(&(prime - BigUint::from(2u8)), prime) % prime
}

fn generate_curve25519_key() -> [u8; 32] {
    let prime = curve25519_prime();
    let residue_exponent = (&prime - BigUint::from(1u8)) / BigUint::from(2u8);
    let mut x = loop {
        let mut candidate = random_bytes(32);
        candidate[31] &= 0x7f;
        let x = BigUint::from_bytes_be(&candidate);
        if curve25519_y_squared(&x, &prime).modpow(&residue_exponent, &prime) == BigUint::from(1u8)
        {
            break x;
        }
    };
    for _ in 0..3 {
        x = curve25519_double_x(&x, &prime);
    }
    let bytes = x.to_bytes_le();
    let mut out = [0u8; 32];
    out[..bytes.len()].copy_from_slice(&bytes);
    out
}

fn generate_ml_kem_768_key() -> Vec<u8> {
    let mut key = Vec::with_capacity(384 * 3 + 32);
    for _ in 0..384 {
        let mut raw = [0u8; 8];
        getrandom::fill(&mut raw).expect("OS random source");
        let first = u32::from_le_bytes(raw[..4].try_into().expect("4 bytes")) % 3329;
        let second = u32::from_le_bytes(raw[4..].try_into().expect("4 bytes")) % 3329;
        #[allow(clippy::cast_possible_truncation)]
        {
            key.push(first as u8);
            key.push(((first >> 8) | ((second & 0x0f) << 4)) as u8);
            key.push((second >> 4) as u8);
        }
    }
    key.extend_from_slice(&random_bytes(32));
    key
}

struct HelloWriter<'a> {
    grease: [u8; GREASE_SIZE],
    domain: &'a [u8],
    out: Vec<u8>,
    scopes: Vec<usize>,
}

impl HelloWriter<'_> {
    fn render(&mut self, ops: &[Op]) {
        for op in ops {
            self.write(op);
        }
    }

    fn write(&mut self, op: &Op) {
        match op {
            Op::String(data) => self.out.extend_from_slice(data),
            Op::Random(length) => self.out.extend_from_slice(&random_bytes(*length)),
            Op::Zero(length) => self.out.resize(self.out.len() + length, 0),
            Op::Domain => self.out.extend_from_slice(self.domain),
            Op::Grease(seed) => {
                let byte = self.grease[*seed];
                self.out.extend_from_slice(&[byte, byte]);
            }
            Op::BeginScope => {
                self.scopes.push(self.out.len());
                self.out.extend_from_slice(&[0, 0]);
            }
            Op::EndScope => {
                let begin = self.scopes.pop().expect("balanced scopes");
                let size = self.out.len() - begin - 2;
                #[allow(clippy::cast_possible_truncation)]
                self.out[begin..begin + 2].copy_from_slice(&(size as u16).to_be_bytes());
            }
            Op::Key => self.out.extend_from_slice(&generate_curve25519_key()),
            Op::MlKem768Key => self.out.extend_from_slice(&generate_ml_kem_768_key()),
            Op::Permutation(parts) => {
                let mut rendered: Vec<Vec<u8>> = parts
                    .iter()
                    .map(|part| {
                        let mut writer = HelloWriter {
                            grease: self.grease,
                            domain: self.domain,
                            out: Vec::new(),
                            scopes: Vec::new(),
                        };
                        writer.render(part);
                        writer.out
                    })
                    .collect();
                for index in 0..rendered.len().saturating_sub(1) {
                    let target = index + random_below(rendered.len() - index);
                    rendered.swap(index, target);
                }
                for part in rendered {
                    self.out.extend_from_slice(&part);
                }
            }
            Op::Padding => {
                if self.out.len() < PADDING_TARGET_OFFSET {
                    let size = PADDING_TARGET_OFFSET - self.out.len();
                    self.write(&Op::String(b"\x00\x15"));
                    self.write(&Op::BeginScope);
                    self.write(&Op::Zero(size));
                    self.write(&Op::EndScope);
                }
            }
        }
    }
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut key_block = [0u8; 64];
    if key.len() > 64 {
        key_block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }
    let inner: Vec<u8> = key_block
        .iter()
        .map(|byte| byte ^ 0x36)
        .chain(data.iter().copied())
        .collect();
    let inner_hash = Sha256::digest(&inner);
    let outer: Vec<u8> = key_block
        .iter()
        .map(|byte| byte ^ 0x5c)
        .chain(inner_hash.iter().copied())
        .collect();
    Sha256::digest(&outer).into()
}

/// A built fake-TLS `ClientHello`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeTlsHello {
    /// The `ClientHello` TLS record, ready to go on the wire.
    pub record: Vec<u8>,
    /// Its random field, which the server's reply is checked against.
    pub random: [u8; 32],
}

/// Builds the greeting for `domain`, authenticated with the proxy's 16-byte
/// secret. `unix_time` is folded into the digest so a proxy can reject a
/// replayed greeting.
///
/// # Panics
///
/// Panics if the operating system random source fails.
#[must_use]
pub fn build_client_hello(domain: &str, secret: &[u8], unix_time: u32) -> FakeTlsHello {
    let mut writer = HelloWriter {
        grease: generate_grease(),
        domain: domain.as_bytes(),
        out: Vec::new(),
        scopes: Vec::new(),
    };
    writer.render(&client_hello_ops());
    let mut hello = writer.out;

    let mut digest = hmac_sha256(secret, &hello);
    let timestamp = unix_time.to_le_bytes();
    for index in 0..4 {
        digest[RANDOM_SIZE - 4 + index] ^= timestamp[index];
    }
    hello[RANDOM_OFFSET..RANDOM_OFFSET + RANDOM_SIZE].copy_from_slice(&digest);
    FakeTlsHello {
        record: hello,
        random: digest,
    }
}

/// Whether `response` came from a proxy that knows the secret.
#[must_use]
pub fn server_hello_is_authentic(response: &[u8], secret: &[u8], client_random: &[u8; 32]) -> bool {
    let end = RANDOM_OFFSET + RANDOM_SIZE;
    if response.len() < end {
        return false;
    }
    let server_random = &response[RANDOM_OFFSET..end];
    let mut zeroed = response.to_vec();
    zeroed[RANDOM_OFFSET..end].fill(0);
    let digest = hmac_sha256(secret, &[client_random.as_slice(), &zeroed].concat());
    // Constant-time: the digest is a MAC over the secret, so a
    // short-circuiting comparison would leak how many leading
    // bytes a forged ServerHello guessed right (issue #23).
    constant_time_eq(&digest, server_random)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_hello_has_tls_record_shape_and_authenticates() {
        let secret = [7u8; 16];
        let hello = build_client_hello("example.com", &secret, 1_700_000_000);
        assert_eq!(&hello.record[..3], &[0x16, 0x03, 0x01]);
        let record_length = usize::from(u16::from_be_bytes([hello.record[3], hello.record[4]]));
        assert_eq!(record_length + 5, hello.record.len());
        assert_eq!(
            &hello.record[RANDOM_OFFSET..RANDOM_OFFSET + RANDOM_SIZE],
            &hello.random
        );
        // The domain rides in the SNI extension.
        assert!(
            hello
                .record
                .windows(b"example.com".len())
                .any(|window| window == b"example.com")
        );
        // Recomputing the digest over the zeroed hello must reproduce the
        // random field apart from the timestamp bytes.
        let mut zeroed = hello.record.clone();
        zeroed[RANDOM_OFFSET..RANDOM_OFFSET + RANDOM_SIZE].fill(0);
        let mut digest = hmac_sha256(&secret, &zeroed);
        let timestamp = 1_700_000_000u32.to_le_bytes();
        for index in 0..4 {
            digest[RANDOM_SIZE - 4 + index] ^= timestamp[index];
        }
        assert_eq!(digest, hello.random);
    }

    #[test]
    fn server_hello_authentication() {
        let secret = [9u8; 16];
        let client_random = [3u8; 32];
        let mut response = vec![0x16, 0x03, 0x03, 0x00, 0x50];
        response.extend_from_slice(&[0x02, 0x00, 0x00, 0x46, 0x03, 0x03]);
        response.resize(11 + 32 + 40, 0xAB);
        let mut zeroed = response.clone();
        zeroed[RANDOM_OFFSET..RANDOM_OFFSET + RANDOM_SIZE].fill(0);
        let digest = hmac_sha256(&secret, &[client_random.as_slice(), &zeroed].concat());
        response[RANDOM_OFFSET..RANDOM_OFFSET + RANDOM_SIZE].copy_from_slice(&digest);
        assert!(server_hello_is_authentic(
            &response,
            &secret,
            &client_random
        ));
        assert!(!server_hello_is_authentic(
            &response,
            &[1u8; 16],
            &client_random
        ));
        assert!(!server_hello_is_authentic(
            &response[..20],
            &secret,
            &client_random
        ));
    }
}
