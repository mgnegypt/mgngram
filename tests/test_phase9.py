"""Phase 9 tests: ops and deploy bundle."""

from __future__ import annotations

import asyncio
import tempfile
import unittest
from pathlib import Path

from mgngram import (
    ErrorAlerter,
    HealthServer,
    MemoryStorage,
    Scheduler,
    SQLiteStorage,
    StatsTracker,
    backup_to_file,
    export_storage,
    import_storage,
    restore_from_file,
    scaffold,
)
from mgngram.cli import main as cli_main


class FakeClock:
    def __init__(self, start=1_700_000_000.0) -> None:
        self.now = start

    def __call__(self) -> float:
        return self.now


class SchedulerTests(unittest.IsolatedAsyncioTestCase):
    async def test_interval_once_and_failure_isolation(self) -> None:
        clock = FakeClock()
        scheduler = Scheduler(clock=clock)
        calls = []

        async def tick():
            calls.append("tick")

        async def boom():
            raise RuntimeError("job failed")

        scheduler.every("tick", 60, tick)
        scheduler.once("once", 30, tick)
        scheduler.every("boom", 60, boom)
        self.assertEqual(await scheduler.run_due(), [])
        clock.now += 31
        self.assertEqual(await scheduler.run_due(), ["once"])
        clock.now += 31
        with self.assertLogs("mgngram.ops", level="ERROR"):
            ran = await scheduler.run_due()
        self.assertEqual(sorted(ran), ["boom", "tick"])
        self.assertEqual(calls, ["tick", "tick"])
        self.assertNotIn("once", scheduler.jobs())

    async def test_daily_schedules_future(self) -> None:
        clock = FakeClock()
        scheduler = Scheduler(clock=clock)

        async def job():
            return None

        scheduler.daily("daily", 9, 0, job)
        self.assertEqual(await scheduler.run_due(), [])


class StatsTests(unittest.TestCase):
    def test_record_summary_persist(self) -> None:
        storage = MemoryStorage()
        stats = StatsTracker(storage)
        stats.record(9, 1, day="2026-12-08")
        stats.record(9, 2, day="2026-12-08")
        stats.record(10, 2, day="2026-12-08")
        summary = StatsTracker(storage).summary()
        self.assertEqual(summary["users"], 2)
        self.assertEqual(summary["chats"], 2)
        self.assertEqual(summary["daily"]["2026-12-08"], 3)


class FakeClient:
    def __init__(self) -> None:
        self.sent = []

    async def send_message(self, chat_id, text, **kwargs):
        self.sent.append((chat_id, text))


class AlerterTests(unittest.IsolatedAsyncioTestCase):
    async def test_alert_throttle(self) -> None:
        clock = FakeClock()
        client = FakeClient()
        alerter = ErrorAlerter(client, 123, throttle=300, clock=clock)
        self.assertTrue(await alerter.alert(ValueError("boom"), "start"))
        self.assertFalse(await alerter.alert(ValueError("boom"), "start"))
        clock.now += 301
        self.assertTrue(await alerter.alert(ValueError("boom"), "start"))
        self.assertEqual(len(client.sent), 2)
        self.assertIn("ValueError", client.sent[0][1])


class BackupTests(unittest.TestCase):
    def test_round_trip_sqlite(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            source = SQLiteStorage(Path(tmp) / "a.db")
            source.set("group_settings", "1", {"anti_link": True})
            source.set("xp:1", "9", 120)
            source.set("fedban", "7", "spam")
            payload = export_storage(source)
            self.assertEqual(payload["format"], "mgngram-backup")
            target = SQLiteStorage(Path(tmp) / "b.db")
            count = import_storage(target, payload)
            self.assertEqual(count, 3)
            self.assertEqual(target.get("xp:1", "9"), 120)
            backup_file = backup_to_file(source, Path(tmp) / "backup.json")
            third = SQLiteStorage(Path(tmp) / "c.db")
            self.assertEqual(restore_from_file(third, backup_file), 3)
            source.close()
            target.close()
            third.close()

    def test_cli_backup_restore(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            db = Path(tmp) / "mgngram.db"
            storage = SQLiteStorage(db)
            storage.set("users", "9", {"language": "ar"})
            storage.close()
            out = Path(tmp) / "backup.json"
            self.assertEqual(
                cli_main(["backup", "--db", str(db), "--out", str(out)]), 0
            )
            restored_db = Path(tmp) / "restored.db"
            self.assertEqual(
                cli_main(
                    ["restore", "--db", str(restored_db), "--in", str(out)]
                ),
                0,
            )
            restored = SQLiteStorage(restored_db)
            self.assertEqual(restored.get("users", "9"), {"language": "ar"})
            restored.close()


class HealthTests(unittest.IsolatedAsyncioTestCase):
    async def test_health_endpoint(self) -> None:
        stats = StatsTracker(MemoryStorage())
        stats.record(9, 1)
        health = HealthServer(stats=stats)
        payload = health.health_payload()
        self.assertEqual(payload["status"], "ok")
        self.assertEqual(payload["stats"]["users"], 1)
        await health.start(host="127.0.0.1", port=0)
        port = health._server.sockets[0].getsockname()[1]
        reader, writer = await asyncio.open_connection("127.0.0.1", port)
        writer.write(b"GET /health HTTP/1.1\r\nHost: x\r\n\r\n")
        await writer.drain()
        response = await asyncio.wait_for(reader.read(4096), timeout=5)
        writer.close()
        await health.stop()
        self.assertIn(b"200 OK", response)
        self.assertIn(b'"status": "ok"', response)


class ScaffoldDeployTests(unittest.TestCase):
    def test_deploy_files_in_scaffold(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = scaffold("basic-bot", "my-bot", Path(tmp) / "proj")
            self.assertTrue((root / "Dockerfile").exists())
            self.assertTrue((root / "docker-compose.yml").exists())
            service = (root / "my-bot.service").read_text(encoding="utf-8")
            self.assertIn("ExecStart", service)
            dockerfile = (root / "Dockerfile").read_text(encoding="utf-8")
            self.assertIn("python:3.13-slim", dockerfile)


if __name__ == "__main__":
    unittest.main()
