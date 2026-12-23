// Diffie-Hellman prime and PQ factorization, mirroring Kurigram's
// `pyrogram.crypto.prime`.

use num_bigint::BigUint;

/// The current Telegram DH prime, as a hex string.
pub const CURRENT_DH_PRIME: &str = concat!(
    "C71CAEB9C6B1C9048E6C522F70F13F73980D40238E3E21C14934D037563D930F",
    "48198A0AA7C14058229493D22530F4DBFA336F6E0AC925139543AED44CCE7C37",
    "20FD51F69458705AC68CD4FE6B6B13ABDC9746512969328454F18FAF8C595F64",
    "2477FE96BB2A941D5BCD1D4AC8CC49880708FA9B378E3C4F3A9060BEE67CF9A4",
    "A4A695811051907E162753B56B0F6B410DBA74D8A84B2A14B3144E0EF1284754",
    "FD17ED950D5965B4B9DD46582DB1178D169C6BC465B0D6FF9CA3928FEF5B9AE4",
    "E418FC15E83EBEA0F87FA9FF5EED70050DED2849F47BF959D956850CE929851F",
    "0D8115F635B105EE2E4E15D04B2454BF6F4FADF034B10403119CD8E3B92FCC5B",
);

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Factors `pq` into one of its prime factors with Pollard's rho (Brent's
/// variant), as Kurigram's `decompose` does. The seeds are fixed instead of
/// random so the result is reproducible; `pq` is at most 64-bit here.
///
/// Returns `None` when `pq` cannot be a product of two primes (`pq < 4`
/// or prime) or no seed finds a factor within the bounded retries:
/// `resPQ` arrives unencrypted, so an unfactorable `pq` must fail fast
/// instead of looping forever on a worker thread (issue #23).
#[must_use]
pub fn decompose(pq: u64) -> Option<u64> {
    if pq < 4 {
        return None;
    }
    if pq.is_multiple_of(2) {
        return Some(2);
    }
    // Deterministic seeds derived from pq, retried a bounded number of
    // times; a prime pq never yields a factor.
    (1..=64).find_map(|seed| pollard_brent(pq, seed))
}

#[allow(clippy::many_single_char_names, clippy::cast_possible_truncation)]
fn pollard_brent(pq: u64, seed: u64) -> Option<u64> {
    let pq128 = u128::from(pq);
    let mul_mod = |a: u64, b: u64| -> u64 { ((u128::from(a) * u128::from(b)) % pq128) as u64 };
    let f =
        |x: u64, c: u64| -> u64 { ((u128::from(mul_mod(x, x)) + u128::from(c)) % pq128) as u64 };

    let mut y = seed % pq;
    let c = (seed * 2 + 1) % pq;
    let m = 128u64;
    let mut g = 1u64;
    let mut r = 1u64;
    let mut q = 1u64;
    let mut x = 0u64;
    let mut ys = 0u64;

    while g == 1 {
        x = y;
        for _ in 0..r {
            y = f(y, c);
        }
        let mut k = 0;
        while k < r && g == 1 {
            ys = y;
            for _ in 0..m.min(r - k) {
                y = f(y, c);
                q = mul_mod(q, x.abs_diff(y));
            }
            g = gcd(q, pq);
            k += m;
        }
        r *= 2;
        if r > (1 << 24) {
            return None;
        }
    }
    if g == pq {
        // Bounded backtracking: the cycle length is at most pq, and an
        // unbounded loop here is the same DoS as unbounded seed retries.
        for _ in 0..(1 << 24) {
            ys = f(ys, c);
            g = gcd(x.abs_diff(ys), pq);
            if g > 1 {
                break;
            }
        }
    }
    if g == pq { None } else { Some(g) }
}

/// Computes `base^exponent mod modulus` on big-endian byte strings, returning
/// exactly `modulus.len()` bytes. This is the DH operation both for the
/// public value `g^b mod p` and the auth key `g_ab mod p`.
#[must_use]
pub fn modpow_bytes(base: &[u8], exponent: &[u8], modulus: &[u8]) -> Vec<u8> {
    let base = BigUint::from_bytes_be(base);
    let exponent = BigUint::from_bytes_be(exponent);
    let modulus = BigUint::from_bytes_be(modulus);
    let result = base.modpow(&exponent, &modulus).to_bytes_be();
    let mut out = vec![0u8; modulus.to_bytes_be().len().max(result.len())];
    let start = out.len() - result.len();
    out[start..].copy_from_slice(&result);
    out.truncate(modulus_len(&modulus));
    out
}

fn modulus_len(modulus: &BigUint) -> usize {
    modulus.to_bytes_be().len()
}

/// The DH prime as big-endian bytes.
///
/// # Panics
///
/// Panics if the built-in prime is not valid hex, which cannot happen for
/// the constant in this module.
#[must_use]
pub fn dh_prime_bytes() -> Vec<u8> {
    BigUint::parse_bytes(CURRENT_DH_PRIME.as_bytes(), 16)
        .expect("valid hex prime")
        .to_bytes_be()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decompose_factors_pq() {
        // 0x17ED48941A08F981 = 1229739323 * 1402015859 (MTProto example size).
        let pq = 1_229_739_323u64 * 1_402_015_859;
        let factor = decompose(pq).expect("composite pq factors");
        assert!(factor == 1_229_739_323 || factor == 1_402_015_859);
        assert_eq!(pq % factor, 0);
        assert_eq!(decompose(2 * 999_999_937), Some(2));
    }

    #[test]
    fn decompose_rejects_unfactorable_pq_instead_of_looping() {
        // Issue #23 item 4: resPQ is unencrypted, so pq = 1 or a prime
        // must fail fast instead of pegging a worker forever.
        assert_eq!(decompose(0), None);
        assert_eq!(decompose(1), None);
        assert_eq!(decompose(3), None);
        assert_eq!(decompose(999_999_937), None);
    }

    #[test]
    fn dh_prime_is_256_bytes() {
        assert_eq!(CURRENT_DH_PRIME.len(), 512);
        assert_eq!(dh_prime_bytes().len(), 256);
    }

    #[test]
    fn modpow_matches_small_case_and_pads() {
        // 2^10 mod 1000 = 24, padded to the modulus length (2 bytes).
        assert_eq!(modpow_bytes(&[2], &[10], &[0x03, 0xE8]), vec![0, 24]);
        // g^b then (g^b)^a == (g^a)^b mod p, the DH agreement.
        let p = dh_prime_bytes();
        let a = [3u8; 32];
        let b = [5u8; 32];
        let g_a = modpow_bytes(&[3], &a, &p);
        let g_b = modpow_bytes(&[3], &b, &p);
        assert_eq!(g_a.len(), 256);
        assert_eq!(modpow_bytes(&g_b, &a, &p), modpow_bytes(&g_a, &b, &p));
    }
}
