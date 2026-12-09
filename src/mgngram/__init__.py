"""MGNGRAM - easy media downloading on top of Kurigram.

Download from YouTube, YouTube Live, TikTok, Facebook, Instagram,
Spotify and SoundCloud with one API, and send the result in Telegram
in one call. Kurigram stays the MTProto engine; MGNGRAM is the thin,
free layer above it - use as much or as little as you want.

    from mgngram import Client, Downloader, filters, send_download

    app = Client("my_bot", api_id=..., api_hash=..., bot_token=...)
    dl = Downloader("downloads")

    @app.on_message(filters.text)
    async def handler(client, message):
        await send_download(client, message, message.text, downloader=dl)

Distribution is GitHub only, by decision: there is no PyPI package.
Kurigram is pinned to its official repository at an exact tag.
"""

from __future__ import annotations

from typing import Any

from .compat import download_profile_photo, get_profile_photo_file_id
from .downloader import (
    QUALITIES,
    SUPPORTED_PLATFORMS,
    Downloader,
    DownloadResult,
    MediaInfo,
    Progress,
    detect_platform,
    format_count,
    format_duration,
)
from .errors import ExplainedError, explain_error, friendly_errors
from .keyboard import Keyboard
from .retry import call_with_flood_wait, flood_wait_seconds
from .surface import (
    REMOVED_SYMBOLS,
    REQUIRED_SYMBOLS,
    SurfaceReport,
    UpdateInfo,
    check_api_surface,
    check_for_upstream_update,
)
from .telegram_dl import send_download, send_result
from .upstream import (
    UPSTREAM_COMMIT,
    UPSTREAM_NAME,
    UPSTREAM_REPO,
    UPSTREAM_TAG,
    UPSTREAM_VERSION,
    check_upstream,
)

__version__ = "1.3.2"

__all__ = [
    "QUALITIES",
    "REMOVED_SYMBOLS",
    "REQUIRED_SYMBOLS",
    "SUPPORTED_PLATFORMS",
    "UPSTREAM_COMMIT",
    "UPSTREAM_NAME",
    "UPSTREAM_REPO",
    "UPSTREAM_TAG",
    "UPSTREAM_VERSION",
    "Client",
    "DownloadResult",
    "Downloader",
    "ExplainedError",
    "Keyboard",
    "MediaInfo",
    "Progress",
    "SurfaceReport",
    "UpdateInfo",
    "__version__",
    "call_with_flood_wait",
    "check_api_surface",
    "check_for_upstream_update",
    "check_upstream",
    "detect_platform",
    "download_profile_photo",
    "explain_error",
    "filters",
    "flood_wait_seconds",
    "format_count",
    "format_duration",
    "friendly_errors",
    "get_profile_photo_file_id",
    "send_download",
    "send_result",
]


def __getattr__(name: str) -> Any:
    if name in {"Client", "filters"}:
        import pyrogram

        return getattr(pyrogram, name)
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
