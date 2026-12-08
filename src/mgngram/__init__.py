"""MGNGRAM - Arabic-first Telegram bot framework built on Kurigram.

Kurigram provides the MTProto core (imported as ``pyrogram``).
MGNGRAM adds the layer bot builders actually need on top: compatibility
helpers for upstream API changes, an upstream surface/update checker,
flood-wait aware retries, per-user/chat rate limiting with spam
protection, plain-language Arabic/English errors, TTL user/photo
caches, keyboard building, YouTube search/download, drawn song
cards, per-chat play queues with button controls, and group
management (welcome, captcha, anti-link, warns, filters, notes),
persistent storage (SQLite/Redis/Postgres), Arabic/English i18n,
safe broadcast, FSM, middleware, plugins and project scaffolding.

``Client`` and ``filters`` are re-exported lazily so ``import mgngram``
stays cheap and never fails just because Kurigram is not installed yet.
"""

from __future__ import annotations

from typing import Any

from .backup import (
    backup_to_file,
    export_storage,
    import_storage,
    restore_from_file,
)
from .broadcast import BroadcastReport, broadcast
from .cache import TTLCache, UserCache
from .cards import (
    TEMPLATES,
    FontPaths,
    QuoteCard,
    SongCard,
    StatsCard,
    WelcomeCard,
    render_quote_card,
    render_song_card,
    render_stats_card,
    render_welcome_card,
)
from .compat import download_profile_photo, get_profile_photo_file_id
from .errors import ExplainedError, explain_error, friendly_errors
from .fsm import FSM, FSMContext, InvalidTransition, State
from .games import (
    Leaderboard,
    Question,
    QuizEngine,
    QuizResult,
    parse_quiz_callback,
    quiz_keyboard,
    roll_dice,
)
from .groups import CaptchaChallenge, GroupManager, GroupSettings, WarnResult, contains_link
from .growth import (
    FedBan,
    ForceSubscribeGate,
    ModLog,
    RaidDetector,
    XPResult,
    XPSystem,
    level_for_xp,
)
from .i18n import COMMAND_ALIASES, LanguageStore, Translator, commands_for, detect_language
from .keyboard import Keyboard
from .media import (
    Track,
    cover_image,
    download_audio,
    download_audio_async,
    download_thumbnail,
    format_duration,
    parse_track_info,
    search_track,
    search_track_async,
)
from .middleware import (
    ErrorMiddleware,
    LoggingMiddleware,
    ThrottlingMiddleware,
    TimingMiddleware,
    apply_middleware,
    with_middleware,
)
from .moderation import (
    GroupGuard,
    ban_user,
    captcha_keyboard,
    is_admin,
    kick_user,
    mute_user,
    parse_captcha_callback,
    register_group_commands,
    register_growth_commands,
    unban_user,
    unmute_user,
)
from .music import NowPlaying, fetch_now_playing, fetch_photos
from .ops import (
    ErrorAlerter,
    HealthServer,
    Scheduler,
    StatsTracker,
    run_bots,
)
from .plugins import PluginReport, PluginResult, load_plugins
from .queue import (
    PlayQueue,
    QueuedTrack,
    QueueManager,
    RepeatMode,
    apply_control,
    controls_keyboard,
    parse_control_callback,
)
from .ratelimit import GuardDecision, RateLimiter, SpamGuard, protect
from .retry import call_with_flood_wait, flood_wait_seconds
from .social import (
    SUPPORTED_PLATFORMS,
    SocialDownload,
    detect_platform,
    download_social,
    download_social_async,
)
from .stickers import make_sticker, make_text_sticker
from .storage import (
    MemoryStorage,
    PostgresStorage,
    RedisStorage,
    SettingsStore,
    SQLiteStorage,
    Storage,
)
from .surface import (
    REMOVED_SYMBOLS,
    REQUIRED_SYMBOLS,
    SurfaceReport,
    UpdateInfo,
    check_api_surface,
    check_for_upstream_update,
)
from .templates import TEMPLATE_NAMES, scaffold
from .upstream import (
    UPSTREAM_COMMIT,
    UPSTREAM_NAME,
    UPSTREAM_REPO,
    UPSTREAM_TAG,
    UPSTREAM_VERSION,
    check_upstream,
)

__version__ = "0.9.1"

__all__ = [
    "REMOVED_SYMBOLS",
    "REQUIRED_SYMBOLS",
    "UPSTREAM_COMMIT",
    "UPSTREAM_NAME",
    "UPSTREAM_REPO",
    "UPSTREAM_TAG",
    "UPSTREAM_VERSION",
    "Client",
    "ExplainedError",
    "GuardDecision",
    "Keyboard",
    "RateLimiter",
    "SpamGuard",
    "SurfaceReport",
    "TTLCache",
    "UpdateInfo",
    "UserCache",
    "__version__",
    "call_with_flood_wait",
    "check_api_surface",
    "check_for_upstream_update",
    "check_upstream",
    "download_profile_photo",
    "explain_error",
    "filters",
    "flood_wait_seconds",
    "friendly_errors",
    "get_profile_photo_file_id",
    "protect",
    "FontPaths",
    "NowPlaying",
    "PlayQueue",
    "QueueManager",
    "QueuedTrack",
    "RepeatMode",
    "SongCard",
    "TEMPLATES",
    "Track",
    "apply_control",
    "controls_keyboard",
    "cover_image",
    "download_audio",
    "download_audio_async",
    "download_thumbnail",
    "fetch_now_playing",
    "fetch_photos",
    "format_duration",
    "parse_control_callback",
    "parse_track_info",
    "render_song_card",
    "search_track",
    "search_track_async",
    "CaptchaChallenge",
    "GroupGuard",
    "GroupManager",
    "GroupSettings",
    "WarnResult",
    "ban_user",
    "captcha_keyboard",
    "contains_link",
    "is_admin",
    "kick_user",
    "mute_user",
    "parse_captcha_callback",
    "register_group_commands",
    "unban_user",
    "unmute_user",
    "COMMAND_ALIASES",
    "BroadcastReport",
    "LanguageStore",
    "MemoryStorage",
    "PostgresStorage",
    "RedisStorage",
    "SettingsStore",
    "SQLiteStorage",
    "Storage",
    "Translator",
    "broadcast",
    "commands_for",
    "detect_language",
    "FSM",
    "FSMContext",
    "ErrorMiddleware",
    "InvalidTransition",
    "LoggingMiddleware",
    "PluginReport",
    "PluginResult",
    "State",
    "TEMPLATE_NAMES",
    "ThrottlingMiddleware",
    "TimingMiddleware",
    "apply_middleware",
    "load_plugins",
    "scaffold",
    "with_middleware",
    "Leaderboard",
    "Question",
    "QuizEngine",
    "QuizResult",
    "QuoteCard",
    "SUPPORTED_PLATFORMS",
    "SocialDownload",
    "StatsCard",
    "WelcomeCard",
    "detect_platform",
    "download_social",
    "download_social_async",
    "make_sticker",
    "make_text_sticker",
    "parse_quiz_callback",
    "quiz_keyboard",
    "render_quote_card",
    "render_stats_card",
    "render_welcome_card",
    "roll_dice",
    "FedBan",
    "ForceSubscribeGate",
    "ModLog",
    "RaidDetector",
    "XPResult",
    "XPSystem",
    "level_for_xp",
    "register_growth_commands",
    "ErrorAlerter",
    "HealthServer",
    "Scheduler",
    "StatsTracker",
    "backup_to_file",
    "export_storage",
    "import_storage",
    "restore_from_file",
    "run_bots",
]


def __getattr__(name: str) -> Any:
    if name in {"Client", "filters"}:
        import pyrogram

        return getattr(pyrogram, name)
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
