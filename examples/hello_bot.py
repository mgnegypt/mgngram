"""أبسط بوت MGNGRAM: أمر /start مع أزرار إنلاين.

التشغيل:
    API_ID=... API_HASH=... BOT_TOKEN=... python examples/hello_bot.py
"""

import os

from mgngram import Client, Keyboard, filters

app = Client(
    "hello_bot",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)


@app.on_message(filters.command("start"))
async def start(client, message):
    markup = (
        Keyboard()
        .button("تشغيل", callback_data="play")
        .button("إيقاف", callback_data="stop")
        .row()
        .button("ريبو MGNGRAM", url="https://github.com/mgnegypt/mgngram")
        .build()
    )
    await message.reply("أهلًا بيك في MGNGRAM", reply_markup=markup)


if __name__ == "__main__":
    app.run()
