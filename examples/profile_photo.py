"""تنزيل صورة بروفايل مستخدم بالطريقة الشغالة في Kurigram 2.2.28.

Kurigram شالت get_profile_photos، فالصورة بتيجي من أوبجكت الـ User.
MGNGRAM مخبية التفصيلة دي في دالة واحدة مختبَرة.

التشغيل:
    API_ID=... API_HASH=... BOT_TOKEN=... python examples/profile_photo.py
"""

import asyncio
import os

from mgngram import Client, download_profile_photo


async def main() -> None:
    async with Client(
        "photo_bot",
        api_id=int(os.environ["API_ID"]),
        api_hash=os.environ["API_HASH"],
        bot_token=os.environ["BOT_TOKEN"],
    ) as app:
        path = await download_profile_photo(app, "me")
        print(path or "No profile photo.")


if __name__ == "__main__":
    asyncio.run(main())
