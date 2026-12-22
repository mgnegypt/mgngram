// AES-256 IGE and CTR, mirroring Kurigram's `pyrogram.crypto.aes`.
// IGE is the MTProto message cipher; CTR is the obfuscated-transport cipher.

use aes::Aes256;
use aes::cipher::{Array, BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};

/// An AES input that was not a whole number of blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidLength(pub usize);

impl std::fmt::Display for InvalidLength {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AES-IGE data length {} is not a multiple of 16", self.0)
    }
}

impl std::error::Error for InvalidLength {}

fn xor_block(a: &[u8], b: &[u8]) -> [u8; 16] {
    let mut out = [0u8; 16];
    for i in 0..16 {
        out[i] = a[i] ^ b[i];
    }
    out
}

/// Encrypts `data` with AES-256-IGE. `iv` is the 32-byte IGE IV (two blocks).
///
/// # Errors
///
/// Returns [`InvalidLength`] when `data` is not a multiple of 16 bytes.
pub fn ige256_encrypt(
    data: &[u8],
    key: &[u8; 32],
    iv: &[u8; 32],
) -> Result<Vec<u8>, InvalidLength> {
    ige256(data, key, iv, true)
}

/// Decrypts `data` with AES-256-IGE.
///
/// # Errors
///
/// Returns [`InvalidLength`] when `data` is not a multiple of 16 bytes.
pub fn ige256_decrypt(
    data: &[u8],
    key: &[u8; 32],
    iv: &[u8; 32],
) -> Result<Vec<u8>, InvalidLength> {
    ige256(data, key, iv, false)
}

fn ige256(
    data: &[u8],
    key: &[u8; 32],
    iv: &[u8; 32],
    encrypt: bool,
) -> Result<Vec<u8>, InvalidLength> {
    if !data.len().is_multiple_of(16) {
        return Err(InvalidLength(data.len()));
    }
    let cipher = Aes256::new(key.into());
    let mut iv_1: [u8; 16] = iv[..16].try_into().expect("16 bytes");
    let mut iv_2: [u8; 16] = iv[16..].try_into().expect("16 bytes");
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.as_chunks::<16>().0 {
        if encrypt {
            let mut block = Array::from(xor_block(chunk, &iv_1));
            cipher.encrypt_block(&mut block);
            iv_1 = xor_block(&block, &iv_2);
            out.extend_from_slice(&iv_1);
            iv_2.copy_from_slice(chunk);
        } else {
            let mut block = Array::from(xor_block(chunk, &iv_2));
            cipher.decrypt_block(&mut block);
            iv_2 = xor_block(&block, &iv_1);
            out.extend_from_slice(&iv_2);
            iv_1.copy_from_slice(chunk);
        }
    }
    Ok(out)
}

/// A stateful AES-256-CTR stream, as used by the obfuscated transports.
/// Encryption and decryption are the same operation. The counter is the
/// 16-byte IV incremented big-endian, exactly as Kurigram's `ctr` does, and
/// partial blocks carry over between calls.
#[derive(Clone)]
pub struct Ctr256 {
    cipher: Aes256,
    counter: [u8; 16],
    keystream: [u8; 16],
    offset: usize,
}

impl Ctr256 {
    /// Creates a CTR stream from a 32-byte key and 16-byte IV.
    #[must_use]
    pub fn new(key: &[u8; 32], iv: &[u8; 16]) -> Self {
        let cipher = Aes256::new(key.into());
        let mut keystream = Array::from(*iv);
        cipher.encrypt_block(&mut keystream);
        Self {
            cipher,
            counter: *iv,
            keystream: keystream.into(),
            offset: 0,
        }
    }

    /// Applies the keystream to `data` in place, advancing the stream.
    pub fn apply(&mut self, data: &mut [u8]) {
        for byte in data.iter_mut() {
            *byte ^= self.keystream[self.offset];
            self.offset += 1;
            if self.offset == 16 {
                self.offset = 0;
                for k in (0..16).rev() {
                    self.counter[k] = self.counter[k].wrapping_add(1);
                    if self.counter[k] != 0 {
                        break;
                    }
                }
                let mut block = Array::from(self.counter);
                self.cipher.encrypt_block(&mut block);
                self.keystream = block.into();
            }
        }
    }

    /// Returns `data` with the keystream applied, advancing the stream.
    pub fn process(&mut self, data: &[u8]) -> Vec<u8> {
        let mut out = data.to_vec();
        self.apply(&mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seq<const N: usize>(start: u8) -> [u8; N] {
        let mut out = [0u8; N];
        for (i, byte) in out.iter_mut().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            {
                *byte = start + i as u8;
            }
        }
        out
    }

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn ige_matches_reference_vector() {
        // Cross-checked against OpenSSL AES-256-ECB blocks chained the way
        // Kurigram's pure-Python ige() chains them.
        let key = seq::<32>(0);
        let iv = seq::<32>(32);
        let data: Vec<u8> = (0u8..48).collect();
        let encrypted = ige256_encrypt(&data, &key, &iv).unwrap();
        assert_eq!(
            encrypted,
            unhex(
                "42e66e1a756cccf5b27acc47523ad074ee39bf54e3db37bbdf415df6b400fca977f708327c9e9341cc3dc8efd31e7646"
            )
        );
        assert_eq!(ige256_decrypt(&encrypted, &key, &iv).unwrap(), data);
        assert_eq!(ige256_encrypt(&[1, 2, 3], &key, &iv), Err(InvalidLength(3)));
    }

    #[test]
    fn ctr_matches_reference_vector_and_carries_partial_blocks() {
        let key = seq::<32>(0);
        let iv = seq::<16>(32);
        let mut ctr = Ctr256::new(&key, &iv);
        let keystream = ctr.process(&[0u8; 32]);
        assert_eq!(
            keystream,
            unhex("61a6936e4e8f101c1cc1f993b542a0d4b3b2f089cd2a435206ca05f23127a19b")
        );

        // Splitting the input must not change the stream.
        let mut whole = Ctr256::new(&key, &iv);
        let mut split = Ctr256::new(&key, &iv);
        let data: Vec<u8> = (0u8..100).collect();
        let expected = whole.process(&data);
        let mut got = split.process(&data[..1]);
        got.extend(split.process(&data[1..17]));
        got.extend(split.process(&data[17..]));
        assert_eq!(got, expected);
    }
}
