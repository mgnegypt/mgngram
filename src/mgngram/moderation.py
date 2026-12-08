"""Telegram moderation actions and ready-made group handlers.

``mute_user`` / ``ban_user`` / ``kick_user`` wrap the Kurigram calls
with the right permissions. ``GroupGuard`` ties ``GroupManager``
settings to live updates: welcome and captcha for new members,
anti-link and banned-word deletion with warns, keyword filters and
notes, and admin commands - each feature one settings field away.

Admin checks use ``get_chat_member``; owners and administrators are
never moderated by the guard.
"""

from __future__ import annotations

import logging
from datetime import timedelta
from typing import Any

from .groups import GroupManager
from .keyboard import Keyboard

log = logging.getLogger(__name__)

CAPTCHA_PREFIX = "mgn:captcha:"


async def mute_user(
    client: Any, chat_id: Any, user_id: Any, *, seconds: int | None = 3600
) -> Any:
    from pyrogram.types import ChatPermissions

    return await client.restrict_chat_member(
        chat_id,
        user_id,
        ChatPermissions(can_send_messages=False),
        until_date=timedelta(seconds=seconds) if seconds else None,
    )


async def unmute_user(client: Any, chat_id: Any, user_id: Any) -> Any:
    from pyrogram.types import ChatPermissions

    return await client.restrict_chat_member(
        chat_id,
        user_id,
        ChatPermissions(
            can_send_messages=True,
            can_send_audios=True,
            can_send_documents=True,
            can_send_photos=True,
            can_send_videos=True,
            can_send_video_notes=True,
            can_send_voice_notes=True,
            can_send_polls=True,
            can_send_other_messages=True,
            can_add_web_page_previews=True,
        ),
    )


async def ban_user(
    client: Any, chat_id: Any, user_id: Any, *, seconds: int | None = None
) -> Any:
    return await client.ban_chat_member(
        chat_id,
        user_id,
        until_date=timedelta(seconds=seconds) if seconds else None,
    )


async def unban_user(client: Any, chat_id: Any, user_id: Any) -> Any:
    return await client.unban_chat_member(chat_id, user_id)


async def kick_user(client: Any, chat_id: Any, user_id: Any) -> None:
    """Remove a user who may rejoin later (ban, then unban)."""
    await ban_user(client, chat_id, user_id)
    await unban_user(client, chat_id, user_id)


async def is_admin(client: Any, chat_id: Any, user_id: Any) -> bool:
    try:
        member = await client.get_chat_member(chat_id, user_id)
    except Exception:
        return False
    status = getattr(member, "status", None)
    name = getattr(status, "name", str(status)).upper()
    return name in {"OWNER", "ADMINISTRATOR"}


def captcha_keyboard(challenge) -> Keyboard:
    keyboard = Keyboard()
    for choice in challenge.choices:
        keyboard.button(
            str(choice),
            callback_data=f"{CAPTCHA_PREFIX}{challenge.token}:{choice}",
        )
    return keyboard


def parse_captcha_callback(data: str | bytes | None) -> tuple[str, int] | None:
    if isinstance(data, bytes):
        data = data.decode(errors="ignore")
    if not data or not data.startswith(CAPTCHA_PREFIX):
        return None
    token, _, choice = data[len(CAPTCHA_PREFIX) :].partition(":")
    try:
        return token, int(choice)
    except ValueError:
        return None


class GroupGuard:
    """Live group behaviour driven by ``GroupManager`` settings."""

    def __init__(self, manager: GroupManager | None = None) -> None:
        self.manager = manager or GroupManager()

    async def handle_new_members(self, client: Any, message: Any) -> None:
        chat = message.chat
        settings = self.manager.settings(chat.id)
        for user in message.new_chat_members or []:
            if getattr(user, "is_bot", False):
                continue
            if settings.captcha_enabled:
                challenge = self.manager.new_captcha(chat.id, user.id)
                await message.reply(
                    f"أهلًا {user.first_name}، أثبت إنك مش بوت: {challenge.question}",
                    reply_markup=captcha_keyboard(challenge).build(),
                )
            elif settings.welcome_enabled:
                await message.reply(
                    settings.render_welcome(
                        name=user.first_name or "",
                        chat=getattr(chat, "title", "") or "",
                        username=getattr(user, "username", "") or "",
                        user_id=user.id,
                    )
                )

    async def handle_captcha_callback(self, client: Any, callback: Any) -> bool:
        parsed = parse_captcha_callback(getattr(callback, "data", None))
        if parsed is None:
            return False
        token, answer = parsed
        chat_id = callback.message.chat.id
        user = callback.from_user
        result = self.manager.verify_captcha(chat_id, user.id, answer, token)
        settings = self.manager.settings(chat_id)
        if result == "ok":
            await callback.answer("تمام، أهلًا بيك.")
            if settings.welcome_enabled:
                await callback.message.reply(
                    settings.render_welcome(
                        name=user.first_name or "",
                        chat=getattr(callback.message.chat, "title", "") or "",
                        username=getattr(user, "username", "") or "",
                        user_id=user.id,
                    )
                )
        elif result == "wrong":
            await callback.answer("إجابة غلط، جرّب تاني.", show_alert=True)
        elif result == "expired":
            await callback.answer("الوقت خلص.", show_alert=True)
            await kick_user(client, chat_id, user.id)
        else:
            await callback.answer("مفيش تحقق مستنيك.", show_alert=True)
        return True

    async def handle_message(self, client: Any, message: Any) -> str | None:
        """Moderate one message. Returns the action taken, if any."""
        chat_id = message.chat.id
        user = getattr(message, "from_user", None)
        if user is None or getattr(user, "is_bot", False):
            return None
        settings = self.manager.settings(chat_id)
        text = getattr(message, "text", None) or getattr(message, "caption", None)

        if self.manager.is_unverified(chat_id, user.id):
            await message.delete()
            return "captcha_gate"

        if await is_admin(client, chat_id, user.id):
            return None

        violation = self.manager.check_message(chat_id, text)
        if violation:
            await message.delete()
            result = self.manager.add_warn(chat_id, user.id, violation)
            if result.action == "mute":
                await mute_user(client, chat_id, user.id, seconds=settings.mute_seconds)
                await client.send_message(
                    chat_id,
                    f"{user.first_name} اتكتم بعد {result.count} تحذيرات.",
                )
                return "warn_mute"
            if result.action == "ban":
                await ban_user(client, chat_id, user.id)
                await client.send_message(
                    chat_id,
                    f"{user.first_name} اتحظر بعد {result.count} تحذيرات.",
                )
                return "warn_ban"
            await client.send_message(
                chat_id,
                f"تحذير {result.count}/{result.limit} يا {user.first_name}: "
                + ("ممنوع الروابط هنا." if violation == "link" else "كلمة ممنوعة."),
            )
            return "warn_delete"

        reply = self.manager.match_filter(chat_id, text)
        if reply:
            await message.reply(reply)
            return "filter"
        if text and text.startswith("#"):
            note = self.manager.get_note(chat_id, text[1:].strip())
            if note:
                await message.reply(note)
                return "note"
        return None


def _target_user(message: Any) -> Any | None:
    reply = getattr(message, "reply_to_message", None)
    if reply is not None:
        return getattr(reply, "from_user", None)
    return None


def register_group_commands(app: Any, guard: GroupGuard) -> None:
    """Register admin/user group commands on a Kurigram client.

    Commands: /warn /unwarn /mute /unmute /ban /unban /kick (reply to
    the target), /filter /stop, /note /notes /delnote, /rules
    /setrules, /setwelcome, /captcha on|off, /antilink on|off.
    """
    from pyrogram import filters

    manager = guard.manager

    async def require_admin(client, message) -> bool:
        if await is_admin(client, message.chat.id, message.from_user.id):
            return True
        await message.reply("الأمر ده للمشرفين بس.")
        return False

    @app.on_message(filters.command(["warn", "تحذير"]) & filters.group)
    async def warn_command(client, message):
        if not await require_admin(client, message):
            return
        target = _target_user(message)
        if target is None:
            await message.reply("رد على رسالة العضو اللي عايز تحذّره.")
            return
        reason = " ".join(message.command[1:]) if message.command else ""
        result = manager.add_warn(message.chat.id, target.id, reason)
        if result.action == "mute":
            settings = manager.settings(message.chat.id)
            await mute_user(client, message.chat.id, target.id, seconds=settings.mute_seconds)
            await message.reply(f"{target.first_name} اتكتم بعد {result.count} تحذيرات.")
        elif result.action == "ban":
            await ban_user(client, message.chat.id, target.id)
            await message.reply(f"{target.first_name} اتحظر بعد {result.count} تحذيرات.")
        else:
            await message.reply(f"تحذير {result.count}/{result.limit} لـ {target.first_name}.")

    @app.on_message(filters.command(["unwarn"]) & filters.group)
    async def unwarn_command(client, message):
        if not await require_admin(client, message):
            return
        target = _target_user(message)
        if target is None:
            await message.reply("رد على رسالة العضو.")
            return
        count = manager.remove_warn(message.chat.id, target.id)
        await message.reply(f"بقى عند {target.first_name} {count} تحذيرات.")

    @app.on_message(filters.command(["mute", "كتم"]) & filters.group)
    async def mute_command(client, message):
        if not await require_admin(client, message):
            return
        target = _target_user(message)
        if target is None:
            await message.reply("رد على رسالة العضو اللي عايز تكتمه.")
            return
        settings = manager.settings(message.chat.id)
        await mute_user(client, message.chat.id, target.id, seconds=settings.mute_seconds)
        await message.reply(f"{target.first_name} اتكتم.")

    @app.on_message(filters.command(["unmute"]) & filters.group)
    async def unmute_command(client, message):
        if not await require_admin(client, message):
            return
        target = _target_user(message)
        if target is None:
            await message.reply("رد على رسالة العضو.")
            return
        await unmute_user(client, message.chat.id, target.id)
        await message.reply(f"{target.first_name} رجع يقدر يتكلم.")

    @app.on_message(filters.command(["ban", "حظر"]) & filters.group)
    async def ban_command(client, message):
        if not await require_admin(client, message):
            return
        target = _target_user(message)
        if target is None:
            await message.reply("رد على رسالة العضو اللي عايز تحظره.")
            return
        await ban_user(client, message.chat.id, target.id)
        await message.reply(f"{target.first_name} اتحظر.")

    @app.on_message(filters.command(["unban"]) & filters.group)
    async def unban_command(client, message):
        if not await require_admin(client, message):
            return
        target = _target_user(message)
        if target is None:
            await message.reply("رد على رسالة العضو.")
            return
        await unban_user(client, message.chat.id, target.id)
        await message.reply(f"{target.first_name} اتفك حظره.")

    @app.on_message(filters.command(["kick", "طرد"]) & filters.group)
    async def kick_command(client, message):
        if not await require_admin(client, message):
            return
        target = _target_user(message)
        if target is None:
            await message.reply("رد على رسالة العضو اللي عايز تطرده.")
            return
        await kick_user(client, message.chat.id, target.id)
        await message.reply(f"{target.first_name} اتطرد.")

    @app.on_message(filters.command(["filter"]) & filters.group)
    async def filter_command(client, message):
        if not await require_admin(client, message):
            return
        parts = (message.text or "").split(maxsplit=2)
        if len(parts) < 3:
            await message.reply("الاستخدام: /filter الكلمة الرد")
            return
        manager.add_filter(message.chat.id, parts[1], parts[2])
        await message.reply(f"اتحفظ فلتر: {parts[1]}")

    @app.on_message(filters.command(["stop"]) & filters.group)
    async def stop_filter_command(client, message):
        if not await require_admin(client, message):
            return
        parts = (message.text or "").split(maxsplit=1)
        if len(parts) < 2 or not manager.remove_filter(message.chat.id, parts[1]):
            await message.reply("مفيش فلتر بالاسم ده.")
            return
        await message.reply("اتشال الفلتر.")

    @app.on_message(filters.command(["note"]) & filters.group)
    async def note_command(client, message):
        if not await require_admin(client, message):
            return
        parts = (message.text or "").split(maxsplit=2)
        if len(parts) < 3:
            await message.reply("الاستخدام: /note الاسم النص")
            return
        manager.set_note(message.chat.id, parts[1], parts[2])
        await message.reply(f"اتحفظت ملاحظة: {parts[1]} (تتنادى بـ #{parts[1]})")

    @app.on_message(filters.command(["notes"]) & filters.group)
    async def notes_command(client, message):
        names = manager.note_names(message.chat.id)
        await message.reply(
            "الملاحظات: " + "، ".join(f"#{name}" for name in names)
            if names
            else "مفيش ملاحظات لسه."
        )

    @app.on_message(filters.command(["delnote"]) & filters.group)
    async def delnote_command(client, message):
        if not await require_admin(client, message):
            return
        parts = (message.text or "").split(maxsplit=1)
        if len(parts) < 2 or not manager.delete_note(message.chat.id, parts[1]):
            await message.reply("مفيش ملاحظة بالاسم ده.")
            return
        await message.reply("اتمسحت الملاحظة.")

    @app.on_message(filters.command(["rules", "القوانين"]) & filters.group)
    async def rules_command(client, message):
        rules = manager.settings(message.chat.id).rules_text
        await message.reply(rules or "لسه مفيش قوانين مكتوبة للجروب ده.")

    @app.on_message(filters.command(["setrules"]) & filters.group)
    async def setrules_command(client, message):
        if not await require_admin(client, message):
            return
        parts = (message.text or "").split(maxsplit=1)
        if len(parts) < 2:
            await message.reply("الاستخدام: /setrules نص القوانين")
            return
        manager.settings(message.chat.id).rules_text = parts[1]
        manager.save_settings(message.chat.id)
        await message.reply("اتحفظت القوانين.")

    @app.on_message(filters.command(["setwelcome"]) & filters.group)
    async def setwelcome_command(client, message):
        if not await require_admin(client, message):
            return
        parts = (message.text or "").split(maxsplit=1)
        if len(parts) < 2:
            await message.reply("الاستخدام: /setwelcome نص الترحيب وفيه {name} و {chat}")
            return
        manager.settings(message.chat.id).welcome_text = parts[1]
        manager.save_settings(message.chat.id)
        await message.reply("اتحفظ نص الترحيب.")

    @app.on_message(filters.command(["captcha"]) & filters.group)
    async def captcha_command(client, message):
        if not await require_admin(client, message):
            return
        arg = (message.command[1].lower() if message.command and len(message.command) > 1 else "")
        settings = manager.settings(message.chat.id)
        settings.captcha_enabled = arg in {"on", "تشغيل"}
        manager.save_settings(message.chat.id)
        await message.reply(
            "الكابتشا اشتغلت للأعضاء الجداد." if settings.captcha_enabled else "الكابتشا اتقفلت."
        )

    @app.on_message(filters.command(["antilink"]) & filters.group)
    async def antilink_command(client, message):
        if not await require_admin(client, message):
            return
        arg = (message.command[1].lower() if message.command and len(message.command) > 1 else "")
        settings = manager.settings(message.chat.id)
        settings.anti_link = arg in {"on", "تشغيل"}
        manager.save_settings(message.chat.id)
        await message.reply(
            "منع الروابط اشتغل." if settings.anti_link else "منع الروابط اتقفل."
        )
