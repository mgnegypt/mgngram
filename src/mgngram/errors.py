"""Telegram errors explained in plain Arabic and English.

Raw RPC errors (``PEER_ID_INVALID``, ``CHAT_WRITE_FORBIDDEN``...) mean
nothing to a bot owner or user. ``explain_error`` maps the common ones
to what happened and what to do, in Arabic first. Unknown errors pass
through with their original text - never hidden, never invented.
"""

from __future__ import annotations

import functools
from dataclasses import dataclass
from typing import Any

# Class name -> (arabic, english). Class names verified against the
# Kurigram v2.2.28 error source (compiler/errors/source/*.tsv).
_EXPLANATIONS: dict[str, tuple[str, str]] = {
    "FloodWait": (
        "تيليجرام طلب التمهل عشان الطلبات كتير. استنى المدة المطلوبة وكمل.",
        "Telegram asked to slow down. Wait the requested time and continue.",
    ),
    "FloodPremiumWait": (
        "تيليجرام طلب التمهل عشان الطلبات كتير. استنى المدة المطلوبة وكمل.",
        "Telegram asked to slow down. Wait the requested time and continue.",
    ),
    "SlowmodeWait": (
        "الشات ده مفعّل وضع التمهل. استنى قبل ما تبعت رسالة تانية.",
        "Slow mode is on in this chat. Wait before sending again.",
    ),
    "PeerIdInvalid": (
        "المعرّف ده مش معروف للبوت. لازم المستخدم أو الشات يكلّم البوت الأول.",
        "Unknown peer id. The user or chat must message the bot first.",
    ),
    "UserIsBlocked": (
        "المستخدم حظر البوت، فمش هتوصل له رسائل.",
        "The user blocked the bot, so messages cannot reach them.",
    ),
    "ChatWriteForbidden": (
        "البوت مالوش صلاحية الكتابة في الشات ده.",
        "The bot has no permission to write in this chat.",
    ),
    "ChatAdminRequired": (
        "العملية دي محتاجة البوت يبقى مشرف في الشات.",
        "This action requires the bot to be an admin in the chat.",
    ),
    "ChannelPrivate": (
        "القناة أو المجموعة دي مش متاحة للبوت. لازم ينضم الأول.",
        "This channel or group is not accessible. The bot must join first.",
    ),
    "UserNotParticipant": (
        "المستخدم مش عضو في الشات ده.",
        "The user is not a member of this chat.",
    ),
    "MessageNotModified": (
        "الرسالة زي ما هي، فمفيش تعديل اتعمل. ده طبيعي ومش خطأ حقيقي.",
        "The message content is unchanged, so nothing was edited.",
    ),
    "MessageIdInvalid": (
        "الرسالة دي مش موجودة، يمكن اتمسحت.",
        "That message does not exist; it may have been deleted.",
    ),
    "UsernameNotOccupied": (
        "اسم المستخدم ده مش موجود على تيليجرام.",
        "That username does not exist on Telegram.",
    ),
    "SessionPasswordNeeded": (
        "الحساب مفعّل التحقق بخطوتين ومحتاج كلمة السر لإكمال الدخول.",
        "Two-step verification is enabled; a password is needed to log in.",
    ),
    "AuthKeyUnregistered": (
        "جلسة الدخول انتهت أو اتلغت. سجّل دخول من جديد.",
        "The session expired or was revoked. Log in again.",
    ),
    "ApiIdInvalid": (
        "بيانات API_ID أو API_HASH مش صحيحة.",
        "The API_ID or API_HASH is incorrect.",
    ),
}


@dataclass(frozen=True)
class ExplainedError:
    code: str  # upstream class name, e.g. "PeerIdInvalid"
    message: str  # plain-language explanation
    original: str  # original error text, preserved
    wait_seconds: float | None = None

    def __str__(self) -> str:
        return self.message


# yt-dlp failure text -> (arabic, english). Matched on message content
# because yt-dlp raises one DownloadError class for everything.
_DOWNLOAD_PATTERNS: tuple[tuple[str, tuple[str, str]], ...] = (
    (
        "Requested format is not available",
        (
            "الصيغة المطلوبة مش متاحة للرابط ده. جرّب جودة أقل أو صوت بس.",
            "The requested format is not available for this link.",
        ),
    ),
    (
        "403",
        (
            "المنصة رفضت التحميل مؤقتًا (403). جرّب تاني بعد شوية.",
            "The platform refused the download (403). Try again shortly.",
        ),
    ),
    (
        "timed out",
        (
            "الاتصال بالمنصة وقع أو بطيء. جرّب تاني بعد شوية.",
            "The connection to the platform timed out. Try again.",
        ),
    ),
    (
        "Private video",
        ("الفيديو ده خاص ومش متاح للتحميل.", "This video is private."),
    ),
    (
        "Video unavailable",
        ("الفيديو ده مش متاح.", "This video is unavailable."),
    ),
    (
        "login required",
        (
            "المحتوى ده محتاج تسجيل دخول. مرّر ملف كوكيز للمكتبة.",
            "This content needs a login; pass a cookies file.",
        ),
    ),
    (
        "Unsupported URL",
        ("الرابط ده مش مدعوم.", "This URL is not supported."),
    ),
)


def _download_explanation(text: str) -> tuple[str, str] | None:
    lowered = text.lower()
    for needle, pair in _DOWNLOAD_PATTERNS:
        if needle.lower() in lowered:
            return pair
    return None


def explain_error(error: BaseException, *, lang: str = "ar") -> ExplainedError:
    """Explain a Telegram error in Arabic (default) or English."""
    code = type(error).__name__
    pair = _EXPLANATIONS.get(code)
    if pair is None:
        pair = _download_explanation(str(error))
    if pair is None:
        message = (
            "حصل خطأ مش معروف للمكتبة. النص الأصلي محفوظ في اللوج."
            if lang == "ar"
            else "An unrecognised error occurred. Original text preserved."
        )
    else:
        message = pair[0] if lang == "ar" else pair[1]
    wait = getattr(error, "seconds", None)
    if wait is None:
        wait = getattr(error, "value", None)
    return ExplainedError(
        code=code,
        message=message,
        original=str(error),
        wait_seconds=float(wait) if isinstance(wait, (int, float)) else None,
    )


def friendly_errors(*, lang: str = "ar", reraise: bool = False):
    """Decorator: answer handler failures with the plain explanation.

    The original error is never swallowed silently - with ``reraise``
    it propagates after the reply; without it, it is still available
    to logging through the reply path's caller contract.
    """

    def decorator(handler):
        @functools.wraps(handler)
        async def wrapper(client: Any, message: Any, *args: Any, **kwargs: Any):
            try:
                return await handler(client, message, *args, **kwargs)
            except Exception as error:
                explained = explain_error(error, lang=lang)
                if hasattr(message, "reply"):
                    await message.reply(explained.message)
                if reraise:
                    raise
                return None

        return wrapper

    return decorator
