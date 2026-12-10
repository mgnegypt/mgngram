# Changelog

## 1.4.0 - 2026-12-10

- Removed the pytubefix engine entirely (dependency, Innertube
  client rotation, `youtube_factory`/`search_factory` injection):
  on datacenter IPs it hit YouTube's bot wall on every client, so
  yt-dlp with cookies + bgutil PO Token was doing the real work.
  YouTube probe/download and Spotify matching now go through
  yt-dlp only; `DownloadResult.engine` is always "yt-dlp".
  On datacenter IPs YouTube therefore depends on a cookies file
  (`cookies_file` / `YOUTUBE_COOKIES_FILE`) and/or the bgutil
  provider (`YOUTUBE_POT_PROVIDER_URL`).

## 1.3.4 - 2026-12-09

- Fix yt-dlp UnboundLocalError (new_player_ytcfg) when cookies were
  combined with forced player_client list: with cookies the default
  web client is used, and an extractor crash retries plain options.

## 1.3.3 - 2026-12-09

- Removed the interactive pytubefix PO-token path: clients
  WEB_SAFARI/ANDROID/MWEB with `use_po_token=True` prompt on
  stdin for visitorData and EOF in server context, blocking the
  yt-dlp + bgutil fallback. Rotation is now non-interactive
  clients only (ANDROID_VR, IOS, TV, VISION_OS), then yt-dlp
  with the bgutil PO provider.
- YouTube cookies: `YOUTUBE_COOKIES_FILE` env (or the existing
  `cookies_file` argument) feeds yt-dlp's `cookiefile`.
  pytubefix has no cookies-file support.
- `DownloadResult.engine` reports which engine succeeded
  ("pytubefix" or "yt-dlp").

## 1.3.2 - 2026-12-09

- PO Token provider support: with `YOUTUBE_POT_PROVIDER_URL`
  set (bgutil-ytdlp-pot-provider server, default
  http://127.0.0.1:4416), yt-dlp runs with the Node JS runtime,
  the `ejs:github` remote component, player clients
  web/android_vr/tv_downgraded and the bgutil HTTP provider -
  the confirmed fix for YouTube's bot wall on datacenter IPs.
  yt-dlp also retries other player clients on bot-wall errors,
  not only 403.

## 1.3.1 - 2026-12-09

- YouTube via pytubefix now rotates Innertube clients
  (ANDROID_VR, IOS, TV, WEB_SAFARI, ANDROID, MWEB) instead of
  relying on the default VISION_OS client alone, which the bot
  wall stops on datacenter IPs; clients that require a PO token
  get `use_po_token=True`. Every client failure is logged with
  its reason (previously silent), and yt-dlp only takes over
  after all clients fail. The yt-dlp 403 retry list now starts
  with `android_vr` too.

## 1.3.0 - 2026-12-09

- YouTube downloads and probes now go through pytubefix first
  (new `media` extra dependency), so YouTube keeps working where
  yt-dlp hits the bot wall; any pytubefix failure falls back to
  yt-dlp automatically. Audio takes the best default-track stream
  (m4a preferred, cover still embedded); video takes the highest
  progressive stream that reaches the requested quality, otherwise
  the best adaptive video merged with audio by ffmpeg. Live
  recording stays on yt-dlp. Spotify matching searches YouTube
  through pytubefix `Search` first, with the yt-dlp `ytsearch1`
  match as fallback. `Downloader` accepts injectable
  `youtube_factory`/`search_factory` for tests.

## 1.2.0 - 2026-12-09

- Views and likes: `MediaInfo` and `DownloadResult` carry
  `view_count` and `like_count`; Telegram captions show them
  compactly (المشاهدات 1.2M · اللايكات 45.7K) via `format_count`.

## 1.1.1 - 2026-12-08

- YouTube 403 during download retries through other player clients
  (android, ios, web_safari, tv) at the same quality instead of
  failing; `explain_error` explains 403 in Arabic.

## 1.1.0 - 2026-12-08

- Audio downloads embed the cover image into the file itself
  (ffmpeg attached_pic; `embed_cover=False` opts out). Failures
  keep the original file.
- Example bot gains `/video` next to `/audio`, so the user chooses
  video or audio for YouTube/Facebook/Instagram/TikTok links.

## 1.0.1 - 2026-12-08

Fixes from the first live bot trial:

- Video downloads merge best video + best audio (ffmpeg) instead of
  a plain "best" that silently picked audio-only streams on YouTube
  and Instagram; output is mp4.
- YouTube extraction gets an installed JS runtime (deno/node) so
  full formats, live streams included, are available.
- Network resilience: retries, fragment/extractor retries and a
  socket timeout (a SoundCloud metadata timeout failed a download).
- `explain_error` now explains yt-dlp download failures in Arabic
  (format unavailable, timeout, private, login required) and
  stringifies to the plain message.

## 1.0.0 - 2026-12-08

Complete pivot by the owner's decision: MGNGRAM is now a media
download library on top of Kurigram. All previous bot-framework
features (group management, growth, ops, games, cards, storage,
i18n, FSM, middleware, plugins, scaffolding) are removed.

- `Downloader`: one API for YouTube, YouTube Live (record by
  duration or from start), TikTok, Facebook, Instagram, Spotify
  (matched on YouTube by title/artist, playlists included) and
  SoundCloud. Probe metadata, quality presets, audio-only,
  progress callbacks, cookies file support.
- Telegram integration: `send_download` downloads and replies with
  the right media type, caption and throttled progress edits
  (MESSAGE_NOT_MODIFIED swallowed); `send_result` for ready files.
- Kept foundation: Kurigram Client/filters re-exports, flood-wait
  retries, Arabic/English error explanations, inline Keyboard,
  profile-photo compat, upstream surface/update checks.
- CLI: `mgngram download`, `mgngram probe`, doctor/check/update-check.
- Example: `examples/downloader_bot.py`.

## 0.9.1 - 2026-12-08

- Fix: after a passed captcha the welcome now goes through the full
  welcome path, so the rules-accept button and welcome card appear
  instead of a plain text welcome that left members gated.

## 0.9.0 - 2026-12-08

Ops and deploy bundle, verified against the same Kurigram v2.2.28 pin.

- Scheduler: interval, daily and one-shot jobs with failure isolation.
- StatsTracker: users/chats seen and daily activity, persistent.
- ErrorAlerter: throttled handler-error alerts to the admin chat,
  usable as middleware.
- HealthServer: dependency-free HTTP /health endpoint with uptime
  and stats (MTProto bots do not use Bot API webhooks).
- run_bots: several bots in one process.
- Backup/restore: JSON export/import of all storage namespaces,
  with `mgngram backup` and `mgngram restore` CLI commands.
- Scaffolds now include Dockerfile, docker-compose.yml and a
  systemd unit. Example: `examples/ops_bot.py`.

## 0.8.0 - 2026-12-08

Group growth bundle, verified against the same Kurigram v2.2.28 pin.

- Force-subscribe gate with join/verify keyboard and membership cache.
- Raid protection: join-flood detection switches captcha on for new
  members during the cooldown.
- XP and levels per chat with anti-farm cooldown, level-up
  announcements and a persistent leaderboard.
- FedBan: global ban list shared across chats, enforced on join and
  on message.
- Moderation log channel for warn/mute/ban/fedban/raid actions.
- Welcome photo card, rules-accept button gating speech, and
  goodbye messages.
- `register_growth_commands`: /fban /unfban /raid /fsub /setlog
  /level /topxp. Example: `examples/growth_bot.py`.

## 0.7.0 - 2026-12-08

Media bundle (no AI, by decision), verified against the same
Kurigram v2.2.28 pin.

- Social downloader presets: TikTok, Instagram, X, YouTube,
  Facebook and Reddit links download as ready-to-send video files,
  with explicit platform detection and clear unsupported-link errors.
- Sticker maker: photo stickers with optional caption bar and text
  stickers, both 512x512 with transparency.
- Extra drawn cards in the logo identity: welcome, stats and quote,
  with right-aligned Arabic layout.
- Group games: quiz engine with choices and points, persistent
  leaderboard through any storage backend, and dice.
- `examples/media_bot.py`: social download, stickers and quiz in
  one bot.

## 0.6.0 - 2026-12-08

Phase 5: developer tools, verified against the same Kurigram
v2.2.28 pin. Distribution decision recorded: GitHub only, no PyPI.

- `mgngram new <template> <name>`: ready bot projects for
  `music-bot`, `group-bot`, `ai-bot` and `basic-bot`, installing
  MGNGRAM from GitHub, refusing to overwrite non-empty directories.
- `FSM`: per chat+user conversation state and data, optional
  transition graph, persistent through any storage backend, with a
  Kurigram state filter.
- Middleware: `apply_middleware`/`with_middleware` composition plus
  logging, throttling, error and timing middleware.
- Plugins: `load_plugins` by module name or directory, with failure
  isolation and a loaded/failed report.
- Arabic developer guide (`docs/GUIDE.md`) and examples gallery
  (`docs/EXAMPLES.md`).

## 0.5.0 - 2026-12-08

Phase 4: storage, languages and broadcast, verified against the same
Kurigram v2.2.28 pin.

- Storage backends behind one interface: `MemoryStorage`,
  `SQLiteStorage` (stdlib), `RedisStorage` and `PostgresStorage`
  (optional `mgngram[storage]` extra, injectable clients), plus
  `SettingsStore` for user/chat settings dicts.
- `GroupManager(storage=...)`: group settings, filters, notes and
  warns now persist across restarts; moderation commands save their
  setting changes automatically.
- `Translator` with a built-in Arabic/English catalog, custom key
  registration and safe fallbacks; `COMMAND_ALIASES`/`commands_for`
  for bilingual command names; `LanguageStore` per user/chat with
  Telegram language detection.
- `broadcast`: de-duplicated, rate-capped, flood-wait aware sending
  with a sent/blocked/failed delivery report.
- `examples/storage_broadcast.py`: persistent group bot with /lang
  and admin /broadcast.

## 0.4.0 - 2026-12-08

Phase 3: group management, verified against the same Kurigram
v2.2.28 pin (surface check now covers 25 symbols).

- `GroupSettings`/`GroupManager`: per-chat welcome text with
  placeholders, captcha, anti-link, banned words, warn limit/action,
  filters, notes and rules. In-memory state; persistent backends
  arrive in phase 4 behind the same interface.
- Captcha challenges: Arabic maths question with button choices,
  token, timeout, attempt limit, and a gate deleting unverified
  members' messages.
- `mute_user`/`unmute_user`/`ban_user`/`unban_user`/`kick_user` and
  `is_admin` (owners/admins are never moderated).
- `GroupGuard`: new-member welcome/captcha, captcha callbacks, and
  message moderation (link/banned-word delete + warn escalation to
  mute/ban, keyword filters, #notes).
- `register_group_commands`: 17 ready admin/user commands including
  Arabic aliases for warn/mute/ban/kick/rules.
- `examples/group_bot.py`: complete group-management bot.

## 0.3.0 - 2026-12-08

Phase 2: media and music (optional `mgngram[media]` extra), verified
against the same Kurigram v2.2.28 pin.

- `Track`, `search_track`/`search_track_async`, `download_audio`,
  thumbnail fetching with fallback, and duration formatting on yt-dlp,
  with injectable factories for network-free tests.
- `SongCard`/`render_song_card`: drawn 1280x720 now-playing cards in
  two templates (`tray` from the third music bot, `glass` from the
  first), Arabic shaping via raqm or arabic-reshaper/python-bidi,
  caller-supplied Cairo fonts.
- `PlayQueue`/`QueueManager`: per-chat queue with history, repeat
  (off/all/one), shuffle, pause/resume, skip and remove.
- Arabic playback controls: `controls_keyboard`,
  `parse_control_callback`, `apply_control`.
- `fetch_now_playing`: YouTube search and user/chat photo downloads
  in parallel, card rendered off the event loop.
- `examples/music_bot.py`: complete /play bot with queue and controls.
  Voice-chat streaming itself stays with the caller's audio library.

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
