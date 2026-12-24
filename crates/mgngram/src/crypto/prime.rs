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

fn mul_mod(left: u64, right: u64, modulus: u64) -> u64 {
    // The remainder is below `modulus`, which fits in a `u64`.
    u64::try_from((u128::from(left) * u128::from(right)) % u128::from(modulus))
        .expect("remainder below the modulus fits in u64")
}

fn pow_mod(mut base: u64, mut exponent: u64, modulus: u64) -> u64 {
    let mut result = 1u64;
    base %= modulus;
    while exponent > 0 {
        if exponent & 1 == 1 {
            result = mul_mod(result, base, modulus);
        }
        base = mul_mod(base, base, modulus);
        exponent >>= 1;
    }
    result
}

/// Deterministic Miller-Rabin primality test for the full `u64` range,
/// using the known seven-base set that is exact below 2^64. A prime
/// `pq` can never be a product of two primes, so it is rejected here
/// in microseconds instead of burning the whole Pollard budget.
fn is_prime(candidate: u64) -> bool {
    if candidate < 2 {
        return false;
    }
    for small in [2u64, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37] {
        if candidate == small {
            return true;
        }
        if candidate.is_multiple_of(small) {
            return false;
        }
    }
    // Write candidate - 1 as odd_part * 2^power_of_two.
    let mut odd_part = candidate - 1;
    let power_of_two = odd_part.trailing_zeros();
    odd_part >>= power_of_two;
    for base in [2u64, 325, 9_375, 28_178, 450_775, 9_780_504, 1_795_265_022] {
        let base_mod = base % candidate;
        if base_mod == 0 {
            continue;
        }
        let mut witness = pow_mod(base_mod, odd_part, candidate);
        if witness == 1 || witness == candidate - 1 {
            continue;
        }
        let mut composite = true;
        for _ in 1..power_of_two {
            witness = mul_mod(witness, witness, candidate);
            if witness == candidate - 1 {
                composite = false;
                break;
            }
        }
        if composite {
            return false;
        }
    }
    true
}

/// Total Pollard iterations shared across every seed and the
/// backtracking loop. A legitimate `pq` (a product of two roughly
/// 32-bit primes) factors in about 2^16 steps, so this budget is
/// generous for the real case while capping the total work an
/// untrusted `resPQ` can force, instead of a per-seed bound whose
/// cost multiplies across retries (issue #23, Codex P1).
const MAX_FACTOR_WORK: u64 = 1 << 22;

/// Factors `pq` into one of its prime factors with Pollard's rho (Brent's
/// variant), as Kurigram's `decompose` does. The seeds are fixed instead of
/// random so the result is reproducible; `pq` is at most 64-bit here.
///
/// Returns `None` when `pq` cannot be a product of two primes (`pq < 4`
/// or prime) or no seed finds a factor within the shared work budget:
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
    if is_prime(pq) {
        return None;
    }
    // Deterministic seeds derived from pq, retried under one shared
    // work budget so the retries cannot multiply the total cost.
    let mut budget = MAX_FACTOR_WORK;
    (1..=64).find_map(|seed| pollard_brent(pq, seed, &mut budget))
}

#[allow(clippy::many_single_char_names, clippy::cast_possible_truncation)]
fn pollard_brent(pq: u64, seed: u64, budget: &mut u64) -> Option<u64> {
    let pq128 = u128::from(pq);
    let mul = |a: u64, b: u64| -> u64 { ((u128::from(a) * u128::from(b)) % pq128) as u64 };
    let f = |x: u64, c: u64| -> u64 { ((u128::from(mul(x, x)) + u128::from(c)) % pq128) as u64 };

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
            if *budget == 0 {
                return None;
            }
            *budget -= 1;
            y = f(y, c);
        }
        let mut k = 0;
        while k < r && g == 1 {
            ys = y;
            for _ in 0..m.min(r - k) {
                if *budget == 0 {
                    return None;
                }
                *budget -= 1;
                y = f(y, c);
                q = mul(q, x.abs_diff(y));
            }
            g = gcd(q, pq);
            k += m;
        }
        r *= 2;
    }
    if g == pq {
        // Backtracking draws from the same shared budget: an unbounded
        // loop here is the same DoS as unbounded seed retries.
        while *budget > 0 {
            *budget -= 1;
            ys = f(ys, c);
            g = gcd(x.abs_diff(ys), pq);
            if g > 1 {
                break;
            }
        }
    }
    // Only a proper factor satisfies the contract; an exhausted
    // backtrack can leave g == 1, which is not a factor.
    if g > 1 && g < pq { Some(g) } else { None }
}

/// Computes `base^exponent mod modulus` on big-endian byte strings, returning
/// exactly `modulus.len()` bytes. This is the DH operation both for the
/// public value `g^b mod p` and the auth key `g_ab mod p`.
#[must_use]
pub fn modpow_bytes(base: &[u8], exponent: &[u8], modulus: &[u8]) -> Vec<u8> {
    let base = BigUint::from_bytes_be(base);
    let exponent = BigUint::from_bytes_be(exponent);
    let modulus = BigUint::from_bytes_be(modulus);
    if modulus == BigUint::ZERO {
        // A zero modulus has no residue; return empty instead of
        // panicking on division by zero (issue #25). Callers validate
        // the DH prime before this point, so empty means invalid input.
        return Vec::new();
    }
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
    fn decompose_rejects_prime_near_u64_max_without_burning_the_budget() {
        // Issue #23 / Codex P1: 2^64 - 59 is prime and fits the 8-byte
        // resPQ length check. Before the Miller-Rabin rejection and the
        // shared work budget, every one of the 64 seeds ran its own
        // 2^24 Brent bound on it, on the order of billions of modular
        // multiplications inside the auth handshake; this call did not
        // finish in test time. It must now return None immediately.
        assert_eq!(decompose(u64::MAX - 58), None);
        assert!(is_prime(u64::MAX - 58));
        assert!(!is_prime(1_229_739_323u64 * 1_402_015_859));
    }

    #[test]
    fn decompose_never_returns_a_non_factor() {
        // Exhausted backtracking used to be able to return Some(1).
        // Whatever decompose returns must be a proper factor.
        for pq in [9u64, 15, 21, 25, 27, 49, 121, 999_999_937 * 999_999_929] {
            if let Some(factor) = decompose(pq) {
                assert!(factor > 1 && factor < pq && pq % factor == 0, "pq={pq}");
            }
        }
    }

    #[test]
    fn decompose_factors_largest_legitimate_pq_within_the_shared_budget() {
        // The shared budget must not reject the legitimate worst case:
        // a product of the two largest 32-bit primes, close to 2^64.
        let pq = 4_294_967_291u64 * 4_294_967_279;
        let factor = decompose(pq).expect("largest legitimate pq factors");
        assert!(factor == 4_294_967_291 || factor == 4_294_967_279);
    }

    #[test]
    fn dh_prime_is_256_bytes() {
        assert_eq!(CURRENT_DH_PRIME.len(), 512);
        assert_eq!(dh_prime_bytes().len(), 256);
    }

    #[test]
    fn modpow_zero_modulus_does_not_panic() {
        assert_eq!(modpow_bytes(&[2], &[10], &[0]), Vec::<u8>::new());
        assert_eq!(modpow_bytes(&[2], &[10], &[]), Vec::<u8>::new());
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
