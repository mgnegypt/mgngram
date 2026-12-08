"""بوت نمو جروبات بـ MGNGRAM.

اشتراك إجباري + حماية هجوم + نقاط ومستويات + حظر عام + سجل إشراف
+ ترحيب بكارت وزر قبول قوانين. ظبّط الإعدادات من أوامر المشرفين:
 /fsub @channel ، /raid on ، /setlog ، /fban بالرد على العضو.
"""

import os

from mgngram import (
    Client,
    FedBan,
    ForceSubscribeGate,
    GroupGuard,
    GroupManager,
    GroupSettings,
    ModLog,
    RaidDetector,
    SQLiteStorage,
    XPSystem,
    filters,
    register_group_commands,
    register_growth_commands,
)

app = Client(
    "growth_bot",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)
storage = SQLiteStorage("mgngram.db")
manager = GroupManager(
    defaults=GroupSettings(
        welcome_photo=True,
        goodbye_enabled=True,
        rules_accept_required=True,
        rules_text="القوانين: احترم الأعضاء، ممنوع الروابط والسبام.",
        raid_protection=True,
        xp_enabled=True,
        anti_link=True,
    ),
    storage=storage,
)
guard = GroupGuard(
    manager,
    force_subscribe=ForceSubscribeGate(),
    raid=RaidDetector(threshold=10, window=60, duration=600),
    xp=XPSystem(storage),
    fedban=FedBan(storage),
    modlog=ModLog(),
)
register_group_commands(app, guard)
register_growth_commands(app, guard)


@app.on_message(filters.new_chat_members & filters.group)
async def welcome(client, message):
    await guard.handle_new_members(client, message)


@app.on_message(filters.left_chat_member & filters.group)
async def goodbye(client, message):
    await guard.handle_left_member(client, message)


@app.on_callback_query()
async def callbacks(client, callback):
    if await guard.handle_growth_callback(client, callback):
        return
    await guard.handle_captcha_callback(client, callback)


@app.on_message(filters.group & ~filters.service)
async def moderate(client, message):
    await guard.handle_message(client, message)


if __name__ == "__main__":
    app.run()
