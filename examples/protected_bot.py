"""بوت محمي: حد سرعة لكل مستخدم، منع تكرار، وأخطاء بالعربي.

التشغيل:
    API_ID=... API_HASH=... BOT_TOKEN=... python examples/protected_bot.py
"""

import os

from mgngram import Client, SpamGuard, UserCache, filters, friendly_errors, protect

app = Client(
    "protected_bot",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)
guard = SpamGuard(user_limit=20, user_window=60, duplicate_limit=3)
users = UserCache(app, ttl=3600)


@app.on_message(filters.command("photo"))
@protect(guard)
@friendly_errors()
async def photo(client, message):
    file_id = await users.get_photo_file_id(message.from_user.id)
    if file_id is None:
        await message.reply("مالكش صورة بروفايل.")
        return
    await message.reply_photo(file_id)


if __name__ == "__main__":
    app.run()
