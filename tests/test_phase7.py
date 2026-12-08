"""Phase 7 tests: social download, stickers, extra cards, games."""

from __future__ import annotations

import io
import random
import tempfile
import unittest
from pathlib import Path

from mgngram import (
    Leaderboard,
    MemoryStorage,
    Question,
    QuizEngine,
    detect_platform,
    download_social,
    make_sticker,
    make_text_sticker,
    parse_quiz_callback,
    quiz_keyboard,
    render_quote_card,
    render_stats_card,
    render_welcome_card,
    roll_dice,
)


class PlatformTests(unittest.TestCase):
    def test_detect_platform(self) -> None:
        cases = {
            "https://www.tiktok.com/@user/video/123": "tiktok",
            "https://vm.tiktok.com/abc": "tiktok",
            "https://www.instagram.com/reel/abc/": "instagram",
            "https://x.com/user/status/1": "x",
            "https://twitter.com/user/status/1": "x",
            "https://youtu.be/abc": "youtube",
            "https://fb.watch/abc": "facebook",
            "https://www.reddit.com/r/x/comments/1": "reddit",
            "https://example.com/video": None,
            "not a url": None,
        }
        for url, expected in cases.items():
            self.assertEqual(detect_platform(url), expected, url)

    def test_download_with_fake_ydl(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            class FakeYDL:
                def __init__(self, options):
                    self.options = options

                def __enter__(self):
                    return self

                def __exit__(self, *args):
                    return False

                def extract_info(self, url, download=True):
                    path = Path(tmp) / "vid123.mp4"
                    path.write_bytes(b"fake")
                    return {
                        "id": "vid123", "ext": "mp4", "title": "عنوان",
                        "uploader": "user", "duration": 42,
                    }

                def prepare_filename(self, info):
                    return str(Path(tmp) / "vid123.mp4")

            result = download_social(
                "https://www.tiktok.com/@u/video/1", tmp, ydl_factory=FakeYDL
            )
            self.assertEqual(result.platform, "tiktok")
            self.assertEqual(result.title, "عنوان")
            self.assertEqual(result.duration, 42)
            self.assertTrue(result.path.exists())

    def test_unsupported_link_raises(self) -> None:
        with self.assertRaises(ValueError):
            download_social("https://example.com/x", "downloads")


def _image_size(buffer: io.BytesIO) -> tuple[int, int, str]:
    from PIL import Image

    buffer.seek(0)
    with Image.open(buffer) as image:
        return image.width, image.height, image.mode


class StickerTests(unittest.TestCase):
    def test_photo_sticker_is_512_square(self) -> None:
        from PIL import Image

        source = io.BytesIO()
        Image.new("RGB", (800, 400), (200, 40, 40)).save(source, "PNG")
        sticker = make_sticker(source.getvalue(), caption="أهلًا")
        self.assertEqual(_image_size(sticker), (512, 512, "RGBA"))

    def test_text_sticker(self) -> None:
        sticker = make_text_sticker("أهلًا بيك في MGNGRAM")
        self.assertEqual(_image_size(sticker)[:2], (512, 512))


class ExtraCardTests(unittest.TestCase):
    def test_welcome_stats_quote_render(self) -> None:
        welcome = render_welcome_card(user_name="محمود", chat_name="جروبنا")
        stats = render_stats_card(
            title="إحصائيات الجروب",
            stats=[("أعضاء", "1,250"), ("رسائل", "48K"), ("نشطين", "320")],
        )
        quote = render_quote_card(
            text="المكتبة اللي بتتبني على مهل بتفضل عايشة أطول",
            author="محمود",
        )
        for card in (welcome, stats, quote):
            self.assertEqual(_image_size(card)[:2], (1280, 720))


class GameTests(unittest.TestCase):
    def test_quiz_flow_and_leaderboard(self) -> None:
        storage = MemoryStorage()
        quiz = QuizEngine(
            leaderboard=Leaderboard(storage), rng=random.Random(1)
        )
        questions = [
            Question("س1", ("أ", "ب"), correct=0, points=10),
            Question("س2", ("أ", "ب"), correct=1, points=20),
        ]
        first = quiz.start(1, questions, shuffle=False)
        self.assertEqual(first.text, "س1")
        wrong = quiz.answer(1, 9, 1)
        self.assertFalse(wrong.correct)
        self.assertTrue(quiz.is_active(1))
        right = quiz.answer(1, 9, 0)
        self.assertTrue(right.correct)
        self.assertEqual(right.points, 10)
        final = quiz.answer(1, 9, 1)
        self.assertTrue(final.finished)
        self.assertEqual(final.score, 30)
        self.assertEqual(quiz.leaderboard.get(9), 30)
        # Points persist through storage.
        self.assertEqual(Leaderboard(storage).get(9), 30)
        self.assertEqual(quiz.leaderboard.top(1), [("9", 30)])

    def test_quiz_keyboard_callbacks(self) -> None:
        question = Question("س", ("أ", "ب", "ج"), correct=2)
        markup = quiz_keyboard(question).build()
        callbacks = [
            button.callback_data
            for row in markup.inline_keyboard
            for button in row
        ]
        self.assertEqual([parse_quiz_callback(c) for c in callbacks], [0, 1, 2])
        self.assertIsNone(parse_quiz_callback("other"))
        self.assertIsNone(parse_quiz_callback(None))

    def test_roll_dice_range(self) -> None:
        rng = random.Random(7)
        values = {roll_dice(rng) for _ in range(200)}
        self.assertTrue(values <= {1, 2, 3, 4, 5, 6})
        self.assertGreater(len(values), 3)


if __name__ == "__main__":
    unittest.main()
