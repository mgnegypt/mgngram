"""Phase 1 tests: surface check, rate limits, errors, caches.

No network: the update check is fed a fake release payload, and the
surface check runs against the installed Kurigram plus fake resolvers.
"""

from __future__ import annotations

import unittest
from types import SimpleNamespace

from mgngram import (
    RateLimiter,
    SpamGuard,
    TTLCache,
    UserCache,
    check_api_surface,
    check_for_upstream_update,
    explain_error,
    friendly_errors,
    protect,
)
from mgngram.surface import SymbolSpec


class FakeClock:
    def __init__(self) -> None:
        self.now = 1000.0

    def __call__(self) -> float:
        return self.now

    def advance(self, seconds: float) -> None:
        self.now += seconds


class SurfaceTests(unittest.TestCase):
    def test_installed_kurigram_surface_is_complete(self) -> None:
        report = check_api_surface()
        self.assertTrue(report.ok, [r.spec.path for r in report.problems])
        self.assertIn(
            "pyrogram.Client.get_profile_photos", report.removed_covered
        )

    def test_missing_and_changed_symbols_are_reported(self) -> None:
        def resolver(path: str):
            if path == "pyrogram.Client.gone":
                raise AttributeError("gone")

            def changed(other_param):
                return None

            return changed

        specs = (
            SymbolSpec("pyrogram.Client.gone"),
            SymbolSpec("pyrogram.Client.changed", ("user_ids",)),
        )
        report = check_api_surface(specs, resolver=resolver)
        self.assertFalse(report.ok)
        statuses = {r.spec.path: r.status for r in report.results}
        self.assertEqual(statuses["pyrogram.Client.gone"], "missing")
        self.assertEqual(
            statuses["pyrogram.Client.changed"], "signature_changed"
        )

    def test_update_check_detects_newer_release(self) -> None:
        info = check_for_upstream_update(
            fetch=lambda: {
                "tag_name": "v2.3.0",
                "html_url": "https://example.invalid/release",
            }
        )
        self.assertTrue(info.update_available)
        self.assertEqual(info.latest_tag, "v2.3.0")

    def test_update_check_quiet_when_current(self) -> None:
        info = check_for_upstream_update(fetch=lambda: {"tag_name": "v2.2.28"})
        self.assertFalse(info.update_available)


class RateLimiterTests(unittest.TestCase):
    def test_sliding_window(self) -> None:
        clock = FakeClock()
        limiter = RateLimiter(2, 10, clock=clock)
        self.assertTrue(limiter.allow("u1"))
        self.assertTrue(limiter.allow("u1"))
        self.assertFalse(limiter.allow("u1"))
        self.assertGreater(limiter.retry_after("u1"), 0)
        self.assertTrue(limiter.allow("u2"))
        clock.advance(11)
        self.assertTrue(limiter.allow("u1"))
        self.assertEqual(limiter.retry_after("u1"), 0.0)

    def test_spam_guard_scopes(self) -> None:
        clock = FakeClock()
        guard = SpamGuard(
            user_limit=2,
            user_window=60,
            chat_limit=100,
            duplicate_limit=2,
            duplicate_window=60,
            clock=clock,
        )
        self.assertTrue(guard.check(1, 10, "hello").allowed)
        self.assertTrue(guard.check(1, 10, "hello").allowed)
        duplicate = guard.check(1, 10, "hello")
        self.assertFalse(duplicate.allowed)
        self.assertEqual(duplicate.scope, "duplicate")

        guard2 = SpamGuard(user_limit=1, user_window=60, clock=clock)
        self.assertTrue(guard2.check(5, 10, "a").allowed)
        blocked = guard2.check(5, 10, "b")
        self.assertFalse(blocked.allowed)
        self.assertEqual(blocked.scope, "user")


class FakeMessage:
    def __init__(self, user_id=1, chat_id=10, text="hi") -> None:
        self.from_user = SimpleNamespace(id=user_id)
        self.chat = SimpleNamespace(id=chat_id)
        self.text = text
        self.caption = None
        self.replies: list[str] = []

    async def reply(self, text, **kwargs):
        self.replies.append(text)
        return self


class ProtectTests(unittest.IsolatedAsyncioTestCase):
    async def test_blocked_update_never_reaches_handler(self) -> None:
        guard = SpamGuard(user_limit=1, user_window=60)
        calls = []

        @protect(guard)
        async def handler(client, message):
            calls.append(message.text)
            return "handled"

        first = FakeMessage(text="one")
        second = FakeMessage(text="two")
        self.assertEqual(await handler(None, first), "handled")
        self.assertIsNone(await handler(None, second))
        self.assertEqual(calls, ["one"])
        self.assertEqual(len(second.replies), 1)


class PeerIdInvalid(Exception):
    pass


class FloodWait(Exception):
    def __init__(self, seconds):
        super().__init__(f"FLOOD_WAIT_{seconds}")
        self.seconds = seconds


class ErrorTests(unittest.TestCase):
    def test_arabic_and_english(self) -> None:
        arabic = explain_error(PeerIdInvalid("PEER_ID_INVALID"))
        self.assertEqual(arabic.code, "PeerIdInvalid")
        self.assertIn("مش معروف", arabic.message)
        self.assertEqual(arabic.original, "PEER_ID_INVALID")
        english = explain_error(PeerIdInvalid("x"), lang="en")
        self.assertIn("Unknown peer", english.message)

    def test_wait_seconds_and_unknown(self) -> None:
        explained = explain_error(FloodWait(42))
        self.assertEqual(explained.wait_seconds, 42.0)
        unknown = explain_error(ValueError("boom"))
        self.assertEqual(unknown.original, "boom")
        self.assertIsNone(unknown.wait_seconds)


class FriendlyErrorTests(unittest.IsolatedAsyncioTestCase):
    async def test_handler_failure_replies_in_arabic(self) -> None:
        @friendly_errors()
        async def handler(client, message):
            raise PeerIdInvalid("PEER_ID_INVALID")

        message = FakeMessage()
        self.assertIsNone(await handler(None, message))
        self.assertEqual(len(message.replies), 1)
        self.assertIn("مش معروف", message.replies[0])


class CacheTests(unittest.TestCase):
    def test_ttl_and_lru(self) -> None:
        clock = FakeClock()
        cache: TTLCache[str, int] = TTLCache(ttl=10, maxsize=2, clock=clock)
        cache.set("a", 1)
        cache.set("b", 2)
        self.assertEqual(cache.get("a"), 1)
        cache.set("c", 3)  # evicts b, the least recently used
        self.assertIsNone(cache.get("b"))
        clock.advance(11)
        self.assertIsNone(cache.get("a"))
        self.assertEqual(len(cache), 0)


class CountingClient:
    def __init__(self) -> None:
        self.calls = 0

    async def get_users(self, user_id):
        self.calls += 1
        photo = SimpleNamespace(big_file_id="big", small_file_id="small")
        return SimpleNamespace(id=user_id, photo=photo)


class UserCacheTests(unittest.IsolatedAsyncioTestCase):
    async def test_user_and_photo_cached(self) -> None:
        client = CountingClient()
        cache = UserCache(client, ttl=60)
        await cache.get_user(7)
        await cache.get_user(7)
        self.assertEqual(client.calls, 1)
        self.assertEqual(await cache.get_photo_file_id(7), "big")
        self.assertEqual(await cache.get_photo_file_id(7), "big")
        # One extra upstream call for the first photo lookup only.
        self.assertEqual(client.calls, 2)
        cache.invalidate(7)
        await cache.get_user(7)
        self.assertEqual(client.calls, 3)
        self.assertGreater(cache.stats["user_hits"], 0)


if __name__ == "__main__":
    unittest.main()
