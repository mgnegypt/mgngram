"""بوت إدارة جروبات MGNGRAM: ترحيب وكابتشا ومنع روابط وتحذيرات.

التشغيل:
    API_ID=... API_HASH=... BOT_TOKEN=... python examples/group_bot.py

البوت لازم يبقى مشرف في الجروب بصلاحيات الحذف والكتم والحظر.
أوامر المشرفين: /warn /mute /ban /kick /filter /note /setrules
/setwelcome /captcha on /antilink on (التفاصيل في README).
"""

import os

from mgngram import (
    Client,
    GroupGuard,
    GroupManager,
    GroupSettings,
    filters,
    register_group_commands,
)

app = Client(
    "group_bot",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)

manager = GroupManager(
    defaults=GroupSettings(
        welcome_text="أهلًا بيك يا {name} في {chat}، اقرا القوانين بـ /rules",
        captcha_enabled=True,
        anti_link=True,
        warn_limit=3,
        warn_action="mute",
    )
)
guard = GroupGuard(manager)
register_group_commands(app, guard)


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
