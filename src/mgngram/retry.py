"""Flood-wait aware retries.

Telegram answers excess requests with FLOOD_WAIT errors carrying the
number of seconds to wait. Kurigram exposes them as ``FloodWait`` /
``FloodPremiumWait`` with a ``seconds`` attribute (older Pyrogram used
``value``). This helper waits and retries, with a ceiling so a bot never
sleeps for an unbounded time inside a handler.
"""

from __future__ import annotations

import asyncio
from collections.abc import Awaitable, Callable
from typing import TypeVar

T = TypeVar("T")

_FLOOD_WAIT_NAMES = frozenset({"FloodWait", "FloodPremiumWait"})


def flood_wait_seconds(error: BaseException) -> float | None:
    """Return the wait carried by a flood-wait error, else ``None``."""
    if type(error).__name__ not in _FLOOD_WAIT_NAMES:
        return None
    seconds = getattr(error, "seconds", None)
    if seconds is None:
        seconds = getattr(error, "value", None)
    return float(seconds) if seconds is not None else None


async def call_with_flood_wait(
    factory: Callable[[], Awaitable[T]],
    *,
    max_retries: int = 3,
    max_wait: float = 60.0,
    sleep: Callable[[float], Awaitable[None]] = asyncio.sleep,
) -> T:
    """Call ``factory()``, waiting out flood-wait errors between retries.

    ``factory`` is a callable returning a fresh coroutine per attempt,
    because a coroutine object cannot be awaited twice. A wait longer
    than ``max_wait`` seconds is re-raised instead of slept through.
    """
    attempt = 0
    while True:
        try:
            return await factory()
        except Exception as error:
            wait = flood_wait_seconds(error)
            if wait is None or wait > max_wait or attempt >= max_retries:
                raise
            attempt += 1
            await sleep(wait)
