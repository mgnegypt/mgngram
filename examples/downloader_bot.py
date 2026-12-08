"""بوت تحميل بـ MGNGRAM: ابعت أي رابط والبوت يرجّع الملف.

يدعم يوتيوب ويوتيوب لايف وتيك توك وفيسبوك وإنستجرام وسبوتيفاي
وساوندكلاود. أوامر: /video للفيديو، /audio للصوت بس مع الغلاف
مدموج، /live 60 لتسجيل 60 ثانية من بث مباشر، /probe للمعلومات.
"""

import os
import re

from mgngram import Client, Downloader, detect_platform, filters, send_download

app = Client(
    "downloader_bot",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)
downloader = Downloader("downloads")
URL_RE = re.compile(r"https?://\S+")


@app.on_message(filters.command(["start", "ابدأ"]))
async def start(client, message):
    await message.reply(
        "ابعت رابط يوتيوب أو تيك توك أو فيسبوك أو إنستجرام أو "
        "سبوتيفاي أو ساوندكلاود وهرجّع لك الملف.\n"
        "/video رابط — فيديو\n"
        "/audio رابط — صوت بس مع صورة الغلاف مدموجة\n"
        "/live 60 رابط — تسجيل 60 ثانية من بث مباشر\n"
        "/probe رابط — معلومات الرابط"
    )


@app.on_message(filters.command(["video", "فيديو"]))
async def video_command(client, message):
    match = URL_RE.search(message.text or "")
    if not match:
        await message.reply("ابعت الرابط بعد /video")
        return
    await send_download(
        client, message, match.group(0), downloader=downloader, audio=False
    )


@app.on_message(filters.command(["audio", "صوت"]))
async def audio_command(client, message):
    match = URL_RE.search(message.text or "")
    if not match:
        await message.reply("ابعت الرابط بعد /audio")
        return
    await send_download(
        client, message, match.group(0), downloader=downloader, audio=True
    )


@app.on_message(filters.command(["live", "لايف"]))
async def live_command(client, message):
    match = URL_RE.search(message.text or "")
    seconds = 60
    if message.command and len(message.command) > 1 and message.command[1].isdigit():
        seconds = int(message.command[1])
    if not match:
        await message.reply("الاستخدام: /live 60 رابط_البث")
        return
    await send_download(
        client, message, match.group(0),
        downloader=downloader, live_duration=seconds,
    )


@app.on_message(filters.command(["probe", "معلومات"]))
async def probe_command(client, message):
    match = URL_RE.search(message.text or "")
    if not match:
        await message.reply("ابعت الرابط بعد /probe")
        return
    info = await downloader.probe_async(match.group(0))
    await message.reply(
        f"المنصة: {info.platform}\nالعنوان: {info.title}\n"
        f"الناشر: {info.uploader}\nمباشر: {'أيوه' if info.is_live else 'لأ'}"
    )


@app.on_message(filters.text & filters.regex(r"https?://\S+"))
async def download_link(client, message):
    url = message.matches[0].group(0)
    if detect_platform(url) is None:
        return
    await send_download(client, message, url, downloader=downloader)


if __name__ == "__main__":
    app.run()
