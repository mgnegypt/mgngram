"""Project scaffolding for ``mgngram new <template> <name>``.

Templates install MGNGRAM from GitHub - the project's only
distribution channel. There is no PyPI package, by decision.
"""

from __future__ import annotations

from pathlib import Path

GITHUB_INSTALL = "mgngram @ git+https://github.com/mgnegypt/mgngram.git"
TEMPLATE_NAMES = ("music-bot", "group-bot", "ai-bot", "basic-bot")

_ENV_EXAMPLE = """API_ID=
API_HASH=
BOT_TOKEN=
"""

_DOCKERFILE = """FROM python:3.13-slim
WORKDIR /app
COPY requirements.txt .
RUN pip install --no-cache-dir -r requirements.txt
COPY . .
CMD ["python", "bot.py"]
"""

_COMPOSE = """services:
  bot:
    build: .
    restart: unless-stopped
    env_file: .env
    volumes:
      - ./data:/app/data
"""

_SYSTEMD = """[Unit]
Description={name} Telegram bot (MGNGRAM)
After=network-online.target
Wants=network-online.target

[Service]
WorkingDirectory=/opt/{name}
EnvironmentFile=/opt/{name}/.env
ExecStart=/opt/{name}/.venv/bin/python bot.py
Restart=always
RestartSec=5

[Install]
WantedBy=multi-user.target
"""

_GITIGNORE = """__pycache__/
*.session
*.session-journal
.env
mgngram.db
downloads/
"""

_BASIC_BOT = '''"""بوت أساسي بـ MGNGRAM."""

import os

from mgngram import Client, Keyboard, SpamGuard, filters, protect

app = Client(
    "{name}",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)
guard = SpamGuard()


@app.on_message(filters.command(["start", "ابدأ"]))
@protect(guard)
async def start(client, message):
    markup = Keyboard().button("مساعدة", callback_data="help").build()
    await message.reply("أهلًا بيك. ده بوتك الجديد بـ MGNGRAM.", reply_markup=markup)


@app.on_callback_query()
async def callbacks(client, callback):
    if callback.data == "help":
        await callback.answer("اكتب أي أمر وهرد عليك.", show_alert=True)


if __name__ == "__main__":
    app.run()
'''

_MUSIC_BOT = '''"""بوت موسيقى بـ MGNGRAM: بحث يوتيوب + كارت + طابور + تحكم.

حط خطوط Cairo في fonts/ وعرّف مساراتها في البيئة:
    MGNGAM_FONT_BOLD=fonts/Cairo-Bold.ttf
    MGNGAM_FONT_REGULAR=fonts/Cairo-Regular.ttf
تشغيل الصوت في الـ voice chat محتاج مكتبة صوت زي py-tgcalls.
"""

import os

from mgngram import (
    Client,
    QueueManager,
    SpamGuard,
    UserCache,
    apply_control,
    controls_keyboard,
    fetch_now_playing,
    filters,
    friendly_errors,
    parse_control_callback,
    protect,
)

app = Client(
    "{name}",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)
guard = SpamGuard(user_limit=20, user_window=60, duplicate_limit=3)
users = UserCache(app, ttl=3600)
queues = QueueManager()


@app.on_message(filters.command(["play", "شغل"]))
@protect(guard)
@friendly_errors()
async def play(client, message):
    query = " ".join(message.command[1:]) if message.command else ""
    if not query:
        await message.reply("اكتب اسم الأغنية أو الرابط بعد /play")
        return
    wait = await message.reply("...")
    try:
        now = await fetch_now_playing(client, message, query, user_cache=users)
        queue = queues.get(message.chat.id)
        position = queue.add(
            now.track,
            requested_by=message.from_user.id,
            requested_by_name=message.from_user.first_name or "",
        )
        caption = "شغالة دلوقتي" if position == 0 else f"اتضافت في الطابور، رقم {{position}}"
        await message.reply_photo(
            photo=now.card,
            caption=caption,
            reply_markup=controls_keyboard(queue).build(),
        )
    finally:
        await wait.delete()


@app.on_callback_query()
async def controls(client, callback):
    action = parse_control_callback(callback.data)
    if action is None:
        return
    queue = queues.get(callback.message.chat.id)
    await callback.answer(apply_control(queue, action))
    await callback.message.edit_reply_markup(
        reply_markup=controls_keyboard(queue).build()
    )


if __name__ == "__main__":
    app.run()
'''

_GROUP_BOT = '''"""بوت إدارة جروبات بـ MGNGRAM مع تخزين دائم في SQLite.

البوت لازم يبقى مشرف بصلاحيات الحذف والكتم والحظر.
"""

import os

from mgngram import (
    Client,
    GroupGuard,
    GroupManager,
    GroupSettings,
    SQLiteStorage,
    filters,
    register_group_commands,
)

app = Client(
    "{name}",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)
manager = GroupManager(
    defaults=GroupSettings(
        welcome_text="أهلًا بيك يا {{name}} في {{chat}}، اقرا القوانين بـ /rules",
        captcha_enabled=True,
        anti_link=True,
        warn_limit=3,
        warn_action="mute",
    ),
    storage=SQLiteStorage("mgngram.db"),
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
'''

_AI_BOT = '''"""بوت ذكاء اصطناعي بـ MGNGRAM: هيكل جاهز لتوصيل أي مزوّد.

حط مفتاح المزوّد في AI_API_KEY ونفّذ ask_ai بمكالمة الـ API بتاعه.
من غير مفتاح البوت بيرد رد تجريبي واضح إنه مش ذكاء حقيقي.
"""

import os

from mgngram import FSM, Client, SpamGuard, SQLiteStorage, filters, protect

app = Client(
    "{name}",
    api_id=int(os.environ["API_ID"]),
    api_hash=os.environ["API_HASH"],
    bot_token=os.environ["BOT_TOKEN"],
)
guard = SpamGuard(user_limit=10, user_window=60)
fsm = FSM(storage=SQLiteStorage("mgngram.db"))


async def ask_ai(prompt: str, history: list) -> str:
    if not os.environ.get("AI_API_KEY"):
        return "لسه مفيش مفتاح AI متظبط (AI_API_KEY). ده رد تجريبي."
    # TODO: وصّل مزوّد الذكاء الاصطناعي بتاعك هنا.
    return "المزوّد لسه مش متوصل."


@app.on_message(filters.command(["start", "ابدأ"]))
async def start(client, message):
    fsm.clear(message.chat.id, message.from_user.id)
    await message.reply("أهلًا. ابعت سؤالك وهرد عليك. /reset لبدء محادثة جديدة.")


@app.on_message(filters.command(["reset"]))
async def reset(client, message):
    fsm.clear(message.chat.id, message.from_user.id)
    await message.reply("بدأنا من جديد.")


@app.on_message(filters.text & filters.private)
@protect(guard)
async def chat(client, message):
    data = fsm.get_data(message.chat.id, message.from_user.id)
    history = data.get("history", [])
    answer = await ask_ai(message.text, history)
    history = (history + [message.text, answer])[-20:]
    fsm.update_data(message.chat.id, message.from_user.id, history=history)
    await message.reply(answer)


if __name__ == "__main__":
    app.run()
'''

_TEMPLATES: dict[str, dict[str, str]] = {
    "basic-bot": {"bot.py": _BASIC_BOT, "requirements.txt": GITHUB_INSTALL + "\n"},
    "music-bot": {
        "bot.py": _MUSIC_BOT,
        "requirements.txt": GITHUB_INSTALL.replace("mgngram @", "mgngram[media] @") + "\n",
        "fonts/README.md": (
            "حط هنا Cairo-Bold.ttf و Cairo-Regular.ttf "
            "وعرّف MGNGAM_FONT_BOLD و MGNGAM_FONT_REGULAR في البيئة.\n"
        ),
    },
    "group-bot": {"bot.py": _GROUP_BOT, "requirements.txt": GITHUB_INSTALL + "\n"},
    "ai-bot": {"bot.py": _AI_BOT, "requirements.txt": GITHUB_INSTALL + "\n"},
}


def scaffold(template: str, name: str, destination: str | Path | None = None) -> Path:
    """Create a new bot project. Refuses to overwrite a non-empty dir."""
    if template not in _TEMPLATES:
        raise ValueError(
            f"Unknown template {template!r}; choose from {TEMPLATE_NAMES}."
        )
    root = Path(destination) if destination else Path(name)
    if root.exists() and any(root.iterdir()):
        raise FileExistsError(f"{root} already exists and is not empty.")
    root.mkdir(parents=True, exist_ok=True)

    files = dict(_TEMPLATES[template])
    files["Dockerfile"] = _DOCKERFILE
    files["docker-compose.yml"] = _COMPOSE
    files[f"{name}.service"] = _SYSTEMD.replace("{name}", name)
    files[".env.example"] = _ENV_EXAMPLE
    files[".gitignore"] = _GITIGNORE
    files["README.md"] = (
        f"# {name}\n\n"
        f"بوت تيليجرام بـ [MGNGRAM](https://github.com/mgnegypt/mgngram) "
        f"(قالب `{template}`).\n\n"
        "## التشغيل\n\n"
        "```bash\n"
        "pip install -r requirements.txt\n"
        "cp .env.example .env  # املأ API_ID و API_HASH و BOT_TOKEN\n"
        "export $(cat .env | xargs)\n"
        "python bot.py\n"
        "```\n\n"
        "MGNGRAM بتتثبت من GitHub مباشرة، مفيش نسخة PyPI.\n"
    )
    for relative, content in files.items():
        path = root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content.replace("{name}", name), encoding="utf-8")
    return root
