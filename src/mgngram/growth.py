"""Group growth tools: force-subscribe, raid mode, XP, fedban, mod log.

Each piece is independent and storage-backed where state must survive
restarts. ``GroupGuard`` wires them into live message handling when
passed in; they also work standalone.
"""

from __future__ import annotations

import logging
import math
import threading
import time
from collections import deque
from collections.abc import Callable
from dataclasses import dataclass
from typing import Any

from .keyboard import Keyboard

log = logging.getLogger(__name__)

FSUB_PREFIX = "mgn:fsub:"
RULES_ACCEPT = "mgn:rules:accept"
_MEMBER_STATUSES = {"member", "administrator", "creator", "owner", "restricted"}


def _status_name(member: Any) -> str:
    status = getattr(member, "status", "")
    return str(getattr(status, "value", status)).lower()


class ForceSubscribeGate:
    """Require membership in another chat before speaking.

    Membership checks are cached briefly so a busy group does not
    hammer ``get_chat_member`` on every message.
    """

    def __init__(
        self, *, cache_ttl: float = 300.0, clock: Callable[[], float] = time.monotonic
    ) -> None:
        self._cache_ttl = cache_ttl
        self._clock = clock
        self._cache: dict[tuple[Any, Any], tuple[bool, float]] = {}

    async def is_subscribed(self, client: Any, required_chat: Any, user_id: Any) -> bool:
        key = (required_chat, user_id)
        cached = self._cache.get(key)
        if cached and self._clock() - cached[1] < self._cache_ttl:
            return cached[0]
        try:
            member = await client.get_chat_member(required_chat, user_id)
            subscribed = _status_name(member) in _MEMBER_STATUSES
        except Exception:
            subscribed = False
        self._cache[key] = (subscribed, self._clock())
        return subscribed

    def invalidate(self, required_chat: Any, user_id: Any) -> None:
        self._cache.pop((required_chat, user_id), None)

    def keyboard(self, required_chat: Any) -> Keyboard:
        keyboard = Keyboard()
        name = str(required_chat).lstrip("@")
        if not name.lstrip("-").isdigit():
            keyboard.button("اشترك في القناة", url=f"https://t.me/{name}").row()
        keyboard.button("اتأكد من اشتراكي", callback_data=f"{FSUB_PREFIX}verify")
        return keyboard


class RaidDetector:
    """Detect join floods and hold raid mode for a cooldown."""

    def __init__(
        self,
        *,
        threshold: int = 10,
        window: float = 60.0,
        duration: float = 600.0,
        clock: Callable[[], float] = time.monotonic,
    ) -> None:
        self.threshold = threshold
        self.window = window
        self.duration = duration
        self._clock = clock
        self._joins: dict[Any, deque[float]] = {}
        self._active_until: dict[Any, float] = {}
        self._lock = threading.Lock()

    def record_join(self, chat_id: Any, count: int = 1) -> bool:
        """Record joins; returns True when raid mode just triggered."""
        now = self._clock()
        with self._lock:
            joins = self._joins.setdefault(chat_id, deque())
            for _ in range(count):
                joins.append(now)
            while joins and now - joins[0] > self.window:
                joins.popleft()
            if len(joins) >= self.threshold and not self.is_active(chat_id):
                self._active_until[chat_id] = now + self.duration
                return True
            return False

    def is_active(self, chat_id: Any) -> bool:
        return self._clock() < self._active_until.get(chat_id, 0.0)

    def set_active(self, chat_id: Any, active: bool) -> None:
        with self._lock:
            if active:
                self._active_until[chat_id] = self._clock() + self.duration
            else:
                self._active_until.pop(chat_id, None)
                self._joins.pop(chat_id, None)


@dataclass
class XPResult:
    xp: int
    level: int
    leveled_up: bool
    awarded: int


def level_for_xp(xp: int) -> int:
    """Level curve: level N starts at 100 * (N-1)^2 XP."""
    return int(math.sqrt(max(xp, 0) / 100)) + 1


class XPSystem:
    """Per-chat XP with anti-farm cooldown, persistent via storage."""

    def __init__(
        self,
        storage: Any = None,
        *,
        xp_per_message: int = 5,
        cooldown: float = 60.0,
        clock: Callable[[], float] = time.monotonic,
    ) -> None:
        self._storage = storage
        self.xp_per_message = xp_per_message
        self.cooldown = cooldown
        self._clock = clock
        self._xp: dict[tuple[Any, Any], int] = {}
        self._last_award: dict[tuple[Any, Any], float] = {}
        self._lock = threading.Lock()

    def _namespace(self, chat_id: Any) -> str:
        return f"xp:{chat_id}"

    def get_xp(self, chat_id: Any, user_id: Any) -> int:
        key = (chat_id, user_id)
        if key not in self._xp:
            stored = 0
            if self._storage is not None:
                stored = int(
                    self._storage.get(self._namespace(chat_id), str(user_id), 0) or 0
                )
            self._xp[key] = stored
        return self._xp[key]

    def level(self, chat_id: Any, user_id: Any) -> int:
        return level_for_xp(self.get_xp(chat_id, user_id))

    def award(self, chat_id: Any, user_id: Any, amount: int | None = None) -> XPResult:
        amount = self.xp_per_message if amount is None else amount
        key = (chat_id, user_id)
        now = self._clock()
        with self._lock:
            if now - self._last_award.get(key, -self.cooldown) < self.cooldown:
                xp = self.get_xp(chat_id, user_id)
                return XPResult(xp=xp, level=level_for_xp(xp), leveled_up=False, awarded=0)
            before = self.get_xp(chat_id, user_id)
            xp = before + amount
            self._xp[key] = xp
            self._last_award[key] = now
        if self._storage is not None:
            self._storage.set(self._namespace(chat_id), str(user_id), xp)
        return XPResult(
            xp=xp,
            level=level_for_xp(xp),
            leveled_up=level_for_xp(xp) > level_for_xp(before),
            awarded=amount,
        )

    def top(self, chat_id: Any, limit: int = 10) -> list[tuple[str, int]]:
        entries: dict[str, int] = {}
        if self._storage is not None:
            for key in self._storage.keys(self._namespace(chat_id)):
                entries[key] = int(
                    self._storage.get(self._namespace(chat_id), key, 0) or 0
                )
        for (chat, user_id), xp in self._xp.items():
            if chat == chat_id:
                entries[str(user_id)] = xp
        return sorted(entries.items(), key=lambda item: -item[1])[:limit]


class FedBan:
    """Global ban list shared across every chat the bot serves."""

    def __init__(self, storage: Any = None) -> None:
        self._storage = storage
        self._bans: dict[str, str] = {}
        if storage is not None:
            for key in storage.keys("fedban"):
                self._bans[key] = str(storage.get("fedban", key, "") or "")

    def ban(self, user_id: Any, reason: str = "") -> None:
        self._bans[str(user_id)] = reason
        if self._storage is not None:
            self._storage.set("fedban", str(user_id), reason)

    def unban(self, user_id: Any) -> bool:
        existed = self._bans.pop(str(user_id), None) is not None
        if existed and self._storage is not None:
            self._storage.delete("fedban", str(user_id))
        return existed

    def is_banned(self, user_id: Any) -> bool:
        return str(user_id) in self._bans

    def reason(self, user_id: Any) -> str:
        return self._bans.get(str(user_id), "")

    def list(self) -> list[tuple[str, str]]:
        return sorted(self._bans.items())


class ModLog:
    """Send moderation actions to a log chat; failures never break flow."""

    ACTIONS = {
        "warn": "تحذير",
        "mute": "كتم",
        "ban": "حظر",
        "kick": "طرد",
        "unban": "فك حظر",
        "fban": "حظر عام",
        "raid": "وضع هجوم",
    }

    async def log(
        self,
        client: Any,
        log_chat_id: Any,
        action: str,
        *,
        chat_title: str = "",
        target: str = "",
        moderator: str = "",
        reason: str = "",
    ) -> bool:
        if not log_chat_id:
            return False
        lines = [f"إجراء إشرافي: {self.ACTIONS.get(action, action)}"]
        if chat_title:
            lines.append(f"الجروب: {chat_title}")
        if target:
            lines.append(f"العضو: {target}")
        if moderator:
            lines.append(f"المشرف: {moderator}")
        if reason:
            lines.append(f"السبب: {reason}")
        try:
            await client.send_message(log_chat_id, "\n".join(lines))
            return True
        except Exception:
            log.exception("mod log send failed")
            return False
