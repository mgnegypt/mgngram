"""Per-user and per-chat rate limiting with spam protection.

A sliding-window limiter keyed by anything hashable (user id, chat id),
a ``SpamGuard`` combining user/chat limits with repeated-message
detection, and a ``protect`` decorator that drops or answers handlers
when a limit trips - so a flood never reaches bot logic or Telegram.
"""

from __future__ import annotations

import functools
import hashlib
import threading
import time
from collections import defaultdict, deque
from collections.abc import Callable, Hashable
from dataclasses import dataclass
from typing import Any


class RateLimiter:
    """Allow at most ``limit`` events per ``window`` seconds per key."""

    def __init__(
        self,
        limit: int,
        window: float,
        *,
        clock: Callable[[], float] = time.monotonic,
    ) -> None:
        if limit < 1 or window <= 0:
            raise ValueError("limit must be >= 1 and window must be > 0")
        self.limit = limit
        self.window = window
        self._clock = clock
        self._events: dict[Hashable, deque[float]] = defaultdict(deque)
        self._lock = threading.Lock()

    def _prune(self, key: Hashable, now: float) -> deque[float]:
        events = self._events[key]
        cutoff = now - self.window
        while events and events[0] <= cutoff:
            events.popleft()
        return events

    def allow(self, key: Hashable) -> bool:
        """Record an event for ``key`` if within the limit."""
        with self._lock:
            now = self._clock()
            events = self._prune(key, now)
            if len(events) >= self.limit:
                return False
            events.append(now)
            return True

    def retry_after(self, key: Hashable) -> float:
        """Seconds until ``key`` may act again; 0 if it may act now."""
        with self._lock:
            now = self._clock()
            events = self._prune(key, now)
            if len(events) < self.limit:
                return 0.0
            return max(0.0, events[0] + self.window - now)

    def reset(self, key: Hashable | None = None) -> None:
        with self._lock:
            if key is None:
                self._events.clear()
            else:
                self._events.pop(key, None)


@dataclass(frozen=True)
class GuardDecision:
    allowed: bool
    scope: str = ""  # "user", "chat", or "duplicate" when blocked
    retry_after: float = 0.0


class SpamGuard:
    """User + chat limits plus repeated-message detection."""

    def __init__(
        self,
        *,
        user_limit: int = 20,
        user_window: float = 60.0,
        chat_limit: int = 60,
        chat_window: float = 60.0,
        duplicate_limit: int = 3,
        duplicate_window: float = 60.0,
        clock: Callable[[], float] = time.monotonic,
    ) -> None:
        self._users = RateLimiter(user_limit, user_window, clock=clock)
        self._chats = RateLimiter(chat_limit, chat_window, clock=clock)
        self._duplicates = RateLimiter(duplicate_limit, duplicate_window, clock=clock)

    def check(
        self,
        user_id: Hashable,
        chat_id: Hashable | None = None,
        text: str | None = None,
    ) -> GuardDecision:
        if text:
            digest = hashlib.sha256(" ".join(text.split()).lower().encode()).hexdigest()
            if not self._duplicates.allow((user_id, chat_id, digest)):
                return GuardDecision(
                    False, "duplicate", self._duplicates.retry_after((user_id, chat_id, digest))
                )
        if not self._users.allow(user_id):
            return GuardDecision(False, "user", self._users.retry_after(user_id))
        if chat_id is not None and not self._chats.allow(chat_id):
            return GuardDecision(False, "chat", self._chats.retry_after(chat_id))
        return GuardDecision(True)


def protect(
    guard: SpamGuard,
    *,
    notify: bool = True,
    message_text: str = "استنى شوية وحاول تاني.",
):
    """Decorator for ``async def handler(client, message)`` functions.

    Blocked updates never reach the handler. With ``notify`` the user
    gets one short reply explaining the wait.
    """

    def decorator(handler):
        @functools.wraps(handler)
        async def wrapper(client: Any, message: Any, *args: Any, **kwargs: Any):
            user = getattr(message, "from_user", None)
            chat = getattr(message, "chat", None)
            decision = guard.check(
                getattr(user, "id", None),
                getattr(chat, "id", None),
                getattr(message, "text", None) or getattr(message, "caption", None),
            )
            if decision.allowed:
                return await handler(client, message, *args, **kwargs)
            if notify and hasattr(message, "reply"):
                wait = max(1, round(decision.retry_after))
                await message.reply(f"{message_text} ({wait} ثانية)")
            return None

        return wrapper

    return decorator
