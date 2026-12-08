<p align="center">
  <img src="docs/assets/logo.png" alt="MGNGRAM" width="160">
</p>

# MGNGRAM

مكتبة عربية أولًا لبناء بوتات تيليجرام، مبنية على
[Kurigram](https://github.com/kurigram-org/kurigram) — فورك Pyrogram النشط
اللي بيدعم أحدث مزايا تيليجرام عبر بروتوكول MTProto.

Kurigram هي محرك الاتصال بتيليجرام. MGNGRAM هي الطبقة اللي فوقه:
الأدوات اللي مطوّر البوت بيحتاجها فعلًا، جاهزة ومختبَرة، بدل ما كل
واحد يبنيها من الصفر ويقع في نفس المشاكل.

## الحالة

الإصدار **0.6.0** بيضيف أدوات المطوّر فوق التخزين وإدارة الجروبات والميديا: هيكل
المكتبة، تثبيت Kurigram من الريبو الرسمي بإصدار محدد ومعروف، وأدوات
حقيقية مختبَرة:

- **توافق مع تغييرات Kurigram** — مثلًا `get_profile_photos` اتشالت في
  Kurigram 2.2.28؛ في MGNGRAM بتجيب صورة البروفايل بدالة واحدة شغالة
  ومختبَرة: `get_profile_photo_file_id` و`download_profile_photo`.
- **إعادة محاولة واعية بـ FloodWait** — `call_with_flood_wait` بتستنى
  المدة اللي تيليجرام طلبها وبتعيد، بسقف أمان عشان البوت ميعلّقش.
- **بانِي أزرار إنلاين** — `Keyboard` بسلسلة واحدة، مع تحقق من كل زرار
  وحد الـ 64 بايت للـ callback data.
- **أداة فحص** — `mgngram doctor` بتقولك إصدار MGNGRAM وإصدار Kurigram
  المثبّت، وهل هو نفس الإصدار المثبّت عليه الشغل ولا لأ.
- **فاحص توافق وتحديثات** — `mgngram check` بيتحقق إن كل دالة بنعتمد
  عليها موجودة في Kurigram المثبّتة بنفس التوقيع، و`mgngram update-check`
  بيقولك لو نزل إصدار Kurigram أحدث من المثبّت، قبل ما أي حاجة تقع.
- **حد سرعة وحماية سبام** — `SpamGuard` وديكوريتور `protect` بحد لكل
  مستخدم وشات وكشف الرسائل المتكررة، فالفلوود ما يوصلش لمنطق البوت.
- **أخطاء مفهومة** — `explain_error` و`friendly_errors` بيترجموا أخطاء
  تيليجرام الخام لعربي (أو إنجليزي) واضح، مع حفظ النص الأصلي.
- **كاش مستخدمين وصور** — `UserCache` بيخزن نتائج `get_users` وصور
  البروفايل بمدة صلاحية، فالطلبات ما تتكررش على الفاضي.
- **ميديا وموسيقى** (`pip install "mgngram[media]"`) — بحث وتحميل
  يوتيوب بـ yt-dlp، وجلب الصور بالتوازي مع البحث، وكروت أغاني مرسومة
  بقالبين (`tray` و`glass`) بدعم عربي وخطوط Cairo، وطابور تشغيل لكل
  شات مع أزرار تحكم عربية (السابق/التالي/إيقاف/خلط/تكرار).
- **إدارة جروبات** — ترحيب بمتغيرات `{name}` و`{chat}`، كابتشا حسابية
  بأزرار للأعضاء الجداد (رسائلهم بتتمسح لحد ما يجاوبوا)، منع روابط
  وكلمات ممنوعة مع تحذيرات بتتصعّد لكتم أو حظر، فلاتر كلمات وملاحظات
  `#اسم` وقوانين، و17 أمر مشرف جاهز (`/warn` `/mute` `/ban` `/kick`
  `/filter` `/note` `/captcha on` `/antilink on` وغيرهم). كل ميزة
  بتتفعّل من إعدادات الشات، والمشرفين عمرهم ما بيتمسّوا.
- **تخزين دائم ولغات وإذاعة** — إعدادات الجروبات والتحذيرات بتتحفظ
  في SQLite (من غير أي مكتبات زيادة) أو Redis أو Postgres وبتفضل
  بعد إعادة التشغيل، وترجمة عربي/إنجليزي مدمجة مع أسماء أوامر
  باللغتين وتفضيل لغة لكل مستخدم وشات، وإذاعة آمنة بمعدل محدود
  وانتظار FloodWait وتقرير وصول كامل.
- **أدوات مطوّر** — `mgngram new music-bot my-bot` بيولّد مشروع بوت
  جاهز (قوالب موسيقى وجروبات وذكاء اصطناعي وأساسي)، وحالة محادثة
  FSM دائمة التخزين، وميدلوير (تسجيل/خنق/أخطاء/قياس)، ونظام
  إضافات بعزل أخطاء. الدليل الكامل في [docs/GUIDE.md](docs/GUIDE.md)
  ومعرض الأمثلة في [docs/EXAMPLES.md](docs/EXAMPLES.md).

الخطة الكاملة في [docs/ROADMAP.md](docs/ROADMAP.md)، وطريقة متابعة
إصدارات Kurigram وتحديثها في [docs/UPSTREAM.md](docs/UPSTREAM.md).

## التثبيت

```bash
pip install git+https://github.com/mgnegypt/mgngram.git
```

ده بيثبّت Kurigram تلقائيًا من ريبوها الرسمي عند الإصدار المثبّت
**v2.2.28** بالضبط عشان مصدر المكتبة يبقى معروف دايمًا. التوزيع
من GitHub فقط، بقرار صريح: مفيش نسخة PyPI من MGNGRAM.

## مثال سريع

```python
import os

from mgngram import Client, Keyboard, filters

app = Client(
    "my_bot",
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
        .build()
    )
    await message.reply("أهلًا بيك في MGNGRAM", reply_markup=markup)


app.run()
```

أي كود Kurigram / Pyrogram قديم بيشتغل زي ما هو، لأن الأساس نفسه
موجود تحت: `from pyrogram import Client, filters`.

## English summary

MGNGRAM is an Arabic-first Telegram bot framework built on
[Kurigram](https://github.com/kurigram-org/kurigram) (the actively
maintained Pyrogram fork, MTProto). Kurigram is the connection engine;
MGNGRAM adds the tested layer bot builders need: compatibility helpers
for upstream API changes, flood-wait aware retries, a fluent inline
keyboard builder, and a `mgngram doctor` version check. Kurigram is
pinned to the official repository at tag **v2.2.28**, never installed
from a package index. See [docs/ROADMAP.md](docs/ROADMAP.md).

## الترخيص والفضل

MGNGRAM مبنية على Kurigram، وKurigram مبنية على Pyrogram، وكلاهما تحت
رخصة LGPL-3.0. التفاصيل في [NOTICE](NOTICE). المشروع غير تابع لتيليجرام
ولا لفريق Kurigram.

## الترخيص

MGNGRAM مرخّصة تحت [LGPL-3.0-or-later](LICENSE)، نفس ترخيص
Kurigram اللي بتعتمد عليها. نسبة المكونات الخارجية في
[NOTICE](NOTICE). المساهمة مرحّب بيها، شوف
[CONTRIBUTING.md](CONTRIBUTING.md).
