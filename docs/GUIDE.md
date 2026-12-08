# دليل MGNGRAM

MGNGRAM مكتبة عربية أولًا لبناء بوتات تيليجرام فوق
[Kurigram](https://github.com/kurigram-org/kurigram) (MTProto).
التوزيع من GitHub فقط، بقرار صريح: مفيش نسخة PyPI.

## التثبيت

```bash
pip install git+https://github.com/mgnegypt/mgngram.git
pip install "mgngram[media] @ git+https://github.com/mgnegypt/mgngram.git"
pip install "mgngram[storage] @ git+https://github.com/mgnegypt/mgngram.git"
```

Kurigram نفسها بتتثبت تلقائيًا من ريبوها الرسمي عند إصدار مثبّت
ومعروف. اتأكد في أي وقت:

```bash
mgngram doctor        # الإصدارات + فحص التوافق
mgngram check         # كل دالة بنعتمد عليها موجودة؟
mgngram update-check  # نزل Kurigram أحدث؟
```

## بداية سريعة

```bash
mgngram new music-bot my-bot
cd my-bot
pip install -r requirements.txt
cp .env.example .env
python bot.py
```

القوالب: `music-bot` و`group-bot` و`ai-bot` و`basic-bot`.

```python
import os
from mgngram import Client, Keyboard, filters

app = Client(
    "my_bot",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)

@app.on_message(filters.command(["start", "ابدأ"]))
async def start(client, message):
    markup = Keyboard().button("تشغيل", callback_data="play").build()
    await message.reply("أهلًا بيك", reply_markup=markup)

app.run()
```

أي كود Kurigram/Pyrogram قديم بيشتغل زي ما هو:
`from pyrogram import Client, filters`.

## الحماية والتوافق

- `SpamGuard` + ديكوريتور `protect`: حد سرعة لكل مستخدم وشات وكشف
  رسائل متكررة، والفلوود ما يوصلش لمنطق البوت.
- `call_with_flood_wait`: إعادة محاولة بانتظار FLOOD_WAIT بسقف أمان.
- `explain_error` و`friendly_errors`: أخطاء تيليجرام بعربي واضح.
- `get_profile_photo_file_id`: صورة البروفايل بالطريقة الشغالة بعد
  ما Kurigram شالت `get_profile_photos`.
- `UserCache`: كاش مستخدمين وصور بمدة صلاحية.

## الموسيقى

`fetch_now_playing` بيبحث في يوتيوب ويجيب صورة المستخدم والشات
بالتوازي ويرسم كارت الأغنية (قالب `tray` أو `glass`، خطوط Cairo من
`MGNGAM_FONT_BOLD` و`MGNGAM_FONT_REGULAR`). `PlayQueue` و
`QueueManager` بيديروا الطابور لكل شات، و`controls_keyboard` مع
`apply_control` أزرار التحكم العربية. تشغيل الصوت في الـ voice chat
محتاج مكتبة صوت زي py-tgcalls تتوصل على الطابور.

## إدارة الجروبات

`GroupManager` بإعدادات لكل شات: ترحيب بمتغيرات، كابتشا للأعضاء
الجداد، منع روابط وكلمات ممنوعة، تحذيرات بتتصعّد لكتم أو حظر،
فلاتر وملاحظات `#اسم` وقوانين. `register_group_commands` بيسجّل 17
أمر مشرف جاهز. المشرفين عمرهم ما بيتمسّوا بأي إجراء.

## التخزين

```python
from mgngram import GroupManager, SQLiteStorage

manager = GroupManager(storage=SQLiteStorage("mgngram.db"))
```

SQLite مدمجة من غير مكتبات زيادة. Redis وPostgres في إضافة
`mgngram[storage]`. الإعدادات والتحذيرات والفلاتر والملاحظات بتفضل
بعد إعادة التشغيل.

## اللغات

`Translator` بترجمة عربي/إنجليزي مدمجة ومفاتيح خاصة بيك،
`commands_for("warn")` بترجع `["warn", "تحذير"]`، و`LanguageStore`
بيحفظ لغة كل مستخدم وشات وبيكتشفها من لغة تيليجرام.

## الإذاعة

```python
report = await broadcast(client, chat_ids, "نص الإذاعة", rate_per_second=20)
print(report.sent, report.blocked, report.failed)
```

معدل محدود، انتظار FloodWait، وتقرير وصول كامل.

## حالة المحادثة والميدلوير والإضافات

```python
from mgngram import FSM, State

fsm = FSM(storage=SQLiteStorage("mgngram.db"))
fsm.set_state(chat_id, user_id, State("waiting_name"))
fsm.update_data(chat_id, user_id, name="محمود")
```

الميدلوير بيغلّف الهاندلرز: `LoggingMiddleware` و
`ThrottlingMiddleware` و`ErrorMiddleware` و`TimingMiddleware` مع
`apply_middleware` أو ديكوريتور `with_middleware`.

الإضافات ملفات بايثون فيها `register(app, context)`، و
`load_plugins(app, directory="plugins")` بيحمّلها بعزل أخطاء وتقرير
باللي نجح واللي فشل.

## تحديث Kurigram

الإجراء الكامل في [UPSTREAM.md](UPSTREAM.md). القاعدة: التاج ما
بيتحركش غير بعد قراءة ملاحظات الإصدار وفحص الدوال اللي بنعتمد
عليها وتشغيل الاختبارات.

## منزّل السوشيال والملصقات والكروت والألعاب

```python
from mgngram import download_social_async, make_sticker, make_text_sticker

result = await download_social_async(url, "downloads")  # تيك توك/إنستجرام/إكس/...
sticker = make_sticker(photo_bytes, caption="أهلًا")
text_sticker = make_text_sticker("نص الملصق")
```

كروت إضافية بنفس هوية كارت الأغنية: `render_welcome_card` و
`render_stats_card` و`render_quote_card`.

ألعاب الجروبات: `QuizEngine` بأسئلة واختيارات ونقاط، و
`Leaderboard` بيحفظ النقاط في أي تخزين، و`roll_dice` للنرد.
مثال كامل في `examples/media_bot.py`.

## نمو الجروبات

```python
from mgngram import (
    FedBan, ForceSubscribeGate, GroupGuard, GroupManager, GroupSettings,
    ModLog, RaidDetector, SQLiteStorage, XPSystem,
    register_growth_commands,
)

storage = SQLiteStorage("mgngram.db")
manager = GroupManager(
    defaults=GroupSettings(
        raid_protection=True, xp_enabled=True,
        welcome_photo=True, goodbye_enabled=True,
        rules_accept_required=True,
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
register_growth_commands(app, guard)
```

أوامر المشرفين: `/fsub @channel` للاشتراك الإجباري، `/raid on`
لحماية الهجوم، `/setlog` لسجل الإشراف، `/fban` بالرد على العضو
للحظر العام. الأعضاء: `/level` و`/topxp`. مثال كامل في
`examples/growth_bot.py`.

## التشغيل والنشر

```python
from mgngram import ErrorAlerter, HealthServer, Scheduler, StatsTracker

scheduler = Scheduler()
scheduler.daily("daily-report", 9, 0, daily_report)   # كل يوم 9 صباحًا
scheduler.every("cleanup", 3600, cleanup)             # كل ساعة
```

- `StatsTracker` بيعد المستخدمين والشاتات والنشاط اليومي في التخزين.
- `ErrorAlerter` بيبعت أخطاء الهاندلرز لشات الأدمن بخنق تكرار،
  وبيتركب كميدلوير.
- `HealthServer` نقطة صحة HTTP (`GET /health`) لمنصات النشر.
  بوتات MTProto ما بتستخدمش ويبهوك Bot API، فدي البديل الحقيقي.
- `run_bots([bot1, bot2])` بيشغّل أكتر من بوت في عملية واحدة.
- نسخ احتياطي: `mgngram backup --db mgngram.db` والاستعادة
  `mgngram restore --db mgngram.db`.
- قوالب `mgngram new` فيها Dockerfile وdocker-compose ووحدة
  systemd جاهزين. مثال كامل في `examples/ops_bot.py`.
