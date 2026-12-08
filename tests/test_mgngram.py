"""Foundation tests: no network, no Telegram account needed."""

from __future__ import annotations

import unittest
from types import SimpleNamespace

import mgngram
from mgngram import Keyboard, call_with_flood_wait, check_upstream, flood_wait_seconds
from mgngram.compat import download_profile_photo, get_profile_photo_file_id


class UpstreamTests(unittest.TestCase):
    def test_pin_is_recorded(self) -> None:
        info = check_upstream()
        self.assertEqual(info["pinned_version"], "2.2.28")
        self.assertEqual(info["pinned_tag"], "v2.2.28")
        self.assertEqual(len(info["pinned_commit"]), 40)

    def test_version(self) -> None:
        self.assertEqual(mgngram.__version__, "0.4.0")


class KeyboardTests(unittest.TestCase):
    def test_rows_and_validation(self) -> None:
        keyboard = (
            Keyboard()
            .button("Play", callback_data="play")
            .button("Stop", callback_data="stop")
            .row()
            .button("Channel", url="https://t.me/example")
        )
        rows = keyboard.rows()
        self.assertEqual([len(row) for row in rows], [2, 1])
        self.assertEqual(rows[0][0].callback_data, "play")

    def test_button_needs_exactly_one_action(self) -> None:
        with self.assertRaises(ValueError):
            Keyboard().button("Nothing")
        with self.assertRaises(ValueError):
            Keyboard().button("Both", callback_data="x", url="https://t.me/example")

    def test_callback_data_limit(self) -> None:
        with self.assertRaises(ValueError):
            Keyboard().button("Long", callback_data="x" * 65)

    def test_build_markup(self) -> None:
        markup = Keyboard().button("Play", callback_data="play").build()
        button = markup.inline_keyboard[0][0]
        self.assertEqual(button.text, "Play")
        self.assertEqual(button.callback_data, "play")


class FakeClient:
    def __init__(self, user) -> None:
        self._user = user
        self.downloaded: list[str] = []

    async def get_users(self, user_id):
        return self._user

    async def download_media(self, file_id, file_name=None):
        self.downloaded.append(file_id)
        return file_name or f"downloads/{file_id}.jpg"


class CompatTests(unittest.IsolatedAsyncioTestCase):
    async def test_profile_photo_from_user_object(self) -> None:
        photo = SimpleNamespace(big_file_id="big-id", small_file_id="small-id")
        client = FakeClient(SimpleNamespace(photo=photo))
        self.assertEqual(await get_profile_photo_file_id(client, 42), "big-id")
        self.assertEqual(
            await get_profile_photo_file_id(client, 42, big=False), "small-id"
        )
        path = await download_profile_photo(client, 42)
        self.assertEqual(path, "downloads/big-id.jpg")

    async def test_no_photo_returns_none(self) -> None:
        client = FakeClient(SimpleNamespace(photo=None))
        self.assertIsNone(await get_profile_photo_file_id(client, 42))
        self.assertIsNone(await download_profile_photo(client, 42))
        self.assertEqual(client.downloaded, [])


class FloodWait(Exception):
    def __init__(self, seconds: float) -> None:
        super().__init__(f"FLOOD_WAIT_{seconds}")
        self.seconds = seconds


class RetryTests(unittest.IsolatedAsyncioTestCase):
    async def test_waits_then_succeeds(self) -> None:
        attempts = 0
        slept: list[float] = []

        async def factory():
            nonlocal attempts
            attempts += 1
            if attempts < 3:
                raise FloodWait(2)
            return "done"

        async def fake_sleep(seconds: float) -> None:
            slept.append(seconds)

        result = await call_with_flood_wait(factory, sleep=fake_sleep)
        self.assertEqual(result, "done")
        self.assertEqual(slept, [2.0, 2.0])

    async def test_long_wait_is_reraised(self) -> None:
        async def factory():
            raise FloodWait(3600)

        with self.assertRaises(FloodWait):
            await call_with_flood_wait(factory, max_wait=60)

    def test_seconds_attribute_variants(self) -> None:
        self.assertEqual(flood_wait_seconds(FloodWait(5)), 5.0)
        legacy = FloodWait(0)
        del legacy.seconds
        legacy.value = 7
        self.assertEqual(flood_wait_seconds(legacy), 7.0)
        self.assertIsNone(flood_wait_seconds(ValueError("nope")))


if __name__ == "__main__":
    unittest.main()
