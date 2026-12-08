"""The /play flow as one tested unit: search, photos, card - in parallel.

YouTube search is the slow part. User/chat photo downloads run at the
same time instead of waiting for it, which is the speedup measured on
Mahmoud's music bots. Card rendering runs in a thread so the event
loop never blocks on Pillow.
"""

from __future__ import annotations

import asyncio
import io
import logging
from dataclasses import dataclass
from typing import Any

from .cache import UserCache
from .cards import FontPaths, SongCard
from .media import Track, cover_image, search_track_async

log = logging.getLogger(__name__)


@dataclass
class NowPlaying:
    track: Track
    card: io.BytesIO
    chat_title: str = ""


async def _telegram_image(client: Any, file_id: str | None):
    from PIL import Image

    placeholder = Image.new("RGB", (512, 512), (60, 70, 90))
    if not file_id:
        return placeholder
    try:
        buffer = await client.download_media(file_id, in_memory=True)
        buffer.seek(0)
        return Image.open(buffer).convert("RGB")
    except Exception:
        log.exception("failed to download telegram photo")
        return placeholder


async def fetch_photos(
    client: Any,
    message: Any,
    *,
    user_cache: UserCache | None = None,
) -> tuple[Any, Any, str]:
    """User image, chat image and chat title, fetched in parallel."""
    user = message.from_user
    cache = user_cache or UserCache(client)

    async def user_image():
        file_id = await cache.get_photo_file_id(user.id)
        return await _telegram_image(client, file_id)

    async def chat_image_and_title():
        try:
            chat = await client.get_chat(message.chat.id)
        except Exception:
            log.exception("failed to fetch chat")
            return await _telegram_image(client, None), ""
        file_id = chat.photo.big_file_id if getattr(chat, "photo", None) else None
        title = getattr(chat, "title", None) or getattr(chat, "first_name", "") or ""
        return await _telegram_image(client, file_id), title

    user_img, (chat_img, chat_title) = await asyncio.gather(
        user_image(), chat_image_and_title()
    )
    return user_img, chat_img, chat_title


async def fetch_now_playing(
    client: Any,
    message: Any,
    query: str,
    *,
    template: str = "tray",
    fonts: FontPaths | None = None,
    user_cache: UserCache | None = None,
    no_check_certificate: bool = False,
) -> NowPlaying:
    """Search a track and render its card, fetching photos in parallel."""
    track, (user_img, chat_img, chat_title) = await asyncio.gather(
        search_track_async(query, no_check_certificate=no_check_certificate),
        fetch_photos(client, message, user_cache=user_cache),
    )
    cover = await asyncio.to_thread(
        cover_image, track, opener=None
    )
    user = message.from_user
    card = SongCard(
        title=track.title,
        artist=track.artist,
        duration=track.duration_text,
        cover_image=cover,
        user_image=user_img,
        chat_image=chat_img,
        user_name=getattr(user, "first_name", "") or "",
        chat_name=chat_title,
        template=template,
        fonts=fonts,
    )
    rendered = await asyncio.to_thread(card.render)
    return NowPlaying(track=track, card=rendered, chat_title=chat_title)
