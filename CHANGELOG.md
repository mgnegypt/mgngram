# Changelog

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
