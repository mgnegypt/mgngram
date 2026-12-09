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

YouTube (not live) goes through pytubefix first, rotating several
Innertube clients (datacenter IPs can get the bot wall on one
client while another passes), with a PO token for the clients
that require one. Every client failure is logged with its reason.
Only after all clients fail does yt-dlp take over, which also
handles every other platform and live recording.
"""

from __future__ import annotations

import asyncio
import inspect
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

# pytubefix Innertube clients tried in order for YouTube. Only
# non-interactive clients belong here: clients that require a PO
# token make pytubefix prompt on stdin for visitorData
# ("Enter with your visitorData:"), which EOFs in server context
# and blocks the yt-dlp + bgutil fallback. Never pass
# use_po_token=True here; PO tokens come from the bgutil provider
# on the yt-dlp path instead.
YOUTUBE_CLIENTS: tuple[str, ...] = (
    "ANDROID_VR",
    "IOS",
    "TV",
    "VISION_OS",
)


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


def _default_youtube_factory(
    url: str,
    on_progress_callback: Callable[..., None] | None = None,
    client: str = "ANDROID_VR",
) -> Any:
    try:
        from pytubefix import YouTube
    except ImportError as error:
        raise ImportError(
            "pytubefix is not installed. Install the media extra: "
            "pip install mgngram[media]"
        ) from error
    return YouTube(
        url,
        client=client,
        on_progress_callback=on_progress_callback,
    )


def _default_search_factory(
    query: str, client: str = "ANDROID_VR"
) -> Any:
    try:
        from pytubefix import Search
    except ImportError as error:
        raise ImportError(
            "pytubefix is not installed. Install the media extra: "
            "pip install mgngram[media]"
        ) from error
    return Search(query, client=client)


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

    ``output_dir`` is where files land. ``ydl_factory``,
    ``youtube_factory``, ``search_factory`` and ``url_opener`` are
    injectable for tests. ``youtube_factory(url,
    on_progress_callback=...)`` must return a pytubefix ``YouTube``
    (or a compatible fake); ``search_factory(query)`` a pytubefix
    ``Search``. ``cookies_file`` passes a Netscape cookies file to
    yt-dlp for platforms that need a login (Instagram/Facebook
    private content).
    """

    def __init__(
        self,
        output_dir: str | Path = "downloads",
        *,
        cookies_file: str | None = None,
        ydl_factory: Callable[[dict[str, Any]], Any] | None = None,
        youtube_factory: Callable[..., Any] | None = None,
        search_factory: Callable[[str], Any] | None = None,
        url_opener: Callable[[str], str] | None = None,
        cover_embedder: Callable[[Path, str], Path] | None = None,
    ) -> None:
        self.output_dir = Path(output_dir)
        # Explicit argument wins; otherwise YOUTUBE_COOKIES_FILE
        # env (Netscape cookies.txt) feeds yt-dlp's cookiefile.
        # pytubefix has no cookies-file support, so cookies apply
        # to the yt-dlp engine only.
        self.cookies_file = cookies_file or os.environ.get(
            "YOUTUBE_COOKIES_FILE"
        )
        self._ydl_factory = ydl_factory or _default_ydl_factory
        self._youtube_factory = youtube_factory or _default_youtube_factory
        self._search_factory = search_factory or _default_search_factory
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
        if platform == "youtube" and "/live/" not in urlparse(url).path:
            result = self._with_youtube_clients(
                lambda yt: self._probe_pytubefix(yt, url), url=url
            )
            if result is not None:
                return result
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

    # -- pytubefix engine (YouTube first, yt-dlp fallback) -------------
    def _probe_pytubefix(self, yt: Any, url: str) -> MediaInfo:
        meta = _youtube_metadata(yt)
        formats = [
            {
                "format_id": str(getattr(stream, "itag", "") or ""),
                "ext": getattr(stream, "subtype", None),
                "height": _stream_height(stream),
                "filesize": getattr(stream, "_filesize", None) or None,
            }
            for stream in list(yt.streams)
        ]
        return MediaInfo(
            platform="youtube",
            url=url,
            title=meta["title"],
            uploader=meta["uploader"],
            duration=meta["duration"],
            thumbnail=meta["thumbnail"],
            is_live=meta["is_live"],
            view_count=meta["view_count"],
            like_count=meta["like_count"],
            formats=formats,
        )

    def _download_pytubefix(
        self,
        yt: Any,
        *,
        platform: str,
        quality: str,
        audio: bool,
        embed_cover: bool,
        on_progress: Callable[[Progress], None] | None,
        title_override: str = "",
        uploader_override: str = "",
        thumbnail_override: str = "",
    ) -> DownloadResult:
        """Download one pytubefix YouTube object.

        Audio takes the best default-track audio stream (mp4/m4a
        preferred, like the yt-dlp selector, so cover embedding and
        Telegram playback work). Video takes the highest progressive
        stream when it reaches the requested quality; otherwise the
        best adaptive video at or under the cap is merged with the
        best audio by ffmpeg. Raises on any failure so the caller
        can fall back to yt-dlp; partial files are removed first.
        """
        meta = _youtube_metadata(yt)
        if meta["is_live"]:
            raise RuntimeError("Live streams are recorded with yt-dlp.")
        if on_progress is not None:
            register = getattr(yt, "register_on_progress_callback", None)
            if callable(register):
                register(_progress_adapter(on_progress))
        title = title_override or meta["title"]
        thumbnail = thumbnail_override or meta["thumbnail"]
        video_id = str(getattr(yt, "video_id", "") or "youtube")
        stem = _safe_stem(title, video_id)
        created: list[Path] = []
        try:
            if audio:
                stream = _best_audio_stream(yt)
                if stream is None:
                    raise RuntimeError("No audio stream available.")
                path = self._download_stream(
                    stream, f"{stem} [{video_id}].{_audio_ext(stream)}", created
                )
            else:
                path = self._download_video_pytubefix(
                    yt, quality=quality, stem=stem, video_id=video_id,
                    created=created,
                )
        except Exception:
            for partial in created:
                partial.unlink(missing_ok=True)
            raise
        if audio and embed_cover and thumbnail:
            path = self._cover_embedder(path, thumbnail)
        if on_progress is not None:
            size = path.stat().st_size
            on_progress(Progress(status="finished", downloaded_bytes=size,
                                 total_bytes=size))
        return DownloadResult(
            platform=platform,
            path=path,
            engine="pytubefix",
            title=title,
            uploader=uploader_override or meta["uploader"],
            duration=meta["duration"],
            thumbnail=thumbnail,
            is_live=False,
            audio=audio,
            view_count=meta["view_count"],
            like_count=meta["like_count"],
        )

    def _download_stream(
        self, stream: Any, filename: str, created: list[Path]
    ) -> Path:
        target = self.output_dir / filename
        created.append(target)
        returned = stream.download(
            output_path=str(self.output_dir),
            filename=filename,
            skip_existing=False,
        )
        path = Path(returned) if returned else target
        if path != target:
            created.append(path)
        if not path.exists() or path.stat().st_size == 0:
            raise RuntimeError(f"pytubefix produced no file for {filename}")
        return path

    def _download_video_pytubefix(
        self,
        yt: Any,
        *,
        quality: str,
        stem: str,
        video_id: str,
        created: list[Path],
    ) -> Path:
        cap = int(quality) if quality.isdigit() else None
        progressive = _best_video_stream(
            list(yt.streams.filter(progressive=True)), cap
        )
        adaptive = _best_video_stream(
            list(yt.streams.filter(adaptive=True, only_video=True)), cap
        )
        # A progressive file that reaches the requested quality is
        # the whole download in one stream. Anything higher (best /
        # 1080, or a cap progressive cannot reach) needs the
        # adaptive video merged with separate audio.
        if progressive is not None and (
            cap is not None and (_stream_height(progressive) or 0) >= cap
            or adaptive is None
            or (_stream_height(adaptive) or 0)
            <= (_stream_height(progressive) or 0)
        ):
            ext = getattr(progressive, "subtype", None) or "mp4"
            return self._download_stream(
                progressive, f"{stem} [{video_id}].{ext}", created
            )
        if adaptive is None:
            raise RuntimeError("No video stream available.")
        audio_stream = _best_audio_stream(yt)
        if audio_stream is None:
            raise RuntimeError("No audio stream available to merge.")
        ffmpeg = shutil.which("ffmpeg")
        if not ffmpeg:
            if progressive is not None:
                ext = getattr(progressive, "subtype", None) or "mp4"
                return self._download_stream(
                    progressive, f"{stem} [{video_id}].{ext}", created
                )
            raise RuntimeError("ffmpeg is required to merge adaptive streams.")
        with tempfile.TemporaryDirectory(dir=self.output_dir) as tmp:
            tmp_dir = Path(tmp)
            video_part = Path(
                adaptive.download(
                    output_path=str(tmp_dir), filename="video.part",
                    skip_existing=False,
                )
                or tmp_dir / "video.part"
            )
            audio_part = Path(
                audio_stream.download(
                    output_path=str(tmp_dir), filename="audio.part",
                    skip_existing=False,
                )
                or tmp_dir / "audio.part"
            )
            for part in (video_part, audio_part):
                if not part.exists() or part.stat().st_size == 0:
                    raise RuntimeError("pytubefix produced an empty stream part.")
            both_mp4 = (
                getattr(adaptive, "subtype", None) == "mp4"
                and getattr(audio_stream, "subtype", None) == "mp4"
            )
            ext = "mp4" if both_mp4 else "mkv"
            output = self.output_dir / f"{stem} [{video_id}].{ext}"
            created.append(output)
            subprocess.run(
                [ffmpeg, "-y", "-i", str(video_part), "-i", str(audio_part),
                 "-map", "0:v", "-map", "1:a", "-c", "copy", str(output)],
                check=True, capture_output=True, timeout=600,
            )
        if not output.exists() or output.stat().st_size == 0:
            raise RuntimeError("ffmpeg merge produced no file.")
        return output


    # -- Innertube client rotation -----------------------------------
    def _factory_accepts(self, factory: Callable[..., Any], name: str) -> bool:
        try:
            params = inspect.signature(factory).parameters
        except (TypeError, ValueError):
            return False
        return name in params or any(
            param.kind is inspect.Parameter.VAR_KEYWORD
            for param in params.values()
        )

    def _make_youtube(
        self, url: str, client: str,
        callback: Callable[..., None] | None,
    ) -> Any:
        kwargs: dict[str, Any] = {"on_progress_callback": callback}
        if self._factory_accepts(self._youtube_factory, "client"):
            kwargs["client"] = client
        return self._youtube_factory(url, **kwargs)

    def _with_youtube_clients(
        self,
        attempt: Callable[[Any], Any],
        *,
        url: str,
        callback: Callable[..., None] | None = None,
    ) -> Any:
        """Run ``attempt(yt)`` per Innertube client until one works.

        Each failure is logged with client name and reason; returns
        None only after every client failed (caller falls back).
        Injected factories without a ``client`` parameter (tests)
        get exactly one attempt, as before.
        """
        rotates = self._factory_accepts(self._youtube_factory, "client")
        clients = YOUTUBE_CLIENTS if rotates else YOUTUBE_CLIENTS[:1]
        for client in clients:
            try:
                yt = self._make_youtube(url, client, callback)
                return attempt(yt)
            except Exception as error:
                logger.warning(
                    "pytubefix client %s failed for %s: %s: %s",
                    client, url, type(error).__name__, error,
                )
        logger.warning(
            "pytubefix: all %d clients failed for %s, "
            "falling back to yt-dlp",
            len(clients), url,
        )
        return None

    def _search_youtube_clients(
        self, query: str, attempt: Callable[[Any], Any]
    ) -> Any:
        """Spotify match: Search + download per Innertube client."""
        rotates = self._factory_accepts(self._search_factory, "client")
        clients = YOUTUBE_CLIENTS if rotates else YOUTUBE_CLIENTS[:1]
        for client in clients:
            try:
                kwargs: dict[str, Any] = {}
                if rotates:
                    kwargs = {"client": client}
                videos = self._search_factory(query, **kwargs).videos
                if not videos:
                    raise RuntimeError(f"No YouTube match for {query!r}.")
                return attempt(videos[0])
            except Exception as error:
                logger.warning(
                    "pytubefix search client %s failed for %r: %s: %s",
                    client, query, type(error).__name__, error,
                )
        logger.warning(
            "pytubefix search: all %d clients failed for %r, "
            "falling back to yt-dlp",
            len(clients), query,
        )
        return None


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
            result = self._search_youtube_clients(
                query,
                lambda yt: self._download_pytubefix(
                    yt,
                    platform=platform, quality="audio", audio=True,
                    embed_cover=embed_cover, on_progress=on_progress,
                    title_override=spotify_title,
                    uploader_override=spotify_artist,
                    thumbnail_override=spotify_thumb,
                ),
            )
            if result is not None:
                return result
        elif (
            platform == "youtube"
            and not live_duration
            and not live_from_start
            and "/live/" not in urlparse(url).path
        ):
            callback = (
                _progress_adapter(on_progress)
                if on_progress is not None
                else None
            )
            result = self._with_youtube_clients(
                lambda yt: self._download_pytubefix(
                    yt, platform=platform, quality=quality, audio=audio,
                    embed_cover=embed_cover, on_progress=on_progress,
                ),
                url=url,
                callback=callback,
            )
            if result is not None:
                return result

        options = self._options(format=_format_selector(quality, audio))
        if live_from_start:
            options["live_from_start"] = True
        if live_duration:
            options["download_ranges"] = _download_ranges(live_duration)
            options["force_keyframes_at_cuts"] = True
        if on_progress is not None:
            options["progress_hooks"] = [lambda data: on_progress(_to_progress(data))]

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
        if platform == "youtube":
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
            result = self._search_youtube_clients(
                query,
                lambda yt, query=query: self._download_pytubefix(
                    yt,
                    platform=platform, quality="audio", audio=True,
                    embed_cover=bool(kwargs.get("embed_cover", True)),
                    on_progress=kwargs.get("on_progress"),
                    title_override=query,
                ),
            )
            if result is not None:
                results.append(result)
                continue
            target = f"ytsearch1:{query}"
            options = self._options(format=_format_selector("audio", True))
            with self._ydl_factory(options) as ydl:
                info = ydl.extract_info(target, download=True)
                if info.get("entries"):
                    info = info["entries"][0]
                filename = ydl.prepare_filename(info)
            results.append(
                DownloadResult(
                    platform=platform,
                    path=Path(filename),
                    title=query,
                    audio=True,
                )
            )
        return results


def _safe(getter: Callable[[], Any], default: Any = None) -> Any:
    try:
        value = getter()
    except Exception:
        return default
    return default if value is None else value


def _youtube_metadata(yt: Any) -> dict[str, Any]:
    """DownloadResult/MediaInfo fields from a pytubefix YouTube.

    Verified against pytubefix 11.4.0: title/author/length/
    thumbnail_url/views are properties; likes returns a digit
    string (or "" when YouTube hides it) and can raise, so every
    field is read defensively and a missing one stays empty
    instead of failing the whole download.
    """
    details = _safe(
        lambda: (yt.vid_info or {}).get("videoDetails") or {}, {}
    )
    likes_raw = _safe(lambda: yt.likes, "")
    likes_digits = "".join(
        char for char in str(likes_raw or "") if char.isdigit()
    )
    duration = _safe(lambda: int(yt.length), None)
    views = _safe(lambda: int(yt.views), None)
    return {
        "title": str(_safe(lambda: yt.title, "") or ""),
        "uploader": str(_safe(lambda: yt.author, "") or ""),
        "duration": duration or None,
        "thumbnail": str(_safe(lambda: yt.thumbnail_url, "") or ""),
        "is_live": bool(details.get("isLive") or details.get("isLiveContent")),
        "view_count": views,
        "like_count": int(likes_digits) if likes_digits else None,
    }


def _abr_value(stream: Any) -> int:
    digits = "".join(
        char for char in str(getattr(stream, "abr", "") or "") if char.isdigit()
    )
    return int(digits) if digits else 0


def _stream_height(stream: Any) -> int | None:
    height = getattr(stream, "height", None)
    if height:
        return int(height)
    digits = "".join(
        char
        for char in str(getattr(stream, "resolution", "") or "")
        if char.isdigit()
    )
    return int(digits) if digits else None


def _best_audio_stream(yt: Any) -> Any | None:
    query = yt.streams.filter(only_audio=True)
    default_track = getattr(query, "get_default_audio_track", None)
    if callable(default_track):
        # Dubbed tracks are not the original audio; the default
        # track query keeps only the original (all tracks when
        # there is no dubbing).
        query = default_track()
    candidates = [
        stream for stream in list(query)
        if not getattr(stream, "is_drc", False)
    ]
    if not candidates:
        return None
    # Mirror the yt-dlp selector bestaudio[ext=m4a]/bestaudio.
    mp4 = [s for s in candidates if getattr(s, "subtype", None) == "mp4"]
    pool = mp4 or candidates
    return max(pool, key=lambda s: (_abr_value(s), getattr(s, "bitrate", 0) or 0))


def _best_video_stream(streams: list[Any], cap: int | None) -> Any | None:
    candidates = [
        stream for stream in streams
        if _stream_height(stream) is not None
        and (cap is None or (_stream_height(stream) or 0) <= cap)
    ]
    if not candidates:
        return None
    return max(
        candidates,
        key=lambda s: (
            _stream_height(s) or 0,
            getattr(s, "bitrate", 0) or 0,
        ),
    )


def _audio_ext(stream: Any) -> str:
    subtype = getattr(stream, "subtype", None) or "m4a"
    return "m4a" if subtype == "mp4" else str(subtype)


def _safe_stem(title: str, video_id: str) -> str:
    stem = re.sub(r'[\\/:*?"<>|\x00-\x1f]', " ", title)
    stem = re.sub(r"\s+", " ", stem).strip(" .")[:80].strip(" .")
    return stem or video_id


def _progress_adapter(
    on_progress: Callable[[Progress], None]
) -> Callable[..., None]:
    """pytubefix (stream, chunk, bytes_remaining) -> Progress."""

    def callback(stream: Any, chunk: bytes, bytes_remaining: int) -> None:
        total = _safe(lambda: int(stream.filesize), None)
        downloaded = (
            max(0, total - bytes_remaining) if total else len(chunk or b"")
        )
        on_progress(
            Progress(
                status="downloading",
                downloaded_bytes=downloaded,
                total_bytes=total,
            )
        )

    return callback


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
