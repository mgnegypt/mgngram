"""YouTube search and audio download via yt-dlp (optional extra).

Install with ``pip install mgngram[media]``. The search/download
functions take injectable factories so tests - and bots with their own
yt-dlp configuration - never need the network to verify behaviour.

Everything network-bound has an ``*_async`` twin that runs the blocking
yt-dlp work in a thread, so handlers can fetch a track, user photos and
chat photos in parallel instead of one after another.
"""

from __future__ import annotations

import asyncio
import io
import os
import urllib.request
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Any


@dataclass(frozen=True)
class Track:
    """One playable track, normalised from yt-dlp info."""

    id: str
    title: str
    artist: str = ""
    duration: int = 0  # seconds
    url: str = ""
    thumbnail: str = ""
    year: str = ""

    @property
    def duration_text(self) -> str:
        return format_duration(self.duration)


def format_duration(seconds: int | float | None) -> str:
    total = int(seconds or 0)
    hours, rest = divmod(total, 3600)
    minutes, secs = divmod(rest, 60)
    if hours:
        return f"{hours}:{minutes:02d}:{secs:02d}"
    return f"{minutes}:{secs:02d}"


def parse_track_info(info: dict[str, Any]) -> Track:
    """Normalise a yt-dlp info dict (search result or direct link)."""
    if "entries" in info:
        entries = [entry for entry in info["entries"] if entry]
        if not entries:
            raise LookupError("No results found.")
        info = entries[0]
    video_id = str(info.get("id") or "")
    return Track(
        id=video_id,
        title=str(info.get("title") or ""),
        artist=str(info.get("uploader") or info.get("channel") or info.get("artist") or ""),
        duration=int(info.get("duration") or 0),
        url=str(
            info.get("webpage_url")
            or (f"https://www.youtube.com/watch?v={video_id}" if video_id else "")
        ),
        thumbnail=str(info.get("thumbnail") or ""),
        year=str(info.get("upload_date") or "")[:4],
    )


def _default_ydl(options: dict[str, Any]):
    try:
        import yt_dlp
    except ImportError as error:
        raise ImportError(
            "yt-dlp is not installed. Install the media extra: "
            "pip install mgngram[media]"
        ) from error
    return yt_dlp.YoutubeDL(options)


def _search_options(no_check_certificate: bool) -> dict[str, Any]:
    options: dict[str, Any] = {
        "quiet": True,
        "skip_download": True,
        "noplaylist": True,
        "default_search": "ytsearch1",
    }
    if no_check_certificate:
        options["nocheckcertificate"] = True
    return options


def search_track(
    query: str,
    *,
    ydl_factory: Callable[[dict[str, Any]], Any] = _default_ydl,
    no_check_certificate: bool = False,
) -> Track:
    """Search YouTube (or resolve a link) and return the first track."""
    with ydl_factory(_search_options(no_check_certificate)) as ydl:
        info = ydl.extract_info(query, download=False)
    return parse_track_info(info)


async def search_track_async(query: str, **kwargs: Any) -> Track:
    return await asyncio.to_thread(search_track, query, **kwargs)


def thumbnail_urls(track: Track) -> list[str]:
    urls = [track.thumbnail]
    if track.id:
        urls.append(f"https://i.ytimg.com/vi/{track.id}/hqdefault.jpg")
    return [url for url in urls if url]


def download_thumbnail(
    track: Track,
    *,
    opener: Callable[[str], bytes] | None = None,
    timeout: float = 15.0,
) -> bytes | None:
    """Fetch cover art bytes, trying the track thumbnail then hqdefault."""
    for url in thumbnail_urls(track):
        try:
            if opener is not None:
                return opener(url)
            request = urllib.request.Request(url, headers={"User-Agent": "mgngram"})
            with urllib.request.urlopen(request, timeout=timeout) as response:
                return response.read()
        except Exception:
            continue
    return None


async def download_thumbnail_async(track: Track, **kwargs: Any) -> bytes | None:
    return await asyncio.to_thread(download_thumbnail, track, **kwargs)


def cover_image(track: Track, **kwargs: Any):
    """Cover art as a PIL image, or a plain placeholder. Needs Pillow."""
    from PIL import Image

    data = download_thumbnail(track, **kwargs)
    if data:
        try:
            return Image.open(io.BytesIO(data)).convert("RGB")
        except Exception:
            pass
    return Image.new("RGB", (512, 512), (60, 70, 90))


def download_audio(
    track_or_query: Track | str,
    output_dir: str | Path = "downloads",
    *,
    ydl_factory: Callable[[dict[str, Any]], Any] = _default_ydl,
    no_check_certificate: bool = False,
) -> Path:
    """Download the best audio for a track/query. Returns the file path.

    The file keeps its source format (usually m4a/webm); converting to
    mp3 needs ffmpeg and is left to the caller.
    """
    query = track_or_query.url if isinstance(track_or_query, Track) else track_or_query
    output_dir = Path(output_dir)
    output_dir.mkdir(parents=True, exist_ok=True)
    options: dict[str, Any] = {
        "quiet": True,
        "noplaylist": True,
        "default_search": "ytsearch1",
        "format": "bestaudio/best",
        "outtmpl": str(output_dir / "%(id)s.%(ext)s"),
    }
    if no_check_certificate:
        options["nocheckcertificate"] = True
    with ydl_factory(options) as ydl:
        info = ydl.extract_info(query, download=True)
        if "entries" in info:
            info = [entry for entry in info["entries"] if entry][0]
        downloads = info.get("requested_downloads") or []
        if downloads and downloads[0].get("filepath"):
            return Path(downloads[0]["filepath"])
        return Path(ydl.prepare_filename(info))


async def download_audio_async(track_or_query: Track | str, **kwargs: Any) -> Path:
    return await asyncio.to_thread(download_audio, track_or_query, **kwargs)


def no_check_certificate_from_env() -> bool:
    """Opt-in TLS bypass for proxied test environments. Off by default."""
    return os.environ.get("YDL_NOCHECK_CERTIFICATE") == "1"
