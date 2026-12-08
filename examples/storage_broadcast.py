"""تخزين دائم + لغات + إذاعة آمنة.

التشغيل:
    API_ID=... API_HASH=... BOT_TOKEN=... python examples/storage_broadcast.py

إعدادات الجروبات والتحذيرات بتتحفظ في SQLite وبتفضل بعد إعادة
التشغيل. أمر /broadcast للمشرفين بيبعت لكل الشاتات المعروفة
بمعدل آمن وبيرد بتقرير وصول.
"""

import os

from mgngram import (
    Client,
    GroupGuard,
    GroupManager,
    GroupSettings,
    LanguageStore,
    SQLiteStorage,
    Translator,
    broadcast,
    filters,
    is_admin,
    register_group_commands,
)

app = Client(
    "storage_bot",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)

storage = SQLiteStorage("mgngram.db")
manager = GroupManager(
    defaults=GroupSettings(captcha_enabled=True, anti_link=True),
    storage=storage,
)
guard = GroupGuard(manager)
register_group_commands(app, guard)
languages = LanguageStore(storage)
translator = Translator()


@app.on_message(filters.command(["lang", "اللغة"]))
async def set_language(client, message):
    arg = message.command[1].lower() if message.command and len(message.command) > 1 else ""
    if arg not in {"ar", "en"}:
        await message.reply("الاستخدام: /lang ar أو /lang en")
        return
    languages.set_user_language(message.from_user.id, arg)
    await message.reply(translator.t("captcha_ok", arg))


@app.on_message(filters.command(["broadcast", "إذاعة"]) & filters.group)
async def broadcast_command(client, message):
    if not await is_admin(client, message.chat.id, message.from_user.id):
        await message.reply(translator.t("admin_only"))
        return
    parts = (message.text or "").split(maxsplit=1)
    if len(parts) < 2:
        await message.reply("الاستخدام: /broadcast نص الإذاعة")
        return
    chat_ids = [int(chat_id) for chat_id in storage.keys("group_settings")]
    report = await broadcast(client, chat_ids, parts[1], rate_per_second=20)
    await message.reply(
        f"الإذاعة خلصت: وصلت {report.sent}/{report.total}، "
        f"محظور {report.blocked}، فشل {report.failed}."
    )


@app.on_message(filters.new_chat_members & filters.group)
async def welcome(client, message):
    await guard.handle_new_members(client, message)


@app.on_callback_query()
async def captcha(client, callback):
    await guard.handle_captcha_callback(client, callback)


@app.on_message(filters.group & ~filters.service)
async def moderate(client, message):
    await guard.handle_message(client, message)


if __name__ == "__main__":
    app.run()
