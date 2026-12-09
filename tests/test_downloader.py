"""Downloader tests: fake yt-dlp and fake Spotify metadata, no network."""

from __future__ import annotations

import json
import pathlib
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

from mgngram import (
    Downloader,
    detect_platform,
    explain_error,
    format_count,
    format_duration,
    send_download,
)


class FakeYDL:
    last_options = None
    last_target = None

    def __init__(self, options):
        FakeYDL.last_options = options
        self.options = options

    def __enter__(self):
        return self

    def __exit__(self, *args):
        return False

    def extract_info(self, target, download=True):
        FakeYDL.last_target = target
        info = {
            "id": "vid123",
            "ext": "mp4",
            "title": "عنوان الفيديو",
            "uploader": "القناة",
            "duration": 125,
            "thumbnail": "https://example.com/t.jpg",
            "is_live": "live" in target,
            "view_count": 1234567,
            "like_count": 45678,
            "formats": [{"format_id": "22", "ext": "mp4", "height": 720}],
        }
        if download:
            outtmpl = self.options["outtmpl"]
            path = Path(outtmpl.replace("%(title).80s", "video").replace(
                "%(id)s", "vid123").replace("%(ext)s", "mp4"))
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b"fake-media")
            info["_path"] = str(path)
            for hook in self.options.get("progress_hooks", []):
                hook({"status": "downloading", "downloaded_bytes": 50,
                      "total_bytes": 100})
        return info

    def prepare_filename(self, info):
        return info["_path"]


def spotify_opener(url: str) -> str:
    if "oembed" in url:
        return json.dumps({
            "title": "أغنية حلوة - song by فنان",
            "thumbnail_url": "https://example.com/cover.jpg",
        })
    return (
        '{"title":"أغنية أولى","subtitle":"فنان"}'
        '{"title":"أغنية تانية","subtitle":"فنانة"}'
    )


def failing_youtube(url, on_progress_callback=None):
    raise RuntimeError("pytubefix bot wall (fake)")


def failing_search(query):
    raise RuntimeError("pytubefix search failed (fake)")


class FakeStream:
    """Mirrors the verified pytubefix Stream surface we use."""

    def __init__(self, itag, subtype, *, abr=None, resolution=None,
                 progressive=False, only_audio=False, only_video=False,
                 is_drc=False, default_track=True, content=b"fake-stream"):
        self.itag = itag
        self.subtype = subtype
        self.abr = abr
        self.resolution = resolution
        self.height = int(resolution[:-1]) if resolution else None
        self.bitrate = 1_000_000
        self.is_progressive = progressive
        self.is_adaptive = not progressive
        self.includes_audio_track = not only_video
        self.includes_video_track = not only_audio
        self.is_drc = is_drc
        self.is_default_audio_track = default_track
        self.content = content
        self.filesize = len(content)
        self._filesize = len(content)
        self.owner = None
        self.downloaded = False

    def download(self, output_path=None, filename=None, skip_existing=True):
        self.downloaded = True
        path = Path(output_path) / filename
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(self.content)
        callback = getattr(self.owner, "progress_callback", None)
        if callback is not None:
            callback(self, self.content, 0)
        return str(path)


class FakeStreamQuery:
    def __init__(self, streams):
        self.fmt_streams = list(streams)

    def __iter__(self):
        return iter(self.fmt_streams)

    def __len__(self):
        return len(self.fmt_streams)

    def filter(self, only_audio=None, only_video=None, progressive=None,
               adaptive=None, subtype=None, **kwargs):
        streams = self.fmt_streams
        if only_audio:
            streams = [s for s in streams
                       if s.includes_audio_track and not s.includes_video_track]
        if only_video:
            streams = [s for s in streams
                       if s.includes_video_track and not s.includes_audio_track]
        if progressive:
            streams = [s for s in streams if s.is_progressive]
        if adaptive:
            streams = [s for s in streams if s.is_adaptive]
        if subtype:
            streams = [s for s in streams if s.subtype == subtype]
        return FakeStreamQuery(streams)

    def get_default_audio_track(self):
        return FakeStreamQuery(
            [s for s in self.fmt_streams if s.is_default_audio_track]
        )

    def order_by(self, attribute):
        def key(stream):
            value = getattr(stream, attribute, "") or ""
            digits = "".join(c for c in str(value) if c.isdigit())
            return int(digits) if digits else 0

        return FakeStreamQuery(sorted(self.fmt_streams, key=key))

    def last(self):
        return self.fmt_streams[-1] if self.fmt_streams else None

    def first(self):
        return self.fmt_streams[0] if self.fmt_streams else None


class FakeYouTube:
    """Mirrors pytubefix YouTube metadata (likes is a digit string)."""

    def __init__(self, url="https://youtu.be/abc123",
                 on_progress_callback=None, streams=None):
        self.watch_url = url
        self.video_id = "abc123"
        self.title = "عنوان يوتيوب"
        self.author = "قناة يوتيوب"
        self.length = 95
        self.thumbnail_url = "https://example.com/yt.jpg"
        self.views = 1234567
        self.likes = "45678"
        self.vid_info = {"videoDetails": {"title": self.title}}
        self.progress_callback = on_progress_callback
        if streams is None:
            streams = [
                FakeStream(140, "mp4", abr="128kbps", only_audio=True,
                           content=b"audio-m4a"),
                FakeStream(251, "webm", abr="160kbps", only_audio=True,
                           content=b"audio-webm"),
                FakeStream(1401, "mp4", abr="128kbps", only_audio=True,
                           default_track=False, content=b"audio-dubbed"),
                FakeStream(18, "mp4", resolution="360p", progressive=True,
                           content=b"progressive-360"),
                FakeStream(22, "mp4", resolution="720p", progressive=True,
                           content=b"progressive-720"),
                FakeStream(137, "mp4", resolution="1080p", only_video=True,
                           content=b"adaptive-1080"),
                FakeStream(136, "mp4", resolution="720p", only_video=True,
                           content=b"adaptive-720"),
            ]
        for stream in streams:
            stream.owner = self
        self.streams = FakeStreamQuery(streams)

    def register_on_progress_callback(self, callback):
        self.progress_callback = callback


class FakeSearch:
    def __init__(self, query):
        self.query = query
        self.videos = [FakeYouTube()]


class PlatformTests(unittest.TestCase):
    def test_detect_all_platforms(self) -> None:
        cases = {
            "https://www.youtube.com/watch?v=abc": "youtube",
            "https://youtu.be/abc": "youtube",
            "https://music.youtube.com/watch?v=abc": "youtube",
            "https://www.tiktok.com/@u/video/1": "tiktok",
            "https://www.facebook.com/watch/?v=1": "facebook",
            "https://fb.watch/abc": "facebook",
            "https://www.instagram.com/reel/abc/": "instagram",
            "https://open.spotify.com/track/abc": "spotify",
            "https://soundcloud.com/artist/track": "soundcloud",
            "https://example.com/x": None,
        }
        for url, expected in cases.items():
            self.assertEqual(detect_platform(url), expected, url)

    def test_format_count(self) -> None:
        self.assertEqual(format_count(950), "950")
        self.assertEqual(format_count(12300), "12.3K")
        self.assertEqual(format_count(4500000), "4.5M")
        self.assertEqual(format_count(None), "")

    def test_format_duration(self) -> None:
        self.assertEqual(format_duration(125), "2:05")
        self.assertEqual(format_duration(3725), "1:02:05")
        self.assertEqual(format_duration(None), "")


class DownloadTests(unittest.TestCase):
    def make(self, tmp):
        return Downloader(
            tmp, ydl_factory=FakeYDL, url_opener=spotify_opener,
            youtube_factory=failing_youtube, search_factory=failing_search,
        )

    def test_probe(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            info = self.make(tmp).probe("https://youtu.be/abc")
            self.assertEqual(info.platform, "youtube")
            self.assertEqual(info.title, "عنوان الفيديو")
            self.assertEqual(info.duration, 125)
            self.assertFalse(info.is_live)

    def test_download_video_quality_and_progress(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            seen = []
            result = self.make(tmp).download(
                "https://www.tiktok.com/@u/video/1",
                quality="720",
                on_progress=seen.append,
            )
            self.assertTrue(result.path.exists())
            self.assertIn("bestvideo[height<=720]+bestaudio", FakeYDL.last_options["format"])
            self.assertEqual(FakeYDL.last_options["merge_output_format"], "mp4")
            self.assertEqual(FakeYDL.last_options["retries"], 5)
            self.assertIn("js_runtimes", FakeYDL.last_options)
            self.assertEqual(seen[0].percent, 50.0)

    def test_download_audio(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            result = self.make(tmp).download(
                "https://soundcloud.com/a/b", audio=True
            )
            self.assertTrue(result.audio)
            self.assertIn("bestaudio", FakeYDL.last_options["format"])

    def test_live_recording_options(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            result = self.make(tmp).download(
                "https://www.youtube.com/live/abc",
                live_duration=60,
                live_from_start=True,
            )
            self.assertTrue(result.is_live)
            self.assertTrue(FakeYDL.last_options["live_from_start"])
            ranges = list(FakeYDL.last_options["download_ranges"]({}, None))
            self.assertEqual(ranges, [{"start_time": 0, "end_time": 60}])

    def test_spotify_track_matched_on_youtube(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            downloader = self.make(tmp)
            info = downloader.probe("https://open.spotify.com/track/abc")
            self.assertEqual((info.title, info.uploader), ("أغنية حلوة", "فنان"))
            result = downloader.download("https://open.spotify.com/track/abc")
            self.assertTrue(result.audio)
            self.assertEqual(result.title, "أغنية حلوة")
            self.assertTrue(FakeYDL.last_target.startswith("ytsearch1:أغنية حلوة"))

    def test_spotify_playlist(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            downloader = self.make(tmp)
            tracks = downloader.spotify_playlist_tracks(
                "https://open.spotify.com/playlist/abc123"
            )
            self.assertEqual(len(tracks), 2)
            results = downloader.download_playlist(
                "https://open.spotify.com/playlist/abc123"
            )
            self.assertEqual(len(results), 2)

    def test_audio_embeds_cover(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            calls = []

            def embedder(path, thumbnail):
                calls.append((path, thumbnail))
                return path

            downloader = Downloader(
                tmp, ydl_factory=FakeYDL, cover_embedder=embedder,
                youtube_factory=failing_youtube,
            )
            downloader.download("https://youtu.be/abc", audio=True)
            self.assertEqual(len(calls), 1)
            self.assertEqual(calls[0][1], "https://example.com/t.jpg")

    def test_video_does_not_embed_cover(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            calls = []
            downloader = Downloader(
                tmp,
                ydl_factory=FakeYDL,
                cover_embedder=lambda path, thumb: calls.append(thumb) or path,
            )
            downloader.download("https://www.tiktok.com/@u/video/1")
            self.assertEqual(calls, [])

    def test_unsupported_and_bad_quality(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            downloader = self.make(tmp)
            with self.assertRaises(ValueError):
                downloader.download("https://example.com/x")
            with self.assertRaises(ValueError):
                downloader.download("https://youtu.be/abc", quality="4k")


class FakeMessage:
    def __init__(self) -> None:
        self.chat = SimpleNamespace(id=1)
        self.replies = []

    async def reply(self, text, **kwargs):
        status = SimpleNamespace(
            text=text,
            deleted=False,
            edit_text=self._edit,
            delete=self._delete,
        )
        self.replies.append(status)
        return status

    async def _edit(self, text):
        raise RuntimeError("MESSAGE_NOT_MODIFIED")

    async def _delete(self):
        return None


class FakeClient:
    def __init__(self) -> None:
        self.videos = []
        self.audios = []

    async def send_video(self, chat_id, video, **kwargs):
        self.videos.append((chat_id, video, kwargs))

    async def send_audio(self, chat_id, audio, **kwargs):
        self.audios.append((chat_id, audio, kwargs))


class PyTubeFixTests(unittest.TestCase):
    def make(self, tmp, **kwargs):
        kwargs.setdefault("ydl_factory", FakeYDL)
        kwargs.setdefault("youtube_factory", FakeYouTube)
        kwargs.setdefault("search_factory", FakeSearch)
        kwargs.setdefault("url_opener", spotify_opener)
        kwargs.setdefault("cover_embedder", lambda path, thumb: path)
        return Downloader(tmp, **kwargs)

    def test_probe_pytubefix(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            info = self.make(tmp).probe("https://youtu.be/abc123")
            self.assertEqual(info.title, "عنوان يوتيوب")
            self.assertEqual(info.uploader, "قناة يوتيوب")
            self.assertEqual(info.duration, 95)
            self.assertEqual(info.view_count, 1234567)
            self.assertEqual(info.like_count, 45678)
            self.assertTrue(info.formats)

    def test_youtube_audio_pytubefix_first(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            FakeYDL.last_target = None
            covers = []
            seen = []
            downloader = self.make(
                tmp,
                cover_embedder=lambda p, t: covers.append(t) or p,
            )
            result = downloader.download(
                "https://youtu.be/abc123", audio=True,
                on_progress=seen.append,
            )
            self.assertTrue(result.audio)
            self.assertEqual(result.path.suffix, ".m4a")
            # Best mp4 default-track audio, not webm or the dub.
            self.assertEqual(result.path.read_bytes(), b"audio-m4a")
            self.assertEqual(result.title, "عنوان يوتيوب")
            self.assertEqual(result.view_count, 1234567)
            self.assertEqual(result.like_count, 45678)
            self.assertEqual(covers, ["https://example.com/yt.jpg"])
            self.assertTrue(seen)
            self.assertEqual(seen[-1].status, "finished")
            self.assertIsNone(FakeYDL.last_target)  # yt-dlp untouched

    def test_youtube_video_progressive_at_quality(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            result = self.make(tmp).download(
                "https://youtu.be/abc123", quality="720"
            )
            self.assertEqual(result.path.read_bytes(), b"progressive-720")
            self.assertFalse(result.audio)

    def test_youtube_video_best_merges_adaptive(self) -> None:
        import shutil
        import subprocess

        ffmpeg = shutil.which("ffmpeg")
        if not ffmpeg:
            self.skipTest("ffmpeg not installed")
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            video_file = tmp_path / "v.mp4"
            audio_file = tmp_path / "a.m4a"
            subprocess.run(
                [ffmpeg, "-y", "-f", "lavfi", "-i",
                 "testsrc=duration=1:size=320x240:rate=10",
                 "-c:v", "libx264", "-pix_fmt", "yuv420p", str(video_file)],
                check=True, capture_output=True,
            )
            subprocess.run(
                [ffmpeg, "-y", "-f", "lavfi", "-i",
                 "sine=frequency=440:duration=1",
                 "-c:a", "aac", str(audio_file)],
                check=True, capture_output=True,
            )
            streams = [
                FakeStream(140, "mp4", abr="128kbps", only_audio=True,
                           content=audio_file.read_bytes()),
                FakeStream(22, "mp4", resolution="720p", progressive=True,
                           content=b"progressive-720"),
                FakeStream(137, "mp4", resolution="1080p", only_video=True,
                           content=video_file.read_bytes()),
            ]
            downloader = self.make(
                tmp,
                youtube_factory=lambda url, on_progress_callback=None:
                    FakeYouTube(url, on_progress_callback, streams=streams),
            )
            result = downloader.download("https://youtu.be/abc123")
            self.assertEqual(result.path.suffix, ".mp4")
            probe = subprocess.run(
                [ffmpeg, "-i", str(result.path)],
                capture_output=True, text=True,
            )
            self.assertIn("Video:", probe.stderr)
            self.assertIn("Audio:", probe.stderr)

    def test_pytubefix_failure_falls_back_to_ytdlp(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            downloader = self.make(tmp, youtube_factory=failing_youtube)
            result = downloader.download("https://youtu.be/abc123")
            self.assertTrue(result.path.exists())
            self.assertEqual(result.title, "عنوان الفيديو")  # FakeYDL

    def test_pytubefix_partial_file_cleaned_before_fallback(self) -> None:
        class BrokenStream(FakeStream):
            def download(self, output_path=None, filename=None,
                         skip_existing=True):
                path = Path(output_path) / filename
                path.write_bytes(b"partial")
                raise RuntimeError("connection reset")

        streams = [BrokenStream(140, "mp4", abr="128kbps", only_audio=True)]
        with tempfile.TemporaryDirectory() as tmp:
            downloader = self.make(
                tmp,
                youtube_factory=lambda url, on_progress_callback=None:
                    FakeYouTube(url, on_progress_callback, streams=streams),
            )
            result = downloader.download(
                "https://youtu.be/abc123", audio=True
            )
            self.assertTrue(result.path.exists())
            leftovers = [p for p in Path(tmp).iterdir()
                         if p.read_bytes() == b"partial"]
            self.assertEqual(leftovers, [])

    def test_spotify_matched_via_pytubefix_search(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            FakeYDL.last_target = None
            result = self.make(tmp).download(
                "https://open.spotify.com/track/abc"
            )
            self.assertTrue(result.audio)
            self.assertEqual(result.title, "أغنية حلوة")
            self.assertEqual(result.uploader, "فنان")
            self.assertEqual(result.thumbnail, "https://example.com/cover.jpg")
            self.assertEqual(result.path.read_bytes(), b"audio-m4a")
            self.assertIsNone(FakeYDL.last_target)

    def test_live_skips_pytubefix(self) -> None:
        calls = []

        def counting(url, on_progress_callback=None):
            calls.append(url)
            return FakeYouTube(url, on_progress_callback)

        with tempfile.TemporaryDirectory() as tmp:
            downloader = self.make(tmp, youtube_factory=counting)
            result = downloader.download(
                "https://www.youtube.com/live/abc", live_duration=60
            )
            self.assertTrue(result.is_live)
            self.assertEqual(calls, [])

    def test_client_rotation_until_one_works(self) -> None:
        attempts = []

        def rotating(url, on_progress_callback=None, client=None):
            attempts.append(client)
            if client in ("ANDROID_VR", "IOS"):
                raise RuntimeError(f"bot wall on {client}")
            return FakeYouTube(url, on_progress_callback)

        with tempfile.TemporaryDirectory() as tmp:
            downloader = self.make(tmp, youtube_factory=rotating)
            with self.assertLogs("mgngram.downloader", level="WARNING") as logs:
                result = downloader.download(
                    "https://youtu.be/abc123", audio=True
                )
            self.assertEqual(result.path.read_bytes(), b"audio-m4a")
            self.assertEqual(attempts, ["ANDROID_VR", "IOS", "TV"])
            self.assertEqual(result.engine, "pytubefix")
            self.assertTrue(any("ANDROID_VR" in line for line in logs.output))
            self.assertTrue(any("bot wall on IOS" in line for line in logs.output))

    def test_all_clients_fail_logs_and_falls_back(self) -> None:
        attempts = []

        def always_fail(url, on_progress_callback=None, client=None):
            attempts.append(client)
            raise RuntimeError("Sign in to confirm you're not a bot")

        with tempfile.TemporaryDirectory() as tmp:
            downloader = self.make(tmp, youtube_factory=always_fail)
            with self.assertLogs("mgngram.downloader", level="WARNING") as logs:
                result = downloader.download("https://youtu.be/abc123")
            self.assertTrue(result.path.exists())  # yt-dlp fallback
            # Non-interactive clients only: no use_po_token prompt
            # path, then yt-dlp (bgutil) fallback.
            self.assertEqual(
                attempts,
                ["ANDROID_VR", "IOS", "TV", "VISION_OS"],
            )
            self.assertEqual(result.engine, "yt-dlp")
            self.assertTrue(any("all 4 clients failed" in line
                                for line in logs.output))


class ForbiddenFallbackTests(unittest.TestCase):
    def test_youtube_403_retries_other_client(self) -> None:
        attempts = []

        class FlakyYDL(FakeYDL):
            def extract_info(self, target, download=True):
                attempts.append(self.options.get("extractor_args"))
                if len(attempts) == 1:
                    raise RuntimeError("HTTP Error 403: Forbidden")
                return super().extract_info(target, download=download)

        with tempfile.TemporaryDirectory() as tmp:
            downloader = Downloader(tmp, ydl_factory=FlakyYDL,
                                    youtube_factory=failing_youtube)
            result = downloader.download("https://youtu.be/abc")
            self.assertTrue(result.path.exists())
            self.assertEqual(len(attempts), 2)
            self.assertEqual(
                attempts[1], {"youtube": {"player_client": ["android_vr"]}}
            )


class CookiesPlayerClientTests(unittest.TestCase):
    def test_cookies_no_forced_player_client(self) -> None:
        import os
        from unittest import mock

        seen = []

        class RecordingYDL(FakeYDL):
            def extract_info(self, target, download=True):
                seen.append(self.options)
                return super().extract_info(target, download=download)

        with tempfile.TemporaryDirectory() as tmp:
            cookies = pathlib.Path(tmp) / "cookies.txt"
            cookies.write_text("# Netscape HTTP Cookie File\n")
            with mock.patch.dict(
                os.environ,
                {"YOUTUBE_POT_PROVIDER_URL": "http://127.0.0.1:4416"},
            ):
                downloader = Downloader(
                    tmp, cookies_file=str(cookies),
                    ydl_factory=RecordingYDL,
                    youtube_factory=failing_youtube,
                )
                result = downloader.download("https://youtu.be/abc")
            self.assertTrue(result.path.exists())
            self.assertEqual(seen[0]["cookiefile"], str(cookies))
            self.assertNotIn(
                "youtube", seen[0].get("extractor_args") or {}
            )
            self.assertIn(
                "youtubepot-bgutilhttp", seen[0]["extractor_args"]
            )

    def test_unbound_local_retries_plain(self) -> None:
        attempts = []

        class CrashYDL(FakeYDL):
            def extract_info(self, target, download=True):
                attempts.append(self.options)
                if len(attempts) == 1:
                    raise UnboundLocalError(
                        "cannot access local variable 'new_player_ytcfg'"
                    )
                return super().extract_info(target, download=download)

        with tempfile.TemporaryDirectory() as tmp:
            downloader = Downloader(tmp, ydl_factory=CrashYDL,
                                    youtube_factory=failing_youtube)
            result = downloader.download("https://youtu.be/abc")
            self.assertTrue(result.path.exists())
            self.assertEqual(len(attempts), 2)
            self.assertNotIn("extractor_args", attempts[1])


class ExplainDownloadErrorTests(unittest.TestCase):
    def test_format_unavailable_arabic(self) -> None:
        error = RuntimeError(
            "ERROR: [youtube] X: Requested format is not available"
        )
        explained = explain_error(error)
        self.assertIn("الصيغة المطلوبة مش متاحة", str(explained))

    def test_timeout_arabic(self) -> None:
        explained = explain_error(RuntimeError("The read operation timed out"))
        self.assertIn("الاتصال بالمنصة", str(explained))


class TelegramSendTests(unittest.IsolatedAsyncioTestCase):
    async def test_send_download_video(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            downloader = Downloader(tmp, ydl_factory=FakeYDL,
                                    youtube_factory=failing_youtube)
            client = FakeClient()
            result = await send_download(
                client, FakeMessage(), "https://youtu.be/abc",
                downloader=downloader,
            )
            self.assertEqual(len(client.videos), 1)
            caption = client.videos[0][2]["caption"]
            self.assertIn("عنوان الفيديو", caption)
            self.assertIn("المشاهدات 1.2M", caption)
            self.assertIn("اللايكات 45.7K", caption)
            self.assertTrue(result.path.exists())


if __name__ == "__main__":
    unittest.main()
