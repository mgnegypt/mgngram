"""Operations: scheduler, stats, admin error alerts, health, multi-bot.

MTProto bots do not use Bot API webhooks, so instead of a fake
webhook mode this module provides a real health endpoint for
deployment platforms, plus the operational pieces a running bot
needs: scheduled jobs, usage stats, error alerts to the admin, and
running several bots in one process.
"""

from __future__ import annotations

import asyncio
import json
import logging
import time
import traceback
from collections.abc import Awaitable, Callable
from dataclasses import dataclass, field
from datetime import datetime, timedelta
from typing import Any

log = logging.getLogger(__name__)

JobFunc = Callable[[], Awaitable[None]]


@dataclass
class _Job:
    name: str
    func: JobFunc
    interval: float | None = None
    daily_at: tuple[int, int] | None = None
    next_run: float = 0.0
    runs: int = 0
    errors: int = 0


class Scheduler:
    """In-process job scheduler: interval, daily and one-shot jobs.

    ``run_due`` is the testable core; ``run`` loops it forever.
    Job failures are logged and counted, never kill the scheduler.
    """

    def __init__(self, *, clock: Callable[[], float] = time.time) -> None:
        self._clock = clock
        self._jobs: dict[str, _Job] = {}

    def every(self, name: str, seconds: float, func: JobFunc) -> None:
        if seconds <= 0:
            raise ValueError("interval must be > 0")
        self._jobs[name] = _Job(
            name=name, func=func, interval=seconds, next_run=self._clock() + seconds
        )

    def daily(self, name: str, hour: int, minute: int, func: JobFunc) -> None:
        if not (0 <= hour <= 23 and 0 <= minute <= 59):
            raise ValueError("hour must be 0-23 and minute 0-59")
        job = _Job(name=name, func=func, daily_at=(hour, minute))
        job.next_run = self._next_daily(hour, minute)
        self._jobs[name] = job

    def once(self, name: str, delay_seconds: float, func: JobFunc) -> None:
        self._jobs[name] = _Job(
            name=name, func=func, next_run=self._clock() + max(delay_seconds, 0)
        )

    def _next_daily(self, hour: int, minute: int) -> float:
        now = datetime.fromtimestamp(self._clock())
        target = now.replace(hour=hour, minute=minute, second=0, microsecond=0)
        if target <= now:
            target += timedelta(days=1)
        return target.timestamp()

    def remove(self, name: str) -> bool:
        return self._jobs.pop(name, None) is not None

    def jobs(self) -> list[str]:
        return sorted(self._jobs)

    async def run_due(self) -> list[str]:
        now = self._clock()
        ran = []
        for job in list(self._jobs.values()):
            if now < job.next_run:
                continue
            try:
                await job.func()
                job.runs += 1
            except Exception:
                job.errors += 1
                log.exception("scheduled job %s failed", job.name)
            ran.append(job.name)
            if job.interval is not None:
                job.next_run = now + job.interval
            elif job.daily_at is not None:
                job.next_run = self._next_daily(*job.daily_at)
            else:
                self._jobs.pop(job.name, None)
        return ran

    async def run(self, *, tick: float = 1.0, sleep=asyncio.sleep) -> None:
        while True:
            await self.run_due()
            await sleep(tick)


class StatsTracker:
    """Users/chats seen and daily activity, persistent via storage."""

    def __init__(self, storage: Any = None) -> None:
        self._storage = storage
        self._users: set[str] = set()
        self._chats: set[str] = set()
        self._daily: dict[str, int] = {}
        if storage is not None:
            self._users = set(storage.get("stats", "users", []) or [])
            self._chats = set(storage.get("stats", "chats", []) or [])
            self._daily = dict(storage.get("stats", "daily", {}) or {})

    def _save(self) -> None:
        if self._storage is None:
            return
        self._storage.set("stats", "users", sorted(self._users))
        self._storage.set("stats", "chats", sorted(self._chats))
        self._storage.set("stats", "daily", self._daily)

    def record(self, user_id: Any = None, chat_id: Any = None, *, day: str | None = None) -> None:
        if user_id is not None:
            self._users.add(str(user_id))
        if chat_id is not None:
            self._chats.add(str(chat_id))
        day = day or datetime.now().strftime("%Y-%m-%d")
        self._daily[day] = self._daily.get(day, 0) + 1
        self._save()

    def summary(self) -> dict[str, Any]:
        today = datetime.now().strftime("%Y-%m-%d")
        return {
            "users": len(self._users),
            "chats": len(self._chats),
            "today": self._daily.get(today, 0),
            "daily": dict(sorted(self._daily.items())),
        }


class ErrorAlerter:
    """Send handler errors to the admin chat, throttled per error type."""

    def __init__(
        self,
        client: Any,
        admin_chat_id: Any,
        *,
        throttle: float = 300.0,
        clock: Callable[[], float] = time.monotonic,
    ) -> None:
        self._client = client
        self._admin_chat_id = admin_chat_id
        self._throttle = throttle
        self._clock = clock
        self._last_sent: dict[str, float] = {}

    def format_alert(self, error: BaseException, context: str = "") -> str:
        lines = [f"خطأ في البوت: {type(error).__name__}: {error}"]
        if context:
            lines.append(f"السياق: {context}")
        tail = traceback.format_exception(type(error), error, error.__traceback__)
        lines.append("".join(tail)[-1500:])
        return "\n".join(lines)

    async def alert(self, error: BaseException, context: str = "") -> bool:
        key = f"{type(error).__name__}:{context}"
        now = self._clock()
        if now - self._last_sent.get(key, -self._throttle) < self._throttle:
            return False
        self._last_sent[key] = now
        try:
            await self._client.send_message(
                self._admin_chat_id, self.format_alert(error, context)
            )
            return True
        except Exception:
            log.exception("error alert send failed")
            return False

    def middleware(self, *, context: str = ""):
        """Middleware form: alert, then re-raise for ErrorMiddleware."""
        alerter = self

        async def _middleware(handler, client, message):
            try:
                return await handler(client, message)
            except Exception as error:
                await alerter.alert(error, context or type(message).__name__)
                raise

        return _middleware


@dataclass
class HealthServer:
    """Minimal HTTP health endpoint for deployment platforms.

    ``GET /health`` returns JSON with status, uptime and optional
    stats. Built on asyncio streams, no extra dependencies.
    """

    stats: StatsTracker | None = None
    started_at: float = field(default_factory=time.time)
    _server: Any = None

    def health_payload(self) -> dict[str, Any]:
        payload: dict[str, Any] = {
            "status": "ok",
            "uptime_seconds": int(time.time() - self.started_at),
        }
        if self.stats is not None:
            payload["stats"] = self.stats.summary()
        return payload

    async def _handle(self, reader, writer) -> None:
        try:
            request = await asyncio.wait_for(reader.read(4096), timeout=5)
            path = request.split(b" ")[1].decode(errors="ignore") if b" " in request else "/"
            if path.startswith("/health"):
                body = json.dumps(self.health_payload()).encode()
                status = b"200 OK"
            else:
                body = b'{"status": "not found"}'
                status = b"404 Not Found"
            writer.write(
                b"HTTP/1.1 " + status + b"\r\nContent-Type: application/json\r\n"
                b"Content-Length: " + str(len(body)).encode() + b"\r\n\r\n" + body
            )
            await writer.drain()
        except Exception:
            log.exception("health request failed")
        finally:
            writer.close()

    async def start(self, host: str = "0.0.0.0", port: int = 8080) -> None:
        self._server = await asyncio.start_server(self._handle, host, port)

    async def stop(self) -> None:
        if self._server is not None:
            self._server.close()
            await self._server.wait_closed()
            self._server = None


async def run_bots(clients: list[Any]) -> None:
    """Start several bots in one process and idle until interrupted."""
    from pyrogram import idle

    started = []
    try:
        for client in clients:
            await client.start()
            started.append(client)
        await idle()
    finally:
        for client in reversed(started):
            await client.stop()
