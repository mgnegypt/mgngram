"""MGNGRAM - Arabic-first Telegram bot framework built on Kurigram.

Kurigram provides the MTProto core (imported as ``pyrogram``).
MGNGRAM adds the layer bot builders actually need on top: compatibility
helpers for upstream API changes, flood-wait aware retries, keyboard
building, and - in later releases - media, group management, storage
and Arabic-first tooling.

``Client`` and ``filters`` are re-exported lazily so ``import mgngram``
stays cheap and never fails just because Kurigram is not installed yet.
"""

from __future__ import annotations

from typing import Any

from .compat import download_profile_photo, get_profile_photo_file_id
from .keyboard import Keyboard
from .retry import call_with_flood_wait, flood_wait_seconds
from .upstream import (
    UPSTREAM_COMMIT,
    UPSTREAM_NAME,
    UPSTREAM_REPO,
    UPSTREAM_TAG,
    UPSTREAM_VERSION,
    check_upstream,
)

__version__ = "0.1.0"

__all__ = [
    "UPSTREAM_COMMIT",
    "UPSTREAM_NAME",
    "UPSTREAM_REPO",
    "UPSTREAM_TAG",
    "UPSTREAM_VERSION",
    "Client",
    "Keyboard",
    "__version__",
    "call_with_flood_wait",
    "check_upstream",
    "download_profile_photo",
    "filters",
    "flood_wait_seconds",
    "get_profile_photo_file_id",
]


def __getattr__(name: str) -> Any:
    if name in {"Client", "filters"}:
        import pyrogram

        return getattr(pyrogram, name)
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
