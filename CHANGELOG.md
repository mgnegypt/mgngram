# Changelog

## 0.2.0 - 2026-12-08

Phase 1: compatibility and protection, verified against the same
Kurigram v2.2.28 pin.

- `check_api_surface` and `mgngram check`: verify every upstream
  symbol MGNGRAM relies on exists with the expected parameters;
  removed symbols are reported with their MGNGRAM replacement.
- `check_for_upstream_update` and `mgngram update-check`: detect a
  newer Kurigram release on GitHub without moving the pin.
- `RateLimiter`, `SpamGuard`, and the `protect` handler decorator:
  per-user and per-chat sliding-window limits plus repeated-message
  detection.
- `explain_error` and `friendly_errors`: common Telegram errors in
  plain Arabic or English, original text preserved.
- `TTLCache` and `UserCache`: cached user and profile-photo lookups
  with a shorter lifetime for negative results.
- `mgngram doctor` now includes the API surface summary.

## 0.1.0 - 2026-12-07

First foundation release, verified against Kurigram v2.2.28
(commit b44c9ba7cf5c44fa666921ea7b365c047ee1b92e), installed from the
official repository.

- Package skeleton with `src/` layout and lazy `Client` / `filters`
  re-exports from Kurigram.
- `get_profile_photo_file_id` and `download_profile_photo`
  compatibility helpers (Kurigram removed `get_profile_photos`;
  photos now come from the `User` object via `get_users`).
- `call_with_flood_wait` retry helper with a maximum-wait ceiling.
- `Keyboard` fluent inline-keyboard builder with validation.
- `mgngram doctor` command reporting MGNGRAM and Kurigram versions
  against the pinned upstream release.
- Network-free test suite and CI.
