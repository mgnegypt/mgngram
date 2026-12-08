<p align="center">
  <img src="docs/assets/logo.png" alt="MGNGRAM logo" width="180">
</p>

<h1 align="center">MGNGRAM</h1>

<p align="center">
  مكتبة عربية أولًا لبناء بوتات تيليجرام، مبنية على
  <a href="https://github.com/kurigram-org/kurigram">Kurigram</a>
  — فورك Pyrogram النشط اللي بيدعم أحدث مزايا تيليجرام عبر بروتوكول MTProto.
</p>

<p align="center">
  <a href="https://github.com/mgnegypt/mgngram/actions/workflows/ci.yml"><img src="https://github.com/mgnegypt/mgngram/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/mgnegypt/mgngram/releases"><img src="https://img.shields.io/github/v/release/mgnegypt/mgngram" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-LGPL--3.0--or--later-green" alt="License"></a>
  <img src="https://img.shields.io/badge/python-3.10%2B-blue" alt="Python">
  <img src="https://img.shields.io/badge/Kurigram-v2.2.28%20pinned-orange" alt="Kurigram pinned">
</p>

Kurigram هي محرك الاتصال بتيليجرام. MGNGRAM هي الطبقة اللي فوقه:
الأدوات اللي مطوّر البوت بيحتاجها فعلًا، جاهزة ومختبَرة، بدل ما كل
واحد يبنيها من الصفر ويقع في نفس المشاكل. أي كود Kurigram / Pyrogram
قديم بيشتغل زي ما هو، لأن الأساس نفسه موجود تحت:
`from pyrogram import Client, filters`.

## التثبيت

التوزيع من GitHub فقط، بقرار صريح: مفيش نسخة PyPI من MGNGRAM.

```bash
# الأساس
pip install git+https://github.com/mgnegypt/mgngram.git@v0.9.0

# مع أدوات الميديا والموسيقى
pip install "mgngram[media] @ git+https://github.com/mgnegypt/mgngram.git@v0.9.0"

# مع Redis وPostgres للتخزين
pip install "mgngram[storage] @ git+https://github.com/mgnegypt/mgngram.git@v0.9.0"
```

Kurigram نفسها بتتثبت تلقائيًا من ريبوها الرسمي عند الإصدار المثبّت
**v2.2.28** بالضبط، عشان مصدر المكتبة يبقى معروف دايمًا. اتأكد في
أي وقت:

```bash
mgngram doctor        # الإصدارات + فحص التوافق
mgngram check         # كل دالة بنعتمد عليها موجودة في Kurigram؟
mgngram update-check  # نزل إصدار Kurigram أحدث؟
```

## بداية سريعة

مشروع بوت جاهز بأمر واحد:

```bash
mgngram new music-bot my-bot   # أو group-bot أو ai-bot أو basic-bot
cd my-bot
pip install -r requirements.txt
cp .env.example .env           # املأ API_ID و API_HASH و BOT_TOKEN
python bot.py
```

أو من الصفر:

```python
import os

from mgngram import Client, Keyboard, SpamGuard, filters, protect

app = Client(
    "my_bot",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)
guard = SpamGuard()


@app.on_message(filters.command(["start", "ابدأ"]))
@protect(guard)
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

## الميزات

### التوافق والحماية

- **فحص توافق Kurigram** — `mgngram check` بيتحقق إن كل دالة بنعتمد
  عليها موجودة بنفس التوقيع، و`update-check` بينبّهك لإصدار أحدث
  قبل ما أي حاجة تقع.
- **بدائل للدوال المحذوفة** — مثلًا `get_profile_photos` اتشالت في
  Kurigram 2.2.28؛ هنا صورة البروفايل بدالة واحدة شغالة:
  `get_profile_photo_file_id`.
- **حماية سبام** — `SpamGuard` وديكوريتور `protect` بحد سرعة لكل
  مستخدم وشات وكشف رسائل متكررة.
- **FloodWait** — `call_with_flood_wait` بيستنى المدة اللي تيليجرام
  طلبها وبيعاود، بسقف أمان.
- **أخطاء مفهومة** — `explain_error` و`friendly_errors` بعربي واضح
  أو إنجليزي، مع حفظ النص الأصلي.
- **كاش** — `UserCache` للمستخدمين وصور البروفايل بمدة صلاحية.

### الميديا والموسيقى

بحث وتحميل يوتيوب بـ yt-dlp، جلب صور المستخدم والشات بالتوازي مع
البحث، كروت أغاني مرسومة بقالبين (`tray` و`glass`) بدعم عربي كامل
وخطوط Cairo، وطابور تشغيل لكل شات مع أزرار تحكم عربية. وكمان:
منزّل سوشيال (تيك توك وإنستجرام وإكس ويوتيوب وفيسبوك وريديت)،
صانع ملصقات من صورة أو نص، كروت ترحيب وإحصائيات واقتباس، وألعاب
جروبات (مسابقات أسئلة ونقاط ولوحة صدارة ونرد).

### إدارة الجروبات

ترحيب بمتغيرات `{name}` و`{chat}`، كابتشا حسابية بأزرار للأعضاء
الجداد، منع روابط وكلمات ممنوعة، تحذيرات بتتصعّد لكتم أو حظر،
فلاتر وملاحظات `#اسم` وقوانين، و17 أمر مشرف جاهز بالعربي
والإنجليزي. المشرفين عمرهم ما بيتمسّوا بأي إجراء. وحزمة نمو:
اشتراك إجباري في قناة، حماية من هجمات الانضمام، نقاط ومستويات
XP بلوحة صدارة، حظر عام مشترك بين الجروبات، سجل إشراف لقناة
خاصة، ترحيب بكارت مرسوم وزر قبول قوانين، ورسالة وداع.

### التخزين واللغات والإذاعة

إعدادات وتحذيرات دائمة في SQLite (من غير مكتبات زيادة) أو Redis أو
Postgres، ترجمة عربي/إنجليزي مدمجة مع أسماء أوامر باللغتين وتفضيل
لغة لكل مستخدم وشات، وإذاعة آمنة بمعدل محدود وتقرير وصول كامل.

### أدوات المطوّر

قوالب مشاريع جاهزة بـ `mgngram new` (مع Dockerfile وdocker-compose
ووحدة systemd)، حالة محادثة FSM دائمة التخزين، ميدلوير
(تسجيل/خنق/أخطاء/قياس)، ونظام إضافات بعزل أخطاء. وتشغيل: مجدول
مهام دورية ويومية، إحصائيات مستخدمين وشاتات، تنبيه أخطاء لشات
الأدمن، نقطة صحة HTTP لمنصات النشر، تشغيل أكتر من بوت في عملية
واحدة، ونسخ احتياطي واستعادة بأوامر `mgngram backup` و
`mgngram restore`.

## التوثيق والأمثلة

| الملف | فيه إيه |
| --- | --- |
| [docs/GUIDE.md](docs/GUIDE.md) | دليل المطوّر الكامل بالعربي |
| [docs/EXAMPLES.md](docs/EXAMPLES.md) | معرض الأمثلة الجاهزة للتشغيل |
| [docs/ROADMAP.md](docs/ROADMAP.md) | خطة المراحل وحالتها |
| [docs/UPSTREAM.md](docs/UPSTREAM.md) | تثبيت إصدار Kurigram وطريقة تحديثه |
| [CHANGELOG.md](CHANGELOG.md) | سجل التغييرات لكل إصدار |
| [CONTRIBUTING.md](CONTRIBUTING.md) | إزاي تساهم |

أمثلة جاهزة في مجلد `examples/`: بوت أساسي، صورة بروفايل، بوت
محمي، بوت موسيقى كامل، بوت إدارة جروبات، تخزين مع إذاعة، وبوت
ميديا (تنزيل سوشيال وملصقات ومسابقات)، بوت نمو جروبات، وبوت تشغيل.

## English summary

MGNGRAM is an Arabic-first Telegram bot framework built on
[Kurigram](https://github.com/kurigram-org/kurigram), the actively
maintained Pyrogram fork (MTProto). Kurigram is the connection
engine; MGNGRAM adds the tested layer bot builders need: upstream
compatibility checks and helpers, spam protection, flood-wait aware
retries, media/music tooling with drawn song cards, group management,
persistent storage (SQLite/Redis/Postgres), Arabic/English i18n, safe
broadcast, FSM, middleware, plugins and project scaffolding.
Distribution is GitHub only, by decision: there is no PyPI package.
Kurigram is pinned to its official repository at tag **v2.2.28**.

## الترخيص والفضل

MGNGRAM مرخّصة تحت [LGPL-3.0-or-later](LICENSE)، نفس ترخيص
Kurigram اللي بتعتمد عليها. MGNGRAM مبنية على Kurigram، وKurigram
مبنية على Pyrogram، ونسبة المكونات الخارجية في [NOTICE](NOTICE).
المشروع غير تابع لتيليجرام ولا لفريق Kurigram.
