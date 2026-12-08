"""Handler middleware: wrap handlers with cross-cutting behaviour.

A middleware is ``async def mw(handler, client, message)`` - it may
inspect, time, throttle, or short-circuit before calling ``handler``.
``apply_middleware`` composes a list around a handler in order
(first middleware is outermost).
"""

from __future__ import annotations

import functools
import logging
import time
from collections.abc import Awaitable, Callable, Iterable
from typing import Any

from .errors import explain_error
from .ratelimit import SpamGuard

Handler = Callable[..., Awaitable[Any]]
Middleware = Callable[[Handler, Any, Any], Awaitable[Any]]

log = logging.getLogger(__name__)


def apply_middleware(handler: Handler, middlewares: Iterable[Middleware]) -> Handler:
    wrapped = handler
    for middleware in reversed(list(middlewares)):

        def make(current: Handler, mw: Middleware) -> Handler:
            @functools.wraps(current)
            async def runner(client: Any, message: Any, *args: Any, **kwargs: Any):
                return await mw(
                    lambda c, m: current(c, m, *args, **kwargs), client, message
                )

            return runner

        wrapped = make(wrapped, middleware)
    return wrapped


def with_middleware(*middlewares: Middleware):
    """Decorator form of ``apply_middleware``."""

    def decorator(handler: Handler) -> Handler:
        return apply_middleware(handler, middlewares)

    return decorator


class LoggingMiddleware:
    def __init__(self, logger: logging.Logger | None = None) -> None:
        self._log = logger or log

    async def __call__(self, handler, client, message):
        user = getattr(getattr(message, "from_user", None), "id", None)
        chat = getattr(getattr(message, "chat", None), "id", None)
        self._log.info("update chat=%s user=%s", chat, user)
        return await handler(client, message)


class TimingMiddleware:
    """Records handler durations into ``samples`` (seconds)."""

    def __init__(self) -> None:
        self.samples: list[float] = []

    async def __call__(self, handler, client, message):
        start = time.monotonic()
        try:
            return await handler(client, message)
        finally:
            self.samples.append(time.monotonic() - start)


class ThrottlingMiddleware:
    """SpamGuard as middleware; blocked updates never reach handlers."""

    def __init__(
        self, guard: SpamGuard | None = None, *, notify: bool = True
    ) -> None:
        self.guard = guard or SpamGuard()
        self.notify = notify

    async def __call__(self, handler, client, message):
        user = getattr(message, "from_user", None)
        chat = getattr(message, "chat", None)
        decision = self.guard.check(
            getattr(user, "id", None),
            getattr(chat, "id", None),
            getattr(message, "text", None) or getattr(message, "caption", None),
        )
        if decision.allowed:
            return await handler(client, message)
        if self.notify and hasattr(message, "reply"):
            wait = max(1, round(decision.retry_after))
            await message.reply(f"استنى شوية وحاول تاني. ({wait} ثانية)")
        return None


class ErrorMiddleware:
    """Answer handler failures with the plain-language explanation."""

    def __init__(self, *, lang: str = "ar", reraise: bool = False) -> None:
        self.lang = lang
        self.reraise = reraise

    async def __call__(self, handler, client, message):
        try:
            return await handler(client, message)
        except Exception as error:
            explained = explain_error(error, lang=self.lang)
            log.exception("handler failed: %s", explained.code)
            if hasattr(message, "reply"):
                await message.reply(explained.message)
            if self.reraise:
                raise
            return None
