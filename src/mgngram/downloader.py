"""Unified media downloader: YouTube, YouTube Live, TikTok, Facebook,
Instagram, Spotify and SoundCloud behind one easy API.

    from mgngram import Downloader

    dl = Downloader()
    info = dl.probe(url)                 # metadata, no download
    result = dl.download(url)             # best video
    result = dl.download(url, audio=True) # audio only
    result = await dl.download_async(url, quality="720")

Spotify has no direct file download; a Spotify track is matched on
YouTube by title and artist and downloaded as audio, the same
approach spotDL uses. YouTube Live streams can be recorded for a
fixed duration or from the start while they are live.

Every platform, YouTube included, goes through yt-dlp. On
datacenter IPs YouTube's bot wall means a cookies file
(``cookies_file`` / ``YOUTUBE_COOKIES_FILE``) and/or a bgutil
PO Token provider (``YOUTUBE_POT_PROVIDER_URL``) is needed.
"""

from __future__ import annotations

import asyncio
import json
import logging
import os
import re
import shutil
import subprocess
import tempfile
import urllib.request
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any
from urllib.parse import urlparse

PLATFORMS: dict[str, tuple[str, ...]] = {
    "youtube": ("youtube.com", "youtu.be", "music.youtube.com"),
    "tiktok": ("tiktok.com",),
    "facebook": ("facebook.com", "fb.watch"),
    "instagram": ("instagram.com",),
    "spotify": ("open.spotify.com", "spotify.com"),
    "soundcloud": ("soundcloud.com",),
}
SUPPORTED_PLATFORMS = tuple(PLATFORMS)
QUALITIES = ("best", "1080", "720", "480", "360", "audio")

logger = logging.getLogger(__name__)


def detect_platform(url: str) -> str | None:
    host = (urlparse(url).hostname or "").lower()
    for platform, domains in PLATFORMS.items():
        if any(host == domain or host.endswith("." + domain) for domain in domains):
            return platform
    return None


@dataclass
class MediaInfo:
    platform: str
    url: str
    title: str = ""
    uploader: str = ""
    duration: int | None = None
    thumbnail: str = ""
    is_live: bool = False
    view_count: int | None = None
    like_count: int | None = None
    formats: list[dict[str, Any]] = field(default_factory=list)


@dataclass
class DownloadResult:
    platform: str
    path: Path
    title: str = ""
    uploader: str = ""
    duration: int | None = None
    thumbnail: str = ""
    is_live: bool = False
    audio: bool = False
    view_count: int | None = None
    like_count: int | None = None
    engine: str = ""


@dataclass
class Progress:
    status: str  # downloading / finished
    downloaded_bytes: int = 0
    total_bytes: int | None = None
    speed: float | None = None
    eta: int | None = None

    @property
    def percent(self) -> float | None:
        if not self.total_bytes:
            return None
        return min(100.0, self.downloaded_bytes * 100.0 / self.total_bytes)


def _default_ydl_factory(options: dict[str, Any]) -> Any:
    try:
        import yt_dlp
    except ImportError as error:
        raise ImportError(
            "yt-dlp is not installed. Install the media extra: "
            "pip install mgngram[media]"
        ) from error
    return yt_dlp.YoutubeDL(options)


def _format_selector(quality: str, audio: bool) -> str:
    if audio or quality == "audio":
        return "bestaudio[ext=m4a]/bestaudio/best"
    # YouTube serves video and audio separately; a plain "best" picks
    # an audio-only stream. Merge best video + best audio (ffmpeg),
    # falling back to a progressive file, then anything available.
    if quality == "best":
        return "bestvideo+bestaudio/best"
    return (
        f"bestvideo[height<={quality}]+bestaudio/"
        f"best[height<={quality}]/best"
    )


class Downloader:
    """One downloader for every supported platform.

    ``output_dir`` is where files land. ``ydl_factory`` and
    ``url_opener`` are injectable for tests. ``cookies_file``
    passes a Netscape cookies file to yt-dlp (YouTube bot wall
    on datacenter IPs, Instagram/Facebook private content);
    ``YOUTUBE_COOKIES_FILE`` env is the fallback.
    """

    def __init__(
        self,
        output_dir: str | Path = "downloads",
        *,
        cookies_file: str | None = None,
        ydl_factory: Callable[[dict[str, Any]], Any] | None = None,
        url_opener: Callable[[str], str] | None = None,
        cover_embedder: Callable[[Path, str], Path] | None = None,
    ) -> None:
        self.output_dir = Path(output_dir)
        # Explicit argument wins; otherwise YOUTUBE_COOKIES_FILE
        # env (Netscape cookies.txt) feeds yt-dlp's cookiefile.
        self.cookies_file = cookies_file or os.environ.get(
            "YOUTUBE_COOKIES_FILE"
        )
        self._ydl_factory = ydl_factory or _default_ydl_factory
        self._url_opener = url_opener or self._open_url
        self._cover_embedder = cover_embedder or self._embed_cover

    @staticmethod
    def _open_url(url: str) -> str:
        request = urllib.request.Request(
            url, headers={"User-Agent": "Mozilla/5.0 MGNGRAM"}
        )
        with urllib.request.urlopen(request, timeout=20) as response:
            return response.read().decode("utf-8", errors="ignore")

    def _options(self, **extra: Any) -> dict[str, Any]:
        options: dict[str, Any] = {
            "quiet": True,
            "no_warnings": True,
            "noplaylist": True,
            "merge_output_format": "mp4",
            "retries": 5,
            "fragment_retries": 5,
            "extractor_retries": 3,
            "socket_timeout": 30,
            # YouTube extraction needs a JS runtime for full formats
            # (live streams especially); use whatever is installed.
            "js_runtimes": _js_runtimes(),
            "outtmpl": str(self.output_dir / "%(title).80s [%(id)s].%(ext)s"),
        }
        if self.cookies_file:
            options["cookiefile"] = self.cookies_file
        pot_url = os.environ.get("YOUTUBE_POT_PROVIDER_URL")
        if pot_url:
            # bgutil PO Token provider (datacenter-IP bot wall):
            # the yt-dlp plugin fetches tokens from this server.
            # Node JS runtime + EJS remote component are what
            # current yt-dlp needs to solve YouTube challenges.
            options["remote_components"] = ["ejs:github"]
            extractor_args: dict[str, Any] = {
                "youtubepot-bgutilhttp": {"base_url": [pot_url]},
            }
            if not self.cookies_file:
                # Forcing a player_client list together with cookies
                # crashes yt-dlp's youtube extractor
                # (UnboundLocalError: new_player_ytcfg). With cookies
                # the default web client is the authenticated one,
                # so leave player_client unset and let it use them.
                extractor_args["youtube"] = {
                    "player_client": ["web", "android_vr", "tv_downgraded"]
                }
            options["extractor_args"] = extractor_args
        options.update(extra)
        return options

    def _require_platform(self, url: str) -> str:
        platform = detect_platform(url)
        if platform is None:
            raise ValueError(
                "Unsupported link. Supported platforms: "
                + ", ".join(SUPPORTED_PLATFORMS)
                + "."
            )
        return platform

    # -- Spotify metadata (matched on YouTube for the actual file) ----
    def _spotify_track(self, url: str) -> tuple[str, str, str]:
        """(title, artist, thumbnail) for a Spotify track URL."""
        from urllib.parse import quote

        payload = json.loads(
            self._url_opener(
                "https://open.spotify.com/oembed?url=" + quote(url, safe="")
            )
        )
        raw_title = str(payload.get("title") or "")
        # oEmbed titles look like "Song Name - song by Artist Name".
        match = re.match(r"^(.*?)\s+-\s+song by\s+(.*)$", raw_title)
        if match:
            title, artist = match.group(1), match.group(2)
        else:
            title, artist = raw_title, str(payload.get("author_name") or "")
        return title, artist, str(payload.get("thumbnail_url") or "")

    def spotify_playlist_tracks(self, url: str) -> list[str]:
        """Track search queries for a Spotify playlist/album URL."""
        match = re.search(r"/(playlist|album)/([A-Za-z0-9]+)", url)
        if not match:
            raise ValueError("Not a Spotify playlist or album link.")
        html = self._url_opener(
            f"https://open.spotify.com/embed/{match.group(1)}/{match.group(2)}"
        )
        tracks: list[str] = []
        for item in re.finditer(
            r'"title"\s*:\s*"([^"]+)"[^{}]*?"subtitle"\s*:\s*"([^"]+)"', html
        ):
            query = f"{item.group(1)} {item.group(2)}".strip()
            if query not in tracks:
                tracks.append(query)
        return tracks

    # -- probe ---------------------------------------------------------
    def probe(self, url: str) -> MediaInfo:
        platform = self._require_platform(url)
        if platform == "spotify":
            title, artist, thumbnail = self._spotify_track(url)
            return MediaInfo(
                platform=platform, url=url, title=title,
                uploader=artist, thumbnail=thumbnail,
            )
        with self._ydl_factory(self._options()) as ydl:
            info = ydl.extract_info(url, download=False)
        return self._to_info(platform, url, info)

    async def probe_async(self, url: str) -> MediaInfo:
        return await asyncio.to_thread(self.probe, url)

    @staticmethod
    def _to_info(platform: str, url: str, info: dict[str, Any]) -> MediaInfo:
        duration = info.get("duration")
        formats = [
            {
                "format_id": item.get("format_id"),
                "ext": item.get("ext"),
                "height": item.get("height"),
                "filesize": item.get("filesize") or item.get("filesize_approx"),
            }
            for item in (info.get("formats") or [])
        ]
        return MediaInfo(
            platform=platform,
            url=url,
            title=str(info.get("title") or ""),
            uploader=str(info.get("uploader") or info.get("channel") or ""),
            duration=int(duration) if duration else None,
            thumbnail=str(info.get("thumbnail") or ""),
            is_live=bool(info.get("is_live")),
            view_count=info.get("view_count"),
            like_count=info.get("like_count"),
            formats=formats,
        )

    # -- download --------------------------------------------------------
    def download(
        self,
        url: str,
        *,
        quality: str = "best",
        audio: bool = False,
        live_duration: int | None = None,
        live_from_start: bool = False,
        embed_cover: bool = True,
        on_progress: Callable[[Progress], None] | None = None,
    ) -> DownloadResult:
        """Download one link.

        ``quality``: best/1080/720/480/360/audio. ``audio=True`` is
        the same as quality="audio". For a live stream,
        ``live_duration`` records that many seconds;
        ``live_from_start`` rewinds to the stream start when the
        platform allows it. Audio downloads embed the cover image
        into the file itself (attached picture) unless
        ``embed_cover=False``.
        """
        if quality not in QUALITIES:
            raise ValueError(f"quality must be one of {QUALITIES}.")
        platform = self._require_platform(url)
        self.output_dir.mkdir(parents=True, exist_ok=True)
        audio = audio or quality == "audio" or platform in {"spotify", "soundcloud"}

        target = url
        spotify_title = spotify_artist = spotify_thumb = ""
        if platform == "spotify":
            spotify_title, spotify_artist, spotify_thumb = self._spotify_track(url)
            query = f"{spotify_title} {spotify_artist}".strip()
            target = f"ytsearch1:{query}"

        options = self._options(format=_format_selector(quality, audio))
        if live_from_start:
            options["live_from_start"] = True
        if live_duration:
            options["download_ranges"] = _download_ranges(live_duration)
            options["force_keyframes_at_cuts"] = True
        if on_progress is not None:
            options["progress_hooks"] = [lambda data, cb=on_progress: cb(_to_progress(data))]

        info, filename = self._extract_with_fallbacks(
            platform, target, options
        )
        path = Path(filename)
        if not path.exists():
            candidates = sorted(
                self.output_dir.glob(f"*{info.get('id', '')}*"),
                key=lambda item: item.stat().st_mtime,
            )
            if not candidates:
                raise FileNotFoundError(f"Download finished but no file for {url}")
            path = candidates[-1]
        thumbnail = spotify_thumb or str(info.get("thumbnail") or "")
        if audio and embed_cover and thumbnail:
            path = self._cover_embedder(path, thumbnail)
        duration = info.get("duration")
        logger.info(
            "download engine=yt-dlp platform=%s cookies=%s pot=%s",
            platform,
            bool(self.cookies_file),
            bool(os.environ.get("YOUTUBE_POT_PROVIDER_URL")),
        )
        return DownloadResult(
            platform=platform,
            path=path,
            engine="yt-dlp",
            title=spotify_title or str(info.get("title") or ""),
            uploader=spotify_artist
            or str(info.get("uploader") or info.get("channel") or ""),
            duration=int(duration) if duration else None,
            thumbnail=thumbnail,
            is_live=bool(info.get("is_live")),
            audio=audio,
            view_count=info.get("view_count"),
            like_count=info.get("like_count"),
        )

    def _extract_with_fallbacks(
        self, platform: str, target: str, options: dict[str, Any]
    ) -> tuple[dict[str, Any], str]:
        """Extract+download, retrying YouTube 403s via other clients.

        YouTube sometimes answers 403 for one player client's stream
        URLs while another client works. That is a root-cause retry,
        not a format downgrade: same quality, different client.
        """
        clients: list[list[str] | None] = [None]
        if platform in {"youtube", "spotify"}:
            clients += [["android_vr"], ["ios"], ["tv"], ["web_safari"], ["android"], ["mweb"]]
        last_error: Exception | None = None
        for client in clients:
            attempt = dict(options)
            if client:
                extractor_args = {
                    key: dict(value)
                    for key, value in (options.get("extractor_args") or {}).items()
                }
                extractor_args["youtube"] = {"player_client": client}
                attempt["extractor_args"] = extractor_args
            try:
                with self._ydl_factory(attempt) as ydl:
                    info = ydl.extract_info(target, download=True)
                    if info.get("entries"):
                        info = info["entries"][0]
                    return info, ydl.prepare_filename(info)
            except Exception as error:
                last_error = error
                message = str(error)
                if isinstance(error, UnboundLocalError):
                    # yt-dlp extractor crash from the forced
                    # player_client combination: retry once with
                    # plain options (cookies only, no extractor_args).
                    logger.warning(
                        "yt-dlp extractor crash (%s), retrying plain",
                        message[:200],
                    )
                    plain = dict(options)
                    plain.pop("extractor_args", None)
                    plain.pop("remote_components", None)
                    with self._ydl_factory(plain) as ydl:
                        info = ydl.extract_info(target, download=True)
                        if info.get("entries"):
                            info = info["entries"][0]
                        return info, ydl.prepare_filename(info)
                if not any(
                    marker in message
                    for marker in ("403", "Forbidden", "not a bot")
                ):
                    raise
                logger.warning(
                    "yt-dlp client %s failed: %s", client, message[:200]
                )
        assert last_error is not None
        raise last_error

    async def download_async(self, url: str, **kwargs: Any) -> DownloadResult:
        return await asyncio.to_thread(lambda: self.download(url, **kwargs))

    def _embed_cover(self, path: Path, thumbnail_url: str) -> Path:
        """Embed the cover image into an audio file with ffmpeg.

        The picture becomes an attached_pic stream inside the file,
        so Telegram and music players show it as the track cover.
        Any failure keeps the original file untouched.
        """
        ffmpeg = shutil.which("ffmpeg")
        if not ffmpeg or path.suffix.lower() not in {
            ".m4a", ".mp3", ".ogg", ".opus", ".flac",
        }:
            return path
        try:
            request = urllib.request.Request(
                thumbnail_url, headers={"User-Agent": "Mozilla/5.0 MGNGRAM"}
            )
            with urllib.request.urlopen(request, timeout=20) as response:
                cover_bytes = response.read()
            with tempfile.TemporaryDirectory() as tmp:
                cover = Path(tmp) / "cover.jpg"
                cover.write_bytes(cover_bytes)
                output = Path(tmp) / ("covered" + path.suffix)
                command = [
                    ffmpeg, "-y", "-i", str(path), "-i", str(cover),
                    "-map", "0:a", "-map", "1:v",
                    "-c:a", "copy", "-c:v", "mjpeg",
                    "-disposition:v", "attached_pic",
                ]
                if path.suffix.lower() == ".mp3":
                    command += ["-id3v2_version", "3"]
                command.append(str(output))
                subprocess.run(
                    command, check=True, capture_output=True, timeout=120
                )
                shutil.move(str(output), str(path))
        except Exception:
            return path
        return path

    def download_playlist(
        self, url: str, *, limit: int = 20, **kwargs: Any
    ) -> list[DownloadResult]:
        """Download a Spotify playlist/album (matched track by track)."""
        platform = self._require_platform(url)
        if platform != "spotify":
            raise ValueError("download_playlist currently supports Spotify links.")
        results = []
        for query in self.spotify_playlist_tracks(url)[:limit]:
            self.output_dir.mkdir(parents=True, exist_ok=True)
            target = f"ytsearch1:{query}"
            options = self._options(format=_format_selector("audio", True))
            if kwargs.get("on_progress") is not None:
                on_progress = kwargs["on_progress"]
                options["progress_hooks"] = [
                    lambda data, cb=on_progress: cb(_to_progress(data))
                ]
            info, filename = self._extract_with_fallbacks(
                platform, target, options
            )
            path = Path(filename)
            thumbnail = str(info.get("thumbnail") or "")
            if kwargs.get("embed_cover", True) and thumbnail:
                path = self._cover_embedder(path, thumbnail)
            duration = info.get("duration")
            results.append(
                DownloadResult(
                    platform=platform,
                    path=path,
                    engine="yt-dlp",
                    title=query,
                    uploader=str(
                        info.get("uploader") or info.get("channel") or ""
                    ),
                    duration=int(duration) if duration else None,
                    thumbnail=thumbnail,
                    audio=True,
                    view_count=info.get("view_count"),
                    like_count=info.get("like_count"),
                )
            )
        return results



def _js_runtimes() -> dict[str, dict[str, str]]:
    runtimes: dict[str, dict[str, str]] = {}
    for name in ("deno", "node"):
        path = shutil.which(name)
        if path:
            runtimes[name] = {"path": path}
    return runtimes or {"deno": {}}


def _download_ranges(seconds: int):
    def ranges(info_dict, ydl):
        yield {"start_time": 0, "end_time": seconds}

    return ranges


def _to_progress(data: dict[str, Any]) -> Progress:
    return Progress(
        status=str(data.get("status") or ""),
        downloaded_bytes=int(data.get("downloaded_bytes") or 0),
        total_bytes=data.get("total_bytes") or data.get("total_bytes_estimate"),
        speed=data.get("speed"),
        eta=data.get("eta"),
    )


def format_count(count: int | None) -> str:
    """Compact count: 950, 12.3K, 4.5M."""
    if count is None:
        return ""
    if count < 1000:
        return str(count)
    if count < 1_000_000:
        return f"{count / 1000:.1f}K".replace(".0K", "K")
    return f"{count / 1_000_000:.1f}M".replace(".0M", "M")


def format_duration(seconds: int | None) -> str:
    if not seconds:
        return ""
    minutes, secs = divmod(int(seconds), 60)
    hours, minutes = divmod(minutes, 60)
    if hours:
        return f"{hours}:{minutes:02d}:{secs:02d}"
    return f"{minutes}:{secs:02d}"
