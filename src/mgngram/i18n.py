"""Arabic/English translations and bilingual command names.

The built-in catalog covers the library's own user-facing messages.
Bots add their own keys with ``register``; lookup falls back from the
requested language to Arabic to English to the key itself, so a
missing translation is visible, never a crash.
"""

from __future__ import annotations

from typing import Any

from .storage import SettingsStore, Storage

CATALOG: dict[str, dict[str, str]] = {
    "ar": {
        "welcome": "أهلًا بيك يا {name} في {chat}.",
        "captcha_prompt": "أهلًا {name}، أثبت إنك مش بوت: {question}",
        "captcha_ok": "تمام، أهلًا بيك.",
        "captcha_wrong": "إجابة غلط، جرّب تاني.",
        "captcha_expired": "الوقت خلص.",
        "warn": "تحذير {count}/{limit} يا {name}: {reason}",
        "warn_link": "ممنوع الروابط هنا.",
        "warn_banned_word": "كلمة ممنوعة.",
        "muted_after_warns": "{name} اتكتم بعد {count} تحذيرات.",
        "banned_after_warns": "{name} اتحظر بعد {count} تحذيرات.",
        "admin_only": "الأمر ده للمشرفين بس.",
        "rate_limited": "استنى شوية وحاول تاني. ({seconds} ثانية)",
        "queue_empty": "الطابور خلص.",
        "now_playing": "شغالة دلوقتي",
        "queued_at": "اتضافت في الطابور، رقم {position}",
        "no_rules": "لسه مفيش قوانين مكتوبة للجروب ده.",
        "error_generic": "حصل خطأ، جرّب تاني.",
    },
    "en": {
        "welcome": "Welcome {name} to {chat}.",
        "captcha_prompt": "Hi {name}, prove you are not a bot: {question}",
        "captcha_ok": "Done, welcome.",
        "captcha_wrong": "Wrong answer, try again.",
        "captcha_expired": "Time is up.",
        "warn": "Warning {count}/{limit} {name}: {reason}",
        "warn_link": "Links are not allowed here.",
        "warn_banned_word": "Banned word.",
        "muted_after_warns": "{name} was muted after {count} warnings.",
        "banned_after_warns": "{name} was banned after {count} warnings.",
        "admin_only": "This command is for admins only.",
        "rate_limited": "Wait a bit and try again. ({seconds} seconds)",
        "queue_empty": "The queue is empty.",
        "now_playing": "Now playing",
        "queued_at": "Queued at position {position}",
        "no_rules": "No rules written for this group yet.",
        "error_generic": "Something went wrong, try again.",
    },
}

# Canonical command -> aliases (English first, Arabic included).
COMMAND_ALIASES: dict[str, list[str]] = {
    "start": ["start", "ابدأ"],
    "help": ["help", "مساعدة"],
    "play": ["play", "شغل", "تشغيل"],
    "warn": ["warn", "تحذير"],
    "unwarn": ["unwarn"],
    "mute": ["mute", "كتم"],
    "unmute": ["unmute", "فك_الكتم"],
    "ban": ["ban", "حظر"],
    "unban": ["unban", "فك_الحظر"],
    "kick": ["kick", "طرد"],
    "filter": ["filter", "فلتر"],
    "stop": ["stop"],
    "note": ["note", "ملاحظة"],
    "notes": ["notes", "الملاحظات"],
    "rules": ["rules", "القوانين"],
    "captcha": ["captcha"],
    "antilink": ["antilink"],
}


def commands_for(name: str) -> list[str]:
    """All aliases for a command, for ``filters.command(...)``."""
    return list(COMMAND_ALIASES.get(name, [name]))


class Translator:
    def __init__(self, default_lang: str = "ar") -> None:
        self.default_lang = default_lang
        self._catalog = {lang: dict(entries) for lang, entries in CATALOG.items()}

    def register(self, lang: str, entries: dict[str, str]) -> None:
        self._catalog.setdefault(lang, {}).update(entries)

    def t(self, key: str, lang: str | None = None, **values: Any) -> str:
        lang = lang or self.default_lang
        template = (
            self._catalog.get(lang, {}).get(key)
            or self._catalog.get("ar", {}).get(key)
            or self._catalog.get("en", {}).get(key)
            or key
        )
        try:
            return template.format(**values)
        except (KeyError, IndexError):
            return template


def detect_language(user: Any, default: str = "ar") -> str:
    """Best language from a Telegram user's language_code."""
    code = (getattr(user, "language_code", None) or "").lower()
    if code.startswith("ar"):
        return "ar"
    if code.startswith("en"):
        return "en"
    return default


class LanguageStore:
    """Per-user and per-chat language preference over storage."""

    def __init__(self, storage: Storage, *, default: str = "ar") -> None:
        self._store = SettingsStore(storage)
        self.default = default

    def user_language(self, user: Any) -> str:
        user_id = getattr(user, "id", user)
        saved = self._store.get_user(user_id).get("language")
        return saved or detect_language(user, self.default)

    def set_user_language(self, user_id: Any, lang: str) -> None:
        self._store.set_user(user_id, {"language": lang})

    def chat_language(self, chat_id: Any) -> str:
        return self._store.get_chat(chat_id).get("language") or self.default

    def set_chat_language(self, chat_id: Any, lang: str) -> None:
        self._store.set_chat(chat_id, {"language": lang})
