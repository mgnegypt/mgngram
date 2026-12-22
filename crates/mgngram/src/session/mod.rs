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
        let factor = 1u32.checked_shl(attempt - 1).unwrap_or(u32::MAX);
        Some(
            self.initial_delay
                .saturating_mul(factor)
                .min(self.max_delay),
        )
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
            *code == 401
                && matches!(
                    message.as_str(),
                    "AUTH_KEY_UNREGISTERED"
                        | "AUTH_KEY_INVALID"
                        | "AUTH_KEY_DUPLICATED"
                        | "SESSION_REVOKED"
                        | "SESSION_EXPIRED"
                        | "USER_DEACTIVATED"
                        | "USER_DEACTIVATED_BAN"
                )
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
