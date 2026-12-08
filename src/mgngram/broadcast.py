"""Safe broadcast: throttled, flood-wait aware, with a delivery report.

Sending to many chats at once is how bots earn flood bans. This sends
sequentially at a capped rate, waits out FLOOD_WAIT through
``call_with_flood_wait``, classifies blocked/unknown recipients
instead of retrying them forever, and reports exactly what happened.
"""

from __future__ import annotations

import asyncio
from collections.abc import Awaitable, Callable, Iterable
from dataclasses import dataclass, field
from typing import Any

from .retry import call_with_flood_wait

_BLOCKED_NAMES = frozenset(
    {"UserIsBlocked", "PeerIdInvalid", "ChatWriteForbidden", "ChannelPrivate"}
)


@dataclass
class BroadcastReport:
    total: int = 0
    sent: int = 0
    blocked: int = 0
    failed: int = 0
    errors: list[tuple[Any, str]] = field(default_factory=list)

    @property
    def delivered_ratio(self) -> float:
        return self.sent / self.total if self.total else 0.0


async def broadcast(
    client: Any,
    chat_ids: Iterable[Any],
    text: str,
    *,
    rate_per_second: float = 20.0,
    max_flood_wait: float = 120.0,
    sleep: Callable[[float], Awaitable[None]] = asyncio.sleep,
    on_progress: Callable[[BroadcastReport], None] | None = None,
    **send_kwargs: Any,
) -> BroadcastReport:
    """Send ``text`` to every chat id at a safe rate.

    Extra keyword arguments pass through to ``client.send_message``
    (for example ``reply_markup``).
    """
    if rate_per_second <= 0:
        raise ValueError("rate_per_second must be > 0")
    delay = 1.0 / rate_per_second
    report = BroadcastReport()
    ids = list(dict.fromkeys(chat_ids))  # de-duplicate, keep order
    report.total = len(ids)
    for index, chat_id in enumerate(ids):
        if index:
            await sleep(delay)
        try:
            await call_with_flood_wait(
                lambda chat_id=chat_id: client.send_message(
                    chat_id, text, **send_kwargs
                ),
                max_wait=max_flood_wait,
                sleep=sleep,
            )
            report.sent += 1
        except Exception as error:
            if type(error).__name__ in _BLOCKED_NAMES:
                report.blocked += 1
            else:
                report.failed += 1
            report.errors.append((chat_id, f"{type(error).__name__}: {error}"))
        if on_progress is not None:
            on_progress(report)
    return report
