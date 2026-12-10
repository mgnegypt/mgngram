<p align="center">
  <img src="docs/assets/logo.png" alt="MGNGRAM logo" width="180">
</p>

<h1 align="center">MGNGRAM</h1>

<p align="center">
  مكتبة تحميل سهلة فوق <a href="https://github.com/kurigram-org/kurigram">Kurigram</a>:
  يوتيوب ويوتيوب لايف وتيك توك وفيسبوك وإنستجرام وسبوتيفاي وساوندكلاود
  بواجهة واحدة، ودمجها في بوت تيليجرام بسطر واحد.
</p>

<p align="center">
  <a href="https://github.com/mgnegypt/mgngram/actions/workflows/ci.yml"><img src="https://github.com/mgnegypt/mgngram/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/mgnegypt/mgngram/releases"><img src="https://img.shields.io/github/v/release/mgnegypt/mgngram" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-LGPL--3.0--or--later-green" alt="License"></a>
  <img src="https://img.shields.io/badge/python-3.10%2B-blue" alt="Python">
  <img src="https://img.shields.io/badge/Kurigram-v2.2.28%20pinned-orange" alt="Kurigram pinned">
</p>

Kurigram هي محرك MTProto. MGNGRAM طبقة تحميل خفيفة فوقه: خد منها
اللي تحتاجه وسيب الباقي، وكل كود Kurigram/Pyrogram القديم بيشتغل
زي ما هو.

## التثبيت

التوزيع من GitHub فقط، بقرار صريح: مفيش نسخة PyPI.

```bash
pip install "mgngram[media] @ git+https://github.com/mgnegypt/mgngram.git@v1.4.0"
```

## الاستخدام

### تحميل مباشر

```python
from mgngram import Downloader

dl = Downloader("downloads")

info = dl.probe(url)                    # عنوان ومدة وناشر، من غير تحميل
result = dl.download(url)               # أفضل فيديو
result = dl.download(url, quality="720")
result = dl.download(url, audio=True)   # صوت بس، والغلاف مدموج في الملف
result = await dl.download_async(url)   # نسخة async
```

### بوت تيليجرام في سطر

```python
import os
from mgngram import Client, Downloader, filters, send_download

app = Client(
    "my_bot",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)
dl = Downloader("downloads")

@app.on_message(filters.text)
async def handler(client, message):
    await send_download(client, message, message.text, downloader=dl)

app.run()
```

`send_download` بينزّل ويبعت الملف بالنوع الصح (فيديو/صوت/مستند)
مع كابشن فيه العنوان والناشر والمدة والمشاهدات واللايكات، وبيعرض تقدم التحميل في رسالة
حالة بتتعدل كل شوية.

### يوتيوب لايف

```python
# تسجيل 60 ثانية من بث مباشر
result = dl.download(live_url, live_duration=60)

# من بداية البث لو المنصة تسمح
result = dl.download(live_url, live_from_start=True)
```

### سبوتيفاي

سبوتيفاي ما عندوش تحميل ملفات مباشر، فالأغنية بتتطابق على يوتيوب
بالعنوان والفنان وتتنزل صوت، زي ما spotDL بيعمل. البلاي ليست
والألبوم بيتنزلوا أغنية أغنية:

```python
result = dl.download("https://open.spotify.com/track/...")
results = dl.download_playlist("https://open.spotify.com/playlist/...", limit=20)
```

الصوت بيتبعت وصورة الغلاف مدموجة جواه نفسه (attached picture)،
فبتظهر في تيليجرام ومشغلات الموسيقى. عطّلها بـ `embed_cover=False`.

كل المنصات، بما فيها يوتيوب، على yt-dlp بس. على سيرفرات
الداتا سنتر يوتيوب بيوقف عند حائط البوت، فمحتاج ملف كوكيز
(`cookies_file` أو `YOUTUBE_COOKIES_FILE`) و/أو مزود PO Token
من bgutil (`YOUTUBE_POT_PROVIDER_URL`).

في البوتات: `/video` للفيديو و`/audio` للصوت، والمستخدم يختار
حسب ما يحب، خصوصًا في يوتيوب وفيسبوك وإنستجرام وتيك توك.

### تقدم التحميل والكوكيز

```python
dl = Downloader("downloads", cookies_file="cookies.txt")  # لإنستجرام/فيسبوك الخاص
result = dl.download(url, on_progress=lambda p: print(p.percent))
```

### سطر الأوامر

```bash
mgngram download <url> --quality 720
mgngram download <url> --audio
mgngram download <live-url> --live-duration 60
mgngram probe <url>
mgngram doctor   # فحص إصدار Kurigram المثبّت والتوافق
```

## المنصات

| المنصة | فيديو | صوت | ملاحظات |
| --- | --- | --- | --- |
| YouTube | نعم | نعم | جودات 360 لحد أفضل جودة |
| YouTube Live | نعم | نعم | تسجيل بمدة أو من البداية |
| TikTok | نعم | نعم | |
| Facebook | نعم | نعم | المحتوى الخاص محتاج كوكيز |
| Instagram | نعم | نعم | المحتوى الخاص محتاج كوكيز |
| Spotify | — | نعم | مطابقة على يوتيوب بالعنوان والفنان |
| SoundCloud | — | نعم | |

## اللي فضل من الأساس

- `Client` و`filters` من Kurigram زي ما هما.
- `call_with_flood_wait` لانتظار FloodWait وإعادة المحاولة.
- `explain_error` و`friendly_errors` أخطاء بالعربي أو الإنجليزي.
- `Keyboard` بانِي أزرار إنلاين.
- `mgngram doctor/check/update-check` فحص توافق Kurigram المثبّت
  على تاج معروف من الريبو الرسمي.

مثال بوت كامل في [examples/downloader_bot.py](examples/downloader_bot.py)،
وخطة المكتبة في [docs/ROADMAP.md](docs/ROADMAP.md)، وطريقة تحديث
Kurigram في [docs/UPSTREAM.md](docs/UPSTREAM.md).

## English summary

MGNGRAM is an easy media-download library on top of
[Kurigram](https://github.com/kurigram-org/kurigram) (MTProto):
YouTube, YouTube Live, TikTok, Facebook, Instagram, Spotify and
SoundCloud behind one `Downloader` API, plus one-call Telegram
sending with progress. Spotify tracks are matched on YouTube by
title and artist. Distribution is GitHub only, by decision; there
is no PyPI package. Kurigram is pinned to its official repository
at tag **v2.2.28**.

## الترخيص والفضل

MGNGRAM مرخّصة تحت [LGPL-3.0-or-later](LICENSE)، نفس ترخيص
Kurigram اللي بتعتمد عليها. نسبة المكونات الخارجية في
[NOTICE](NOTICE). المشروع غير تابع لتيليجرام ولا لفريق Kurigram
ولا لأي منصة تحميل.
