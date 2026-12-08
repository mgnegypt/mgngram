"""بوت تشغيل بـ MGNGRAM: جدولة وإحصائيات وتنبيه أخطاء وصحة.

- رسالة يومية مجدولة وفحص دوري.
- إحصائيات مستخدمين وشاتات بتتحفظ في SQLite.
- أي خطأ في هاندلر يوصل لشات الأدمن (ADMIN_CHAT_ID).
- نقطة صحة HTTP على المنفذ 8080 لمنصات النشر.
- نسخة احتياطية: mgngram backup --db mgngram.db
"""

import asyncio
import os

from mgngram import (
    Client,
    ErrorAlerter,
    ErrorMiddleware,
    HealthServer,
    Scheduler,
    SQLiteStorage,
    StatsTracker,
    apply_middleware,
    filters,
)

app = Client(
    "ops_bot",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)
storage = SQLiteStorage("mgngram.db")
stats = StatsTracker(storage)
alerter = ErrorAlerter(app, int(os.environ["ADMIN_CHAT_ID"]))
scheduler = Scheduler()


async def daily_report():
    summary = stats.summary()
    await app.send_message(
        int(os.environ["ADMIN_CHAT_ID"]),
        f"تقرير يومي: {summary['users']} مستخدم، "
        f"{summary['chats']} شات، نشاط النهارده {summary['today']}.",
    )


scheduler.daily("daily-report", 9, 0, daily_report)


async def start_handler(client, message):
    stats.record(message.from_user.id, message.chat.id)
    await message.reply("أهلًا. البوت شغال وبيتابع إحصائياته.")


app.on_message(filters.command(["start", "ابدأ"]))(
    apply_middleware(
        start_handler, [alerter.middleware(context="start"), ErrorMiddleware()]
    )
)


async def main():
    health = HealthServer(stats=stats)
    await health.start(port=int(os.environ.get("PORT", "8080")))
    asyncio.create_task(scheduler.run())
    await app.start()
    from pyrogram import idle

    await idle()
    await app.stop()
    await health.stop()


if __name__ == "__main__":
    asyncio.run(main())
