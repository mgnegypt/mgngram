// Session layer, mirroring Kurigram's `pyrogram.session` layout.

pub mod auth;
pub mod login;
#[allow(clippy::module_inception)]
pub mod session;

pub use auth::{AuthKey, create_auth_key};
pub use session::{Session, SessionError};

use std::time::Duration;

/// Declared reconnection backoff, mirroring Kurigram's session restart
/// numbers: `RETRY_DELAY` of 1 second doubling per retry
/// (`RETRY_DELAY * 2 ** (retry - 1)`), capped here at a declared
/// 60 seconds, with a declared attempt limit of `MAX_RETRIES` (10).
/// Both numbers are named in code and tests, never implicit, per the
/// phase 4 catch-up acceptance criteria.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconnectPolicy {
    /// Most reconnect attempts before giving up in a named state.
    pub max_attempts: u32,
    /// Delay before the first attempt; doubles every attempt.
    pub initial_delay: Duration,
    /// Upper bound for any single delay.
    pub max_delay: Duration,
}

impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 10,
            initial_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(60),
        }
    }
}

impl ReconnectPolicy {
    /// Delay before attempt `attempt` (1-based): the initial delay
    /// doubled per attempt, capped at `max_delay`. Attempts past the
    /// declared limit have no delay because they never run.
    #[must_use]
    pub fn delay_for_attempt(&self, attempt: u32) -> Option<Duration> {
        if attempt == 0 || attempt > self.max_attempts {
            return None;
        }
        // Double the duration itself, capped each step: a saturated
        // multiplier would freeze the delay below the cap for
        // attempts past 32 with a tiny initial delay.
        let mut delay = self.initial_delay.min(self.max_delay);
        for _ in 1..attempt {
            delay = delay.saturating_mul(2).min(self.max_delay);
        }
        Some(delay)
    }
}

/// Whether a session error is a final authentication failure: a revoked
/// or unregistered auth key, a revoked session, or a deactivated user.
/// These never enter the backoff loop like a network failure; the
/// client ends in a named terminal state requiring explicit
/// re-authorization, per the phase 4 catch-up acceptance criteria.
#[must_use]
pub fn is_terminal_auth_error(error: &SessionError) -> bool {
    match error {
        SessionError::Rpc { code, message } => {
            (*code == 401
                && matches!(
                    message.as_str(),
                    "AUTH_KEY_UNREGISTERED"
                        | "AUTH_KEY_INVALID"
                        | "SESSION_REVOKED"
                        | "SESSION_EXPIRED"
                        | "USER_DEACTIVATED"
                        | "USER_DEACTIVATED_BAN"
                ))
                // Telegram reports a duplicated auth key under 406,
                // and it invalidates the authorization the same way.
                || (*code == 406 && message == "AUTH_KEY_DUPLICATED")
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_schedule_and_attempt_limit_are_declared() {
        let policy = ReconnectPolicy::default();
        assert_eq!(policy.max_attempts, 10);
        let delays: Vec<u64> = (1..=10)
            .map(|attempt| policy.delay_for_attempt(attempt).unwrap().as_secs())
            .collect();
        assert_eq!(delays, [1, 2, 4, 8, 16, 32, 60, 60, 60, 60]);
        assert_eq!(policy.delay_for_attempt(0), None);
        assert_eq!(policy.delay_for_attempt(11), None);
    }

    #[test]
    fn backoff_keeps_doubling_past_attempt_32_until_the_cap() {
        let policy = ReconnectPolicy {
            max_attempts: 37,
            initial_delay: Duration::from_nanos(1),
            max_delay: Duration::from_secs(60),
        };
        assert_eq!(
            policy.delay_for_attempt(34),
            Some(Duration::from_nanos(8_589_934_592))
        );
        assert_eq!(policy.delay_for_attempt(37), Some(Duration::from_secs(60)));
    }

    #[test]
    fn terminal_auth_errors_are_named_not_network_failures() {
        for message in [
            "AUTH_KEY_UNREGISTERED",
            "AUTH_KEY_INVALID",
            "SESSION_REVOKED",
            "USER_DEACTIVATED",
        ] {
            assert!(is_terminal_auth_error(&SessionError::Rpc {
                code: 401,
                message: message.to_owned(),
            }));
        }
        // Telegram reports a duplicated auth key as 406, and it
        // invalidates the authorization like the 401 cases.
        assert!(is_terminal_auth_error(&SessionError::Rpc {
            code: 406,
            message: "AUTH_KEY_DUPLICATED".to_owned(),
        }));
        // An unrelated 406 is not a final auth failure.
        assert!(!is_terminal_auth_error(&SessionError::Rpc {
            code: 406,
            message: "SOMETHING_ELSE".to_owned(),
        }));
        // A flood wait or a network failure retries with backoff.
        assert!(!is_terminal_auth_error(&SessionError::Rpc {
            code: 420,
            message: "FLOOD_WAIT_10".to_owned(),
        }));
        assert!(!is_terminal_auth_error(&SessionError::Timeout));
        assert!(!is_terminal_auth_error(&SessionError::Io(
            std::io::Error::new(std::io::ErrorKind::ConnectionReset, "reset"),
        )));
    }
}
