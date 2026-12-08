"""بوت ميديا بـ MGNGRAM: تنزيل سوشيال + ملصقات + مسابقات.

- ابعت رابط تيك توك/إنستجرام/إكس/يوتيوب والبوت ينزّله فيديو.
- رد على صورة بـ /sticker عشان تتحول لملصق، أو /sticker نص.
- /quiz بيبدأ مسابقة أسئلة في الجروب، والنقاط بتتحفظ في SQLite.
"""

import os

from mgngram import (
    Client,
    Leaderboard,
    Question,
    QuizEngine,
    SpamGuard,
    SQLiteStorage,
    detect_platform,
    download_social_async,
    filters,
    friendly_errors,
    make_sticker,
    make_text_sticker,
    parse_quiz_callback,
    protect,
    quiz_keyboard,
)

app = Client(
    "media_bot",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)
guard = SpamGuard(user_limit=10, user_window=60)
quiz = QuizEngine(leaderboard=Leaderboard(SQLiteStorage("mgngram.db")))

QUESTIONS = [
    Question("عاصمة مصر إيه؟", ("القاهرة", "الجيزة", "إسكندرية"), correct=0),
    Question("كام يوم في السنة الكبيسة؟", ("365", "366", "364"), correct=1),
    Question("أكبر كوكب في المجموعة الشمسية؟", ("زحل", "المشتري", "نبتون"), correct=1),
]


@app.on_message(filters.text & filters.regex(r"https?://\S+"))
@protect(guard)
@friendly_errors()
async def social_download(client, message):
    url = message.matches[0].group(0)
    if detect_platform(url) is None:
        return
    wait = await message.reply("بجيب الفيديو...")
    try:
        result = await download_social_async(url, "downloads")
        await message.reply_video(
            video=str(result.path),
            caption=result.title or result.platform,
        )
    finally:
        await wait.delete()


@app.on_message(filters.command(["sticker", "ملصق"]))
@protect(guard)
async def sticker(client, message):
    text = " ".join(message.command[1:]) if message.command else ""
    if message.reply_to_message and message.reply_to_message.photo:
        path = await message.reply_to_message.download()
        image = make_sticker(path, caption=text)
    elif text:
        image = make_text_sticker(text)
    else:
        await message.reply("رد على صورة بـ /sticker أو اكتب نص بعد الأمر.")
        return
    await message.reply_sticker(sticker=image)


@app.on_message(filters.command(["quiz", "مسابقة"]) & filters.group)
async def start_quiz(client, message):
    question = quiz.start(message.chat.id, QUESTIONS)
    await message.reply(
        question.text, reply_markup=quiz_keyboard(question).build()
    )


@app.on_callback_query()
async def quiz_answer(client, callback):
    choice = parse_quiz_callback(callback.data)
    if choice is None:
        return
    result = quiz.answer(
        callback.message.chat.id, callback.from_user.id, choice
    )
    if not result.correct:
        await callback.answer("إجابة غلط، جرّب تاني.", show_alert=True)
        return
    await callback.answer(f"صح، +{result.points} نقطة")
    if result.finished:
        top = quiz.leaderboard.top(5)
        lines = "\n".join(f"{user_id}: {points}" for user_id, points in top)
        await callback.message.edit_text(f"المسابقة خلصت.\n{lines}")
    elif result.next_question is not None:
        await callback.message.edit_text(
            result.next_question.text,
            reply_markup=quiz_keyboard(result.next_question).build(),
        )


if __name__ == "__main__":
    app.run()
