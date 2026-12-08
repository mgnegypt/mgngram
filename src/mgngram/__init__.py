"""MGNGRAM - Arabic-first Telegram bot framework built on Kurigram.

Kurigram provides the MTProto core (imported as ``pyrogram``).
MGNGRAM adds the layer bot builders actually need on top: compatibility
helpers for upstream API changes, an upstream surface/update checker,
flood-wait aware retries, per-user/chat rate limiting with spam
protection, plain-language Arabic/English errors, TTL user/photo
caches, and keyboard building. Later releases add media, group
management, storage and Arabic-first tooling.

``Client`` and ``filters`` are re-exported lazily so ``import mgngram``
stays cheap and never fails just because Kurigram is not installed yet.
"""

from __future__ import annotations

from typing import Any

from .cache import TTLCache, UserCache
from .compat import download_profile_photo, get_profile_photo_file_id
from .errors import ExplainedError, explain_error, friendly_errors
from .keyboard import Keyboard
from .ratelimit import GuardDecision, RateLimiter, SpamGuard, protect
from .retry import call_with_flood_wait, flood_wait_seconds
from .surface import (
    REMOVED_SYMBOLS,
    REQUIRED_SYMBOLS,
    SurfaceReport,
    UpdateInfo,
    check_api_surface,
    check_for_upstream_update,
)
from .upstream import (
    UPSTREAM_COMMIT,
    UPSTREAM_NAME,
    UPSTREAM_REPO,
    UPSTREAM_TAG,
    UPSTREAM_VERSION,
    check_upstream,
)

__version__ = "0.2.0"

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
]


def __getattr__(name: str) -> Any:
    if name in {"Client", "filters"}:
        import pyrogram

        return getattr(pyrogram, name)
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
