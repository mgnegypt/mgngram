"""Phase 2 tests: media parsing, cards, queue and controls.

No network: yt-dlp is faked through the factory injection point, and
cards render from solid-colour PIL images with an Arabic title.
"""

from __future__ import annotations

import io
import unittest
from types import SimpleNamespace

from mgngram import (
    PlayQueue,
    QueueManager,
    RepeatMode,
    SongCard,
    Track,
    apply_control,
    controls_keyboard,
    download_audio,
    format_duration,
    parse_control_callback,
    parse_track_info,
    render_song_card,
    search_track,
)
from mgngram.media import download_thumbnail, thumbnail_urls


def track(number: int) -> Track:
    return Track(id=f"id{number}", title=f"Song {number}", artist="Artist", duration=180)


class MediaTests(unittest.TestCase):
    def test_parse_search_result(self) -> None:
        info = {
            "entries": [
                {
                    "id": "abc123",
                    "title": "أغنية",
                    "uploader": "مطرب",
                    "duration": 245,
                    "thumbnail": "https://example.invalid/t.jpg",
                    "upload_date": "20240115",
                }
            ]
        }
        parsed = parse_track_info(info)
        self.assertEqual(parsed.id, "abc123")
        self.assertEqual(parsed.artist, "مطرب")
        self.assertEqual(parsed.year, "2024")
        self.assertEqual(parsed.duration_text, "4:05")
        self.assertIn("abc123", parsed.url)

    def test_parse_empty_raises(self) -> None:
        with self.assertRaises(LookupError):
            parse_track_info({"entries": []})

    def test_format_duration(self) -> None:
        self.assertEqual(format_duration(0), "0:00")
        self.assertEqual(format_duration(65), "1:05")
        self.assertEqual(format_duration(3725), "1:02:05")
        self.assertEqual(format_duration(None), "0:00")

    def test_search_with_fake_ydl(self) -> None:
        seen = {}

        class FakeYDL:
            def __init__(self, options):
                seen.update(options)

            def __enter__(self):
                return self

            def __exit__(self, *args):
                return False

            def extract_info(self, query, download=False):
                seen["query"] = query
                return {"id": "x1", "title": "T", "duration": 10}

        result = search_track("query", ydl_factory=FakeYDL)
        self.assertEqual(result.id, "x1")
        self.assertEqual(seen["default_search"], "ytsearch1")
        self.assertTrue(seen["skip_download"])

    def test_thumbnail_fallback_order(self) -> None:
        item = Track(id="vid", title="T", thumbnail="https://example.invalid/a.jpg")
        self.assertEqual(
            thumbnail_urls(item),
            ["https://example.invalid/a.jpg", "https://i.ytimg.com/vi/vid/hqdefault.jpg"],
        )
        attempts = []

        def opener(url):
            attempts.append(url)
            if len(attempts) == 1:
                raise OSError("nope")
            return b"jpeg-bytes"

        self.assertEqual(download_thumbnail(item, opener=opener), b"jpeg-bytes")
        self.assertEqual(len(attempts), 2)

    def test_download_audio_path(self) -> None:
        class FakeYDL:
            def __init__(self, options):
                self.options = options

            def __enter__(self):
                return self

            def __exit__(self, *args):
                return False

            def extract_info(self, query, download=True):
                return {
                    "id": "x1",
                    "requested_downloads": [{"filepath": "downloads/x1.m4a"}],
                }

            def prepare_filename(self, info):
                return "downloads/x1.m4a"

        import tempfile
        from pathlib import Path

        with tempfile.TemporaryDirectory() as tmp:
            path = download_audio(track(1), tmp, ydl_factory=FakeYDL)
            self.assertEqual(path, Path("downloads/x1.m4a"))


class CardTests(unittest.TestCase):
    def _images(self):
        from PIL import Image

        return (
            Image.new("RGB", (640, 640), (180, 40, 40)),
            Image.new("RGB", (512, 512), (40, 90, 180)),
            Image.new("RGB", (512, 512), (40, 160, 90)),
        )

    def test_both_templates_render_png(self) -> None:
        from PIL import Image

        cover, user, chat = self._images()
        for template in ("tray", "glass"):
            buffer = render_song_card(
                title="أغنية عربية طويلة للتجربة",
                artist="مطرب",
                duration="3:45",
                cover_image=cover,
                user_image=user,
                chat_image=chat,
                user_name="محمود",
                chat_name="الجروب",
                template=template,
            )
            self.assertIsInstance(buffer, io.BytesIO)
            image = Image.open(buffer)
            self.assertEqual(image.format, "PNG")
            self.assertEqual(image.size, (1280, 720))

    def test_unknown_template_rejected(self) -> None:
        with self.assertRaises(ValueError):
            SongCard(title="T", template="nope").render()

    def test_missing_images_use_placeholder(self) -> None:
        from PIL import Image

        buffer = render_song_card(title="No images")
        self.assertEqual(Image.open(buffer).size, (1280, 720))


class QueueTests(unittest.TestCase):
    def test_add_next_previous(self) -> None:
        queue = PlayQueue()
        self.assertEqual(queue.add(track(1)), 0)
        self.assertEqual(queue.add(track(2)), 1)
        self.assertEqual(queue.add(track(3)), 2)
        self.assertEqual(queue.next().track.id, "id2")
        self.assertEqual(queue.previous().track.id, "id1")
        self.assertEqual(queue.next().track.id, "id2")
        self.assertEqual(queue.next().track.id, "id3")
        self.assertIsNone(queue.next())
        self.assertEqual(len(queue), 0)

    def test_repeat_modes_and_skip(self) -> None:
        queue = PlayQueue()
        queue.add(track(1))
        queue.add(track(2))
        queue.repeat = RepeatMode.ONE
        self.assertEqual(queue.next().track.id, "id1")
        self.assertEqual(queue.skip().track.id, "id2")

        looping = PlayQueue()
        looping.add(track(1))
        looping.add(track(2))
        looping.repeat = RepeatMode.ALL
        self.assertEqual(looping.next().track.id, "id2")
        self.assertEqual(looping.next().track.id, "id1")

    def test_pause_resume_stop_remove(self) -> None:
        queue = PlayQueue()
        self.assertFalse(queue.pause())
        queue.add(track(1))
        queue.add(track(2))
        queue.add(track(3))
        self.assertTrue(queue.pause())
        self.assertFalse(queue.is_playing)
        self.assertTrue(queue.resume())
        removed = queue.remove(2)
        self.assertEqual(removed.track.id, "id3")
        queue.stop()
        self.assertEqual(len(queue), 0)

    def test_manager_per_chat(self) -> None:
        manager = QueueManager()
        manager.get(1).add(track(1))
        self.assertIn(1, manager)
        self.assertEqual(len(manager.get(2)), 0)
        manager.drop(1)
        self.assertNotIn(1, manager)


class ControlTests(unittest.TestCase):
    def test_keyboard_and_callback_round_trip(self) -> None:
        queue = PlayQueue()
        queue.add(track(1))
        rows = controls_keyboard(queue).rows()
        callbacks = [button.callback_data for row in rows for button in row]
        self.assertIn("mgn:pause", callbacks)
        self.assertIn("mgn:next", callbacks)
        for callback in callbacks:
            self.assertIsNotNone(parse_control_callback(callback))
        self.assertIsNone(parse_control_callback("other:pause"))
        self.assertIsNone(parse_control_callback(b"mgn:unknown"))
        self.assertEqual(parse_control_callback(b"mgn:next"), "next")

    def test_apply_control_messages(self) -> None:
        queue = PlayQueue()
        queue.add(track(1))
        queue.add(track(2))
        self.assertIn("مؤقت", apply_control(queue, "pause"))
        self.assertTrue(queue.paused)
        self.assertIn("Song 2", apply_control(queue, "next"))
        self.assertIn("الخلط", apply_control(queue, "shuffle"))
        self.assertTrue(queue.shuffle)
        apply_control(queue, "repeat")
        self.assertEqual(queue.repeat, RepeatMode.ALL)
        apply_control(queue, "stop")
        self.assertEqual(len(queue), 0)
        with self.assertRaises(ValueError):
            apply_control(queue, "explode")


class FetchPhotosTests(unittest.IsolatedAsyncioTestCase):
    async def test_photos_fetched_with_placeholders(self) -> None:
        from mgngram.music import fetch_photos

        class FakeClient:
            async def get_users(self, user_id):
                return SimpleNamespace(photo=None)

            async def get_chat(self, chat_id):
                return SimpleNamespace(photo=None, title="Group")

            async def download_media(self, file_id, in_memory=False):
                raise AssertionError("no file id expected")

        message = SimpleNamespace(
            from_user=SimpleNamespace(id=1, first_name="Mahmoud"),
            chat=SimpleNamespace(id=10),
        )
        user_img, chat_img, title = await fetch_photos(FakeClient(), message)
        self.assertEqual(title, "Group")
        self.assertEqual(user_img.size, (512, 512))
        self.assertEqual(chat_img.size, (512, 512))


if __name__ == "__main__":
    unittest.main()
