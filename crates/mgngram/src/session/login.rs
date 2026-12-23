// Authorization flows over a session: bot token, phone code, QR login
// token, and two-step verification password (SRP), mirroring Kurigram's
// auth methods and `pyrogram.utils.crypto.compute_password_check`.

use num_bigint::BigUint;
use sha2::{Digest, Sha256, Sha512};

use mgngram_tl::generated::functions::{account, auth};
use mgngram_tl::generated::types::{
    CodeSettings, InputCheckPasswordSRP, PasswordKdfAlgo, account as account_types,
    auth as auth_types,
};

use super::session::{Session, SessionError};

impl Session {
    /// Logs in as a bot with its token.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when the authorization fails.
    pub async fn import_bot_authorization(
        &self,
        api_id: i32,
        api_hash: &str,
        bot_token: &str,
    ) -> Result<auth_types::Authorization, SessionError> {
        self.invoke(&auth::ImportBotAuthorization {
            flags: 0,
            api_id,
            api_hash: api_hash.to_owned(),
            bot_auth_token: bot_token.to_owned(),
        })
        .await
    }

    /// Requests a login code for a phone number.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when the request fails.
    pub async fn send_code(
        &self,
        phone_number: &str,
        api_id: i32,
        api_hash: &str,
    ) -> Result<auth_types::SentCode, SessionError> {
        self.invoke(&auth::SendCode {
            phone_number: phone_number.to_owned(),
            api_id,
            api_hash: api_hash.to_owned(),
            settings: Box::new(CodeSettings::CodeSettings {
                allow_flashcall: false,
                current_number: false,
                allow_app_hash: false,
                allow_missed_call: false,
                allow_firebase: false,
                unknown_number: false,
                logout_tokens: None,
                token: None,
                app_sandbox: None,
            }),
        })
        .await
    }

    /// Signs in with a phone code.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when sign-in fails (including
    /// `SESSION_PASSWORD_NEEDED` for two-step verification).
    pub async fn sign_in(
        &self,
        phone_number: &str,
        phone_code_hash: &str,
        phone_code: &str,
    ) -> Result<auth_types::Authorization, SessionError> {
        self.invoke(&auth::SignIn {
            phone_number: phone_number.to_owned(),
            phone_code_hash: phone_code_hash.to_owned(),
            phone_code: Some(phone_code.to_owned()),
            email_verification: None,
        })
        .await
    }

    /// Signs up a new account after `send_code`.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when sign-up fails.
    pub async fn sign_up(
        &self,
        phone_number: &str,
        phone_code_hash: &str,
        first_name: &str,
        last_name: &str,
    ) -> Result<auth_types::Authorization, SessionError> {
        self.invoke(&auth::SignUp {
            no_joined_notifications: false,
            phone_number: phone_number.to_owned(),
            phone_code_hash: phone_code_hash.to_owned(),
            first_name: first_name.to_owned(),
            last_name: last_name.to_owned(),
        })
        .await
    }

    /// Exports a QR login token.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when the request fails.
    pub async fn export_login_token(
        &self,
        api_id: i32,
        api_hash: &str,
    ) -> Result<auth_types::LoginToken, SessionError> {
        self.invoke(&auth::ExportLoginToken {
            api_id,
            api_hash: api_hash.to_owned(),
            except_ids: Vec::new(),
        })
        .await
    }

    /// Completes QR login after the token was accepted on another device.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when the request fails.
    pub async fn import_login_token(
        &self,
        token: Vec<u8>,
    ) -> Result<auth_types::LoginToken, SessionError> {
        self.invoke(&auth::ImportLoginToken { token }).await
    }

    /// Checks the two-step verification password (SRP) and logs in.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when the password check fails.
    pub async fn check_password(
        &self,
        password: &str,
    ) -> Result<auth_types::Authorization, SessionError> {
        let account_password = self.invoke(&account::GetPassword {}).await?;
        // PBKDF2-HMAC-SHA512 with 100,000 iterations is CPU-bound;
        // keep it off the async executor thread (issue #23 item 2).
        let password = password.to_owned();
        let check = tokio::task::spawn_blocking(move || {
            compute_password_check(&account_password, &password)
        })
        .await
        .map_err(|_| SessionError::Malformed("password check task failed".to_owned()))?
        .ok_or_else(|| {
            SessionError::Malformed("no password set or invalid SRP parameters".to_owned())
        })?;
        self.invoke(&auth::CheckPassword {
            password: Box::new(check),
        })
        .await
    }
}

fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

fn hmac_sha512(key: &[u8], data: &[u8]) -> [u8; 64] {
    let mut key_block = [0u8; 128];
    if key.len() > 128 {
        key_block[..64].copy_from_slice(&Sha512::digest(key));
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }
    let inner: Vec<u8> = key_block
        .iter()
        .map(|byte| byte ^ 0x36)
        .chain(data.iter().copied())
        .collect();
    let inner_hash = Sha512::digest(&inner);
    let outer: Vec<u8> = key_block
        .iter()
        .map(|byte| byte ^ 0x5c)
        .chain(inner_hash.iter().copied())
        .collect();
    Sha512::digest(&outer).into()
}

fn pbkdf2_hmac_sha512(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 64] {
    let mut block = salt.to_vec();
    block.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac_sha512(password, &block);
    let mut result = u;
    for _ in 1..iterations {
        u = hmac_sha512(password, &u);
        for index in 0..64 {
            result[index] ^= u[index];
        }
    }
    result
}

fn compute_password_hash(salt1: &[u8], salt2: &[u8], password: &str) -> [u8; 32] {
    let hash1 = sha256(&[salt1, password.as_bytes(), salt1].concat());
    let hash2 = sha256(&[salt2, &hash1, salt2].concat());
    let hash3 = pbkdf2_hmac_sha512(&hash2, salt1, 100_000);
    sha256(&[salt2, &hash3, salt2].concat())
}

fn to_256(value: &BigUint) -> Option<Vec<u8>> {
    let bytes = value.to_bytes_be();
    if bytes.len() > 256 {
        return None;
    }
    let mut out = vec![0u8; 256];
    out[256 - bytes.len()..].copy_from_slice(&bytes);
    Some(out)
}

/// Miller-Rabin probable-prime test with the first prime bases.
/// Server-supplied SRP parameters are untrusted, so `p` and
/// `(p - 1) / 2` are both checked before any modular exponentiation
/// with them (issue #23 item 2).
fn is_probable_prime(n: &BigUint) -> bool {
    let two = BigUint::from(2u8);
    if *n < two {
        return false;
    }
    const BASES: [u32; 12] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];
    for base in BASES {
        let base = BigUint::from(base);
        if *n == base {
            return true;
        }
        if n % &base == BigUint::from(0u8) {
            return false;
        }
    }
    let n_minus_one = n - BigUint::from(1u8);
    let mut d = n_minus_one.clone();
    let mut s = 0u32;
    while &d % &two == BigUint::from(0u8) {
        d /= &two;
        s += 1;
    }
    'bases: for base in BASES {
        let mut x = BigUint::from(base).modpow(&d, n);
        if x == BigUint::from(1u8) || x == n_minus_one {
            continue;
        }
        for _ in 1..s {
            x = (&x * &x) % n;
            if x == n_minus_one {
                continue 'bases;
            }
        }
        return false;
    }
    true
}

/// Validates server-supplied SRP parameters before use: `p` must be
/// a 256-byte 2048-bit safe prime, `g` a valid MTProto generator
/// (2..=7 and a quadratic residue mod `p`, so it generates the
/// order-`(p-1)/2` subgroup), and `srp_B` must satisfy
/// `0 < B < p`. Returns `(p, g, B padded to 256 bytes)`; the padded
/// form is what the SRP hashes are computed over.
fn validate_srp_params(
    p_bytes: &[u8],
    g: i32,
    b_bytes: &[u8],
) -> Option<(BigUint, BigUint, Vec<u8>)> {
    if p_bytes.len() != 256 || p_bytes[0] & 0x80 == 0 {
        return None;
    }
    let p = BigUint::from_bytes_be(p_bytes);
    let q = (&p - BigUint::from(1u8)) / BigUint::from(2u8);
    if !is_probable_prime(&p) || !is_probable_prime(&q) {
        return None;
    }
    if !(2..=7).contains(&g) {
        return None;
    }
    let g_value = BigUint::from(u32::try_from(g).ok()?);
    if g_value.modpow(&q, &p) != BigUint::from(1u8) {
        return None;
    }
    if b_bytes.len() > 256 {
        return None;
    }
    let b_value = BigUint::from_bytes_be(b_bytes);
    if b_value == BigUint::from(0u8) || b_value >= p {
        return None;
    }
    Some((p, g_value, to_256(&b_value)?))
}

/// Computes the SRP password check, as Kurigram's `compute_password_check`.
///
/// # Panics
///
/// Panics if the operating system random source fails.
#[must_use]
#[allow(clippy::many_single_char_names)]
pub fn compute_password_check(
    account_password: &account_types::Password,
    password: &str,
) -> Option<InputCheckPasswordSRP> {
    let account_types::Password::Password {
        current_algo,
        srp_B: srp_b,
        srp_id,
        ..
    } = account_password;
    let algo = current_algo.as_deref()?;
    let PasswordKdfAlgo::PasswordKdfAlgoSHA256SHA256PBKDF2HMACSHA512iter100000SHA256ModPow {
        salt1,
        salt2,
        g,
        p: p_bytes,
    } = algo
    else {
        return None;
    };
    let b_bytes = srp_b.as_ref()?;
    let srp_id = (*srp_id)?;

    let (p, g_value, b_padded) = validate_srp_params(p_bytes, *g, b_bytes)?;
    let g_bytes = to_256(&g_value)?;
    let b_value = BigUint::from_bytes_be(&b_padded);

    let x = BigUint::from_bytes_be(&compute_password_hash(salt1, salt2, password));
    let g_x = g_value.modpow(&x, &p);
    let k = BigUint::from_bytes_be(&sha256(&[p_bytes.as_slice(), &g_bytes].concat()));
    let kg_x = (&k * &g_x) % &p;

    let (a, a_bytes, u) = loop {
        let mut a_bytes_raw = [0u8; 256];
        getrandom::fill(&mut a_bytes_raw).expect("OS random source");
        let a = BigUint::from_bytes_be(&a_bytes_raw);
        let a_public = g_value.modpow(&a, &p);
        let a_bytes = to_256(&a_public)?;
        let u = BigUint::from_bytes_be(&sha256(&[a_bytes.as_slice(), &b_padded].concat()));
        if u > BigUint::from(0u8) {
            break (a, a_bytes, u);
        }
    };

    let g_b = if b_value >= kg_x {
        (&b_value - &kg_x) % &p
    } else {
        (&b_value + &p - &kg_x) % &p
    };
    let s = g_b.modpow(&(&a + &u * &x), &p);
    let k_bytes = sha256(&to_256(&s)?);

    let p_hash = sha256(p_bytes);
    let g_hash = sha256(&g_bytes);
    let mut xor_hash = [0u8; 32];
    for index in 0..32 {
        xor_hash[index] = p_hash[index] ^ g_hash[index];
    }
    let m1 = sha256(
        &[
            xor_hash.as_slice(),
            &sha256(salt1),
            &sha256(salt2),
            &a_bytes,
            &b_padded,
            &k_bytes,
        ]
        .concat(),
    );

    Some(InputCheckPasswordSRP::InputCheckPasswordSRP {
        srp_id,
        A: a_bytes,
        M1: m1.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pbkdf2_hmac_sha512_matches_rfc7914_vector() {
        // PBKDF2-HMAC-SHA512("password", "salt", 1, 64), cross-checked
        // against Python hashlib.pbkdf2_hmac.
        let derived = pbkdf2_hmac_sha512(b"password", b"salt", 1);
        let expected = [
            0x86, 0x7f, 0x70, 0xcf, 0x1a, 0xde, 0x02, 0xcf, 0xf3, 0x75, 0x25, 0x99, 0xa3, 0xa5,
            0x3d, 0xc4, 0xaf, 0x34, 0xc7, 0xa6, 0x69, 0x81, 0x5a, 0xe5, 0xd5, 0x13, 0x55, 0x4e,
            0x1c, 0x8c, 0xf2, 0x52, 0xc0, 0x2d, 0x47, 0x0a, 0x28, 0x5a, 0x05, 0x01, 0xba, 0xd9,
            0x99, 0xbf, 0xe9, 0x43, 0xc0, 0x8f, 0x05, 0x02, 0x35, 0xd7, 0xd6, 0x8b, 0x1d, 0xa5,
            0x5e, 0x63, 0xf7, 0x3b, 0x60, 0xa5, 0x7f, 0xce,
        ];
        assert_eq!(derived, expected);
    }

    fn password_with(p: Vec<u8>, g: i32, srp_b: Vec<u8>) -> account_types::Password {
        account_types::Password::Password {
            has_recovery: false,
            has_secure_values: false,
            has_password: true,
            current_algo: Some(Box::new(
                PasswordKdfAlgo::PasswordKdfAlgoSHA256SHA256PBKDF2HMACSHA512iter100000SHA256ModPow {
                    salt1: vec![1, 2, 3],
                    salt2: vec![4, 5, 6],
                    g,
                    p,
                },
            )),
            srp_B: Some(srp_b),
            srp_id: Some(42),
            hint: None,
            email_unconfirmed_pattern: None,
            new_algo: Box::new(PasswordKdfAlgo::PasswordKdfAlgoUnknown),
            new_secure_algo: Box::new(
                mgngram_tl::generated::types::SecurePasswordKdfAlgo::SecurePasswordKdfAlgoUnknown,
            ),
            secure_random: Vec::new(),
            pending_reset_date: None,
            login_email_pattern: None,
        }
    }

    #[test]
    fn srp_rejects_zero_or_oversized_p() {
        // Issue #23 item 2: p == 0 panics in modpow and p longer
        // than 256 bytes is not a 2048-bit SRP prime.
        assert!(
            compute_password_check(&password_with(vec![0u8; 256], 3, vec![2]), "pw").is_none()
        );
        let mut long_p = vec![0xffu8; 257];
        long_p[256] = 0xfb;
        assert!(
            compute_password_check(&password_with(long_p, 3, vec![2]), "pw").is_none()
        );
    }

    #[test]
    fn srp_rejects_composite_p_and_bad_g() {
        // 256-byte odd composite (all-ones is divisible by 3, 5, ...)
        // and generators outside the MTProto 2..=7 range, plus a
        // non-residue g for the real DH prime, must be refused.
        assert!(
            compute_password_check(&password_with(vec![0xffu8; 256], 3, vec![2]), "pw").is_none()
        );
        let prime = crate::crypto::prime::dh_prime_bytes();
        assert!(
            compute_password_check(&password_with(prime.clone(), 1, vec![2]), "pw").is_none()
        );
        assert!(
            compute_password_check(&password_with(prime.clone(), 8, vec![2]), "pw").is_none()
        );
        assert!(
            compute_password_check(&password_with(prime, 2, vec![2]), "pw").is_none()
        );
    }

    #[test]
    fn srp_rejects_out_of_range_b() {
        let prime = crate::crypto::prime::dh_prime_bytes();
        assert!(
            compute_password_check(&password_with(prime.clone(), 3, vec![0]), "pw").is_none()
        );
        assert!(
            compute_password_check(&password_with(prime.clone(), 3, prime.clone()), "pw")
                .is_none()
        );
        let mut long_b = vec![0u8; 257];
        long_b[256] = 2;
        assert!(compute_password_check(&password_with(prime, 3, long_b), "pw").is_none());
    }

    #[test]
    fn srp_accepts_valid_parameters() {
        let prime = crate::crypto::prime::dh_prime_bytes();
        let check = compute_password_check(&password_with(prime, 3, vec![2]), "pw")
            .expect("valid SRP parameters");
        let InputCheckPasswordSRP::InputCheckPasswordSRP { srp_id, A, M1 } = check;
        assert_eq!(srp_id, 42);
        assert_eq!(A.len(), 256);
        assert_eq!(M1.len(), 32);
    }
}
