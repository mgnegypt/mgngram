"""Phase 4 tests: storage backends, persistence, i18n, broadcast."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

from mgngram import (
    GroupManager,
    GroupSettings,
    LanguageStore,
    MemoryStorage,
    PostgresStorage,
    RedisStorage,
    SettingsStore,
    SQLiteStorage,
    Translator,
    broadcast,
    commands_for,
    detect_language,
)


class StorageTests(unittest.TestCase):
    def test_memory_round_trip(self) -> None:
        storage = MemoryStorage()
        storage.set("users", "1", {"language": "ar"})
        self.assertEqual(storage.get("users", "1"), {"language": "ar"})
        self.assertEqual(storage.keys("users"), ["1"])
        self.assertTrue(storage.delete("users", "1"))
        self.assertIsNone(storage.get("users", "1"))

    def test_sqlite_survives_reopen(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "test.db"
            first = SQLiteStorage(path)
            first.set("chats", "-100", {"anti_link": True, "name": "جروب"})
            first.close()
            second = SQLiteStorage(path)
            self.assertEqual(
                second.get("chats", "-100"), {"anti_link": True, "name": "جروب"}
            )
            second.set("chats", "-100", {"anti_link": False})
            self.assertFalse(second.get("chats", "-100")["anti_link"])
            second.clear("chats")
            self.assertEqual(second.keys("chats"), [])
            second.close()

    def test_settings_store_merges(self) -> None:
        store = SettingsStore(MemoryStorage())
        store.set_user(7, {"language": "ar"})
        merged = store.set_user(7, {"premium": True})
        self.assertEqual(merged, {"language": "ar", "premium": True})
        self.assertEqual(store.user_ids(), ["7"])


class FakeRedis:
    def __init__(self) -> None:
        self.data = {}

    def get(self, key):
        return self.data.get(key)

    def set(self, key, value):
        self.data[key] = value

    def delete(self, key):
        return 1 if self.data.pop(key, None) is not None else 0

    def scan_iter(self, match):
        prefix = match[:-1]
        return [key for key in self.data if key.startswith(prefix)]


class RedisTests(unittest.TestCase):
    def test_redis_backend_with_fake_client(self) -> None:
        storage = RedisStorage(client=FakeRedis())
        storage.set("users", "1", {"x": 1})
        storage.set("users", "2", {"x": 2})
        self.assertEqual(storage.get("users", "1"), {"x": 1})
        self.assertEqual(storage.keys("users"), ["1", "2"])
        storage.clear("users")
        self.assertEqual(storage.keys("users"), [])


class FakeCursor:
    def __init__(self, conn) -> None:
        self.conn = conn
        self._rows = []
        self.rowcount = 0

    def __enter__(self):
        return self

    def __exit__(self, *args):
        return False

    def execute(self, sql, params=None):
        self.conn.statements.append((sql.strip().split()[0], params))
        if sql.strip().startswith("INSERT"):
            namespace, key, value = params
            self.conn.data[(namespace, key)] = value
            self.rowcount = 1
        elif "SELECT value" in sql:
            value = self.conn.data.get(params)
            self._rows = [(value,)] if value is not None else []
        elif "SELECT key" in sql:
            self._rows = [
                (key,) for (ns, key) in sorted(self.conn.data) if ns == params[0]
            ]
        elif sql.strip().startswith("DELETE") and len(params or ()) == 2:
            self.rowcount = 1 if self.conn.data.pop(params, None) is not None else 0

    def fetchone(self):
        return self._rows[0] if self._rows else None

    def fetchall(self):
        return self._rows


class FakePostgres:
    def __init__(self) -> None:
        self.data = {}
        self.statements = []

    def cursor(self):
        return FakeCursor(self)

    def close(self):
        pass


class PostgresTests(unittest.TestCase):
    def test_postgres_backend_with_fake_connection(self) -> None:
        storage = PostgresStorage(connection=FakePostgres())
        storage.set("chats", "5", {"rules": "x"})
        self.assertEqual(storage.get("chats", "5"), {"rules": "x"})
        self.assertEqual(storage.keys("chats"), ["5"])
        self.assertTrue(storage.delete("chats", "5"))


class GroupPersistenceTests(unittest.TestCase):
    def test_settings_and_warns_survive_restart(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "groups.db"
            storage = SQLiteStorage(path)
            manager = GroupManager(
                defaults=GroupSettings(warn_limit=3), storage=storage
            )
            manager.settings(1).anti_link = True
            manager.settings(1).welcome_text = "أهلًا {name}"
            manager.save_settings(1)
            manager.add_filter(1, "سلام", "وعليكم")
            manager.set_note(1, "قوانين", "ممنوع")
            manager.add_warn(1, 9, "link")
            manager.add_warn(1, 9, "link")
            storage.close()

            reopened = GroupManager(storage=SQLiteStorage(path))
            settings = reopened.settings(1)
            self.assertTrue(settings.anti_link)
            self.assertEqual(settings.welcome_text, "أهلًا {name}")
            self.assertEqual(reopened.match_filter(1, "سلام"), "وعليكم")
            self.assertEqual(reopened.get_note(1, "قوانين"), "ممنوع")
            self.assertEqual(reopened.warn_count(1, 9), 2)
            result = reopened.add_warn(1, 9, "link")
            self.assertEqual(result.action, "mute")


class I18nTests(unittest.TestCase):
    def test_arabic_english_and_fallback(self) -> None:
        translator = Translator()
        self.assertIn("أهلًا", translator.t("welcome", "ar", name="محمود", chat="ج"))
        self.assertIn("Welcome", translator.t("welcome", "en", name="M", chat="G"))
        self.assertEqual(translator.t("missing_key", "en"), "missing_key")
        translator.register("en", {"custom": "Hi {name}"})
        self.assertEqual(translator.t("custom", "en", name="M"), "Hi M")
        # Missing format value returns the template, never crashes.
        self.assertIn("{name}", translator.t("welcome", "en"))

    def test_command_aliases(self) -> None:
        self.assertIn("تحذير", commands_for("warn"))
        self.assertIn("شغل", commands_for("play"))
        self.assertEqual(commands_for("unknown"), ["unknown"])

    def test_language_store_and_detection(self) -> None:
        store = LanguageStore(MemoryStorage())
        user = SimpleNamespace(id=7, language_code="en-US")
        self.assertEqual(store.user_language(user), "en")
        store.set_user_language(7, "ar")
        self.assertEqual(store.user_language(user), "ar")
        self.assertEqual(detect_language(SimpleNamespace(language_code="ar-EG")), "ar")
        self.assertEqual(detect_language(SimpleNamespace(language_code="fr")), "ar")
        store.set_chat_language(1, "en")
        self.assertEqual(store.chat_language(1), "en")


class UserIsBlocked(Exception):
    pass


class FloodWait(Exception):
    def __init__(self, seconds):
        super().__init__(f"FLOOD_WAIT_{seconds}")
        self.seconds = seconds


class BroadcastTests(unittest.IsolatedAsyncioTestCase):
    async def test_report_counts_and_dedupes(self) -> None:
        sent = []

        class FakeClient:
            async def send_message(self, chat_id, text, **kwargs):
                if chat_id == 2:
                    raise UserIsBlocked("blocked")
                if chat_id == 3:
                    raise RuntimeError("boom")
                sent.append(chat_id)

        sleeps = []

        async def fake_sleep(seconds):
            sleeps.append(seconds)

        report = await broadcast(
            FakeClient(), [1, 2, 3, 4, 4], "hello", rate_per_second=10, sleep=fake_sleep
        )
        self.assertEqual((report.total, report.sent, report.blocked, report.failed), (4, 2, 1, 1))
        self.assertEqual(sent, [1, 4])
        self.assertEqual(len(report.errors), 2)

    async def test_flood_wait_is_waited_out(self) -> None:
        attempts = {"count": 0}

        class FakeClient:
            async def send_message(self, chat_id, text, **kwargs):
                attempts["count"] += 1
                if attempts["count"] == 1:
                    raise FloodWait(5)

        slept = []

        async def fake_sleep(seconds):
            slept.append(seconds)

        report = await broadcast(FakeClient(), [1], "hi", sleep=fake_sleep)
        self.assertEqual(report.sent, 1)
        self.assertIn(5.0, slept)


if __name__ == "__main__":
    unittest.main()
