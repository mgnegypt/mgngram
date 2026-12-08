"""Social video downloading presets over yt-dlp (media extra).

Paste a TikTok, Instagram, X, YouTube, Facebook or Reddit link and
get a ready-to-send video file back. Platform detection is explicit,
so an unsupported link fails with a clear message instead of a raw
yt-dlp traceback.
"""

from __future__ import annotations

import asyncio
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Any
from urllib.parse import urlparse

_PLATFORMS: dict[str, tuple[str, ...]] = {
    "tiktok": ("tiktok.com",),
    "instagram": ("instagram.com",),
    "x": ("x.com", "twitter.com"),
    "youtube": ("youtube.com", "youtu.be"),
    "facebook": ("facebook.com", "fb.watch"),
    "reddit": ("reddit.com", "redd.it"),
}

SUPPORTED_PLATFORMS = tuple(_PLATFORMS)


def detect_platform(url: str) -> str | None:
    """Platform name for a URL, or None when unsupported."""
    host = (urlparse(url).hostname or "").lower()
    for platform, domains in _PLATFORMS.items():
        if any(host == domain or host.endswith("." + domain) for domain in domains):
            return platform
    return None


@dataclass
class SocialDownload:
    platform: str
    path: Path
    title: str = ""
    uploader: str = ""
    duration: int | None = None


def _default_ydl_factory(options: dict[str, Any]) -> Any:
    try:
        import yt_dlp
    except ImportError as error:
        raise ImportError(
            "yt-dlp is not installed. Install the media extra: "
            "pip install mgngram[media]"
        ) from error
    return yt_dlp.YoutubeDL(options)


def download_social(
    url: str,
    output_dir: str | Path = "downloads",
    *,
    max_height: int = 1080,
    ydl_factory: Callable[[dict[str, Any]], Any] | None = None,
) -> SocialDownload:
    """Download one social video and return the saved file."""
    platform = detect_platform(url)
    if platform is None:
        raise ValueError(
            f"Unsupported link. Supported platforms: {', '.join(SUPPORTED_PLATFORMS)}."
        )
    directory = Path(output_dir)
    directory.mkdir(parents=True, exist_ok=True)
    options = {
        "format": (
            f"best[height<={max_height}][ext=mp4]/best[height<={max_height}]/best"
        ),
        "outtmpl": str(directory / "%(id)s.%(ext)s"),
        "noplaylist": True,
        "quiet": True,
        "no_warnings": True,
    }
    factory = ydl_factory or _default_ydl_factory
    with factory(options) as ydl:
        info = ydl.extract_info(url, download=True)
        filename = ydl.prepare_filename(info)
    path = Path(filename)
    if not path.exists():
        candidates = sorted(directory.glob(f"{info.get('id', '*')}.*"))
        if not candidates:
            raise FileNotFoundError(f"Download finished but no file for {url}")
        path = candidates[0]
    duration = info.get("duration")
    return SocialDownload(
        platform=platform,
        path=path,
        title=str(info.get("title") or ""),
        uploader=str(info.get("uploader") or info.get("channel") or ""),
        duration=int(duration) if duration else None,
    )


async def download_social_async(url: str, output_dir: str | Path = "downloads", **kwargs):
    return await asyncio.to_thread(download_social, url, output_dir, **kwargs)
