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



class YouTubeYtDlpTests(unittest.TestCase):
    """YouTube probe/download go through yt-dlp only."""

    def make(self, tmp, **kwargs):
        kwargs.setdefault("ydl_factory", FakeYDL)
        kwargs.setdefault("url_opener", spotify_opener)
        kwargs.setdefault("cover_embedder", lambda path, thumb: path)
        return Downloader(tmp, **kwargs)

    def test_probe_youtube_via_ytdlp(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            info = self.make(tmp).probe("https://youtu.be/abc123")
            self.assertEqual(info.platform, "youtube")
            self.assertEqual(info.title, "عنوان الفيديو")
            self.assertEqual(info.view_count, 1234567)
            self.assertEqual(info.like_count, 45678)
            self.assertTrue(info.formats)
            self.assertEqual(FakeYDL.last_target, "https://youtu.be/abc123")

    def test_download_youtube_audio_engine_ytdlp(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            covers = []
            seen = []
            downloader = self.make(
                tmp, cover_embedder=lambda p, t: covers.append(t) or p
            )
            result = downloader.download(
                "https://youtu.be/abc123", audio=True,
                on_progress=seen.append,
            )
            self.assertEqual(result.engine, "yt-dlp")
            self.assertTrue(result.audio)
            self.assertIn("bestaudio", FakeYDL.last_options["format"])
            self.assertEqual(covers, ["https://example.com/t.jpg"])
            self.assertTrue(seen)

    def test_download_youtube_video_best_merges(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            result = self.make(tmp).download("https://youtu.be/abc123")
            self.assertEqual(result.engine, "yt-dlp")
            self.assertEqual(
                FakeYDL.last_options["format"], "bestvideo+bestaudio/best"
            )

    def test_spotify_playlist_engine_and_cover(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            covers = []
            downloader = self.make(
                tmp, cover_embedder=lambda p, t: covers.append(t) or p
            )
            results = downloader.download_playlist(
                "https://open.spotify.com/playlist/abc123"
            )
            self.assertEqual(len(results), 2)
            self.assertTrue(all(r.engine == "yt-dlp" for r in results))
            self.assertTrue(all(r.audio for r in results))
            self.assertEqual(len(covers), 2)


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
            downloader = Downloader(tmp, ydl_factory=FlakyYDL)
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
            downloader = Downloader(tmp, ydl_factory=CrashYDL)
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
            downloader = Downloader(tmp, ydl_factory=FakeYDL)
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
