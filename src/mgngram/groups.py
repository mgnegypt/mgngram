"""Group settings and moderation state - pure, testable logic.

Everything a group bot needs to remember per chat: welcome text,
captcha, anti-link, banned words, warn limits and actions, keyword
filters, notes and rules. No Telegram dependency here; the actions
that talk to Telegram live in ``mgngram.moderation``. Storage is
in-memory by default - phase 4 adds persistent backends behind the
same manager interface.
"""

from __future__ import annotations

import random
import re
import threading
import time
import uuid
from collections.abc import Callable
from dataclasses import dataclass, field
from typing import Any

_LINK_RE = re.compile(
    r"(https?://|www\.|t\.me/|telegram\.me/|telegram\.dog/|"
    r"\b[a-z0-9-]+\.(com|net|org|io|me|co|xyz|info|site|online|link|gg|tv)\b)",
    re.IGNORECASE,
)


def contains_link(text: str | None) -> bool:
    return bool(text and _LINK_RE.search(text))


@dataclass
class GroupSettings:
    """Per-chat switches. Every feature is one field away."""

    welcome_enabled: bool = True
    welcome_text: str = "أهلًا بيك يا {name} في {chat}."
    captcha_enabled: bool = False
    captcha_timeout: float = 120.0  # seconds to answer before kick
    captcha_max_attempts: int = 3
    anti_link: bool = False
    banned_words: list[str] = field(default_factory=list)
    warn_limit: int = 3
    warn_action: str = "mute"  # "mute" or "ban" when the limit is hit
    mute_seconds: int = 3600
    rules_text: str = ""
    language: str = "ar"
    # Growth bundle
    force_subscribe_chat: str = ""  # @channel or chat id; empty = off
    raid_protection: bool = False
    xp_enabled: bool = False
    log_chat_id: str = ""  # moderation log destination; empty = off
    welcome_photo: bool = False  # drawn welcome card instead of text
    goodbye_enabled: bool = False
    goodbye_text: str = "{name} غادر الجروب."
    rules_accept_required: bool = False
    filters: dict[str, str] = field(default_factory=dict)  # keyword -> reply
    notes: dict[str, str] = field(default_factory=dict)  # name -> text

    def render_welcome(self, *, name: str, chat: str, username: str = "", user_id: Any = "") -> str:
        return (
            self.welcome_text.replace("{name}", name)
            .replace("{chat}", chat)
            .replace("{username}", f"@{username}" if username else name)
            .replace("{id}", str(user_id))
        )


@dataclass(frozen=True)
class WarnResult:
    count: int
    limit: int
    action: str | None  # "mute"/"ban" when this warn hit the limit


@dataclass
class CaptchaChallenge:
    chat_id: Any
    user_id: Any
    question: str
    answer: int
    choices: list[int]
    token: str
    expires_at: float
    attempts_left: int


class GroupManager:
    """Settings, warns and captchas for every chat the bot serves.

    Pass a ``storage`` backend (see ``mgngram.storage``) and settings
    plus warns survive restarts. Captchas are short-lived by design
    and stay in memory.
    """

    def __init__(
        self,
        *,
        defaults: GroupSettings | None = None,
        clock: Callable[[], float] = time.monotonic,
        rng: random.Random | None = None,
        storage: Any = None,
    ) -> None:
        self._defaults = defaults or GroupSettings()
        self._storage = storage
        self._settings: dict[Any, GroupSettings] = {}
        self._warns: dict[tuple[Any, Any], list[str]] = {}
        self._captchas: dict[tuple[Any, Any], CaptchaChallenge] = {}
        self._rules_pending: set[tuple[Any, Any]] = set()
        self._clock = clock
        self._rng = rng or random.Random()
        self._lock = threading.Lock()

    # -- settings -----------------------------------------------------
    def settings(self, chat_id: Any) -> GroupSettings:
        with self._lock:
            if chat_id not in self._settings:
                import copy
                import dataclasses

                settings = copy.deepcopy(self._defaults)
                if self._storage is not None:
                    saved = self._storage.get("group_settings", str(chat_id))
                    if isinstance(saved, dict):
                        known = {f.name for f in dataclasses.fields(GroupSettings)}
                        for key, value in saved.items():
                            if key in known:
                                setattr(settings, key, value)
                    saved_warns = self._storage.get("group_warns", str(chat_id))
                    if isinstance(saved_warns, dict):
                        for user_id, reasons in saved_warns.items():
                            self._warns[(chat_id, _restore_id(user_id))] = list(reasons)
                self._settings[chat_id] = settings
            return self._settings[chat_id]

    def save_settings(self, chat_id: Any) -> None:
        """Persist a chat's settings (call after direct field edits)."""
        if self._storage is None:
            return
        import dataclasses

        self._storage.set(
            "group_settings", str(chat_id), dataclasses.asdict(self.settings(chat_id))
        )

    def _save_warns(self, chat_id: Any) -> None:
        if self._storage is None:
            return
        saved = {
            str(user_id): reasons
            for (chat, user_id), reasons in self._warns.items()
            if chat == chat_id and reasons
        }
        self._storage.set("group_warns", str(chat_id), saved)

    # -- warns --------------------------------------------------------
    def add_warn(self, chat_id: Any, user_id: Any, reason: str = "") -> WarnResult:
        settings = self.settings(chat_id)
        with self._lock:
            reasons = self._warns.setdefault((chat_id, user_id), [])
            reasons.append(reason)
            count = len(reasons)
            action = settings.warn_action if count >= settings.warn_limit else None
            if action:
                reasons.clear()
            result = WarnResult(count=count, limit=settings.warn_limit, action=action)
        self._save_warns(chat_id)
        return result

    def remove_warn(self, chat_id: Any, user_id: Any) -> int:
        self.settings(chat_id)  # ensure persisted warns are loaded
        with self._lock:
            reasons = self._warns.get((chat_id, user_id), [])
            if reasons:
                reasons.pop()
            count = len(reasons)
        self._save_warns(chat_id)
        return count

    def warn_count(self, chat_id: Any, user_id: Any) -> int:
        self.settings(chat_id)  # ensure persisted warns are loaded
        return len(self._warns.get((chat_id, user_id), []))

    def reset_warns(self, chat_id: Any, user_id: Any) -> None:
        self.settings(chat_id)
        with self._lock:
            self._warns.pop((chat_id, user_id), None)
        self._save_warns(chat_id)

    # -- content checks -------------------------------------------------
    def check_message(self, chat_id: Any, text: str | None) -> str | None:
        """Return the violation kind ("link"/"banned_word") or None."""
        if not text:
            return None
        settings = self.settings(chat_id)
        if settings.anti_link and contains_link(text):
            return "link"
        lowered = text.lower()
        for word in settings.banned_words:
            if word and word.lower() in lowered:
                return "banned_word"
        return None

    def match_filter(self, chat_id: Any, text: str | None) -> str | None:
        """Reply text if the message exactly matches a keyword filter."""
        if not text:
            return None
        return self.settings(chat_id).filters.get(text.strip().lower())

    # -- filters and notes ---------------------------------------------
    def add_filter(self, chat_id: Any, keyword: str, reply: str) -> None:
        self.settings(chat_id).filters[keyword.strip().lower()] = reply
        self.save_settings(chat_id)

    def remove_filter(self, chat_id: Any, keyword: str) -> bool:
        removed = self.settings(chat_id).filters.pop(keyword.strip().lower(), None) is not None
        if removed:
            self.save_settings(chat_id)
        return removed

    def set_note(self, chat_id: Any, name: str, text: str) -> None:
        self.settings(chat_id).notes[name.strip().lower()] = text
        self.save_settings(chat_id)

    def get_note(self, chat_id: Any, name: str) -> str | None:
        return self.settings(chat_id).notes.get(name.strip().lower())

    def delete_note(self, chat_id: Any, name: str) -> bool:
        removed = self.settings(chat_id).notes.pop(name.strip().lower(), None) is not None
        if removed:
            self.save_settings(chat_id)
        return removed

    def note_names(self, chat_id: Any) -> list[str]:
        return sorted(self.settings(chat_id).notes)

    # -- captcha ---------------------------------------------------------
    def new_captcha(self, chat_id: Any, user_id: Any) -> CaptchaChallenge:
        settings = self.settings(chat_id)
        left, right = self._rng.randint(2, 9), self._rng.randint(2, 9)
        answer = left + right
        choices = {answer}
        while len(choices) < 4:
            choices.add(answer + self._rng.choice([-3, -2, -1, 1, 2, 3]))
        challenge = CaptchaChallenge(
            chat_id=chat_id,
            user_id=user_id,
            question=f"كام {left} + {right}؟",
            answer=answer,
            choices=sorted(choices),
            token=uuid.uuid4().hex[:8],
            expires_at=self._clock() + settings.captcha_timeout,
            attempts_left=settings.captcha_max_attempts,
        )
        with self._lock:
            self._captchas[(chat_id, user_id)] = challenge
        return challenge

    def pending_captcha(self, chat_id: Any, user_id: Any) -> CaptchaChallenge | None:
        challenge = self._captchas.get((chat_id, user_id))
        if challenge and self._clock() > challenge.expires_at:
            return None
        return challenge

    def is_unverified(self, chat_id: Any, user_id: Any) -> bool:
        return (chat_id, user_id) in self._captchas or (
            chat_id,
            user_id,
        ) in self._rules_pending

    def require_rules_accept(self, chat_id: Any, user_id: Any) -> None:
        self._rules_pending.add((chat_id, user_id))

    def accept_rules(self, chat_id: Any, user_id: Any) -> bool:
        if (chat_id, user_id) in self._rules_pending:
            self._rules_pending.discard((chat_id, user_id))
            return True
        return False

    def rules_pending(self, chat_id: Any, user_id: Any) -> bool:
        return (chat_id, user_id) in self._rules_pending

    def verify_captcha(
        self, chat_id: Any, user_id: Any, answer: int, token: str = ""
    ) -> str:
        """Check an answer: "ok", "wrong", "expired", or "none"."""
        with self._lock:
            challenge = self._captchas.get((chat_id, user_id))
            if challenge is None:
                return "none"
            if token and token != challenge.token:
                return "wrong"
            if self._clock() > challenge.expires_at:
                del self._captchas[(chat_id, user_id)]
                return "expired"
            if answer == challenge.answer:
                del self._captchas[(chat_id, user_id)]
                return "ok"
            challenge.attempts_left -= 1
            if challenge.attempts_left <= 0:
                del self._captchas[(chat_id, user_id)]
                return "expired"
            return "wrong"

    def expired_captchas(self) -> list[CaptchaChallenge]:
        now = self._clock()
        with self._lock:
            expired = [c for c in self._captchas.values() if now > c.expires_at]
            for challenge in expired:
                del self._captchas[(challenge.chat_id, challenge.user_id)]
            return expired


def _restore_id(value: str) -> Any:
    """Storage keys are strings; numeric Telegram ids come back as int."""
    try:
        return int(value)
    except (TypeError, ValueError):
        return value
