"""بوت موسيقى MGNGRAM: بحث يوتيوب + كارت + طابور + أزرار تحكم.

التثبيت:
    pip install "mgngram[media]"

التشغيل:
    API_ID=... API_HASH=... BOT_TOKEN=... python examples/music_bot.py
    MGNGAM_FONT_BOLD=fonts/Cairo-Bold.ttf MGNGAM_FONT_REGULAR=fonts/Cairo-Regular.ttf

الأمر:
    /play اسم الأغنية أو رابط يوتيوب

ملاحظة: الكارت والطابور والتحكم من MGNGRAM. تشغيل الصوت جوه
الـ voice chat محتاج مكتبة صوت زي py-tgcalls تتوصل على الطابور.
"""

import os

from mgngram import (
    Client,
    QueueManager,
    SpamGuard,
    UserCache,
    apply_control,
    controls_keyboard,
    fetch_now_playing,
    filters,
    friendly_errors,
    parse_control_callback,
    protect,
)

app = Client(
    "music_bot",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)
guard = SpamGuard(user_limit=20, user_window=60, duplicate_limit=3)
users = UserCache(app, ttl=3600)
queues = QueueManager()


@app.on_message(filters.command("play"))
@protect(guard)
@friendly_errors()
async def play(client, message):
    query = " ".join(message.command[1:]) if message.command else ""
    if not query:
        await message.reply("اكتب اسم الأغنية أو الرابط بعد /play")
        return
    wait = await message.reply("...")
    try:
        now = await fetch_now_playing(client, message, query, user_cache=users)
        queue = queues.get(message.chat.id)
        position = queue.add(
            now.track,
            requested_by=message.from_user.id,
            requested_by_name=message.from_user.first_name or "",
        )
        caption = (
            "شغالة دلوقتي" if position == 0 else f"اتضافت في الطابور، رقم {position}"
        )
        await message.reply_photo(
            photo=now.card,
            caption=caption,
            reply_markup=controls_keyboard(queue).build(),
        )
    finally:
        await wait.delete()


@app.on_callback_query()
async def controls(client, callback):
    action = parse_control_callback(callback.data)
    if action is None:
        return
    queue = queues.get(callback.message.chat.id)
    confirmation = apply_control(queue, action)
    await callback.answer(confirmation)
    await callback.message.edit_reply_markup(
        reply_markup=controls_keyboard(queue).build()
    )


if __name__ == "__main__":
    app.run()
