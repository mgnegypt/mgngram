"""Telegram integration: download a link and send it in one call.

    from mgngram import Downloader, send_download

    @app.on_message(filters.text)
    async def handler(client, message):
        await send_download(client, message, message.text)

Progress is shown by editing one status message (throttled, and
MESSAGE_NOT_MODIFIED is swallowed). Audio goes as audio, video as
video, anything else as document. The caller keeps full freedom:
every Downloader option passes through.
"""

from __future__ import annotations

import asyncio
import logging
import time
from typing import Any

from .downloader import (
    Downloader,
    DownloadResult,
    Progress,
    format_count,
    format_duration,
)

log = logging.getLogger(__name__)

_VIDEO_EXTS = {".mp4", ".mkv", ".webm", ".mov"}
_AUDIO_EXTS = {".mp3", ".m4a", ".ogg", ".opus", ".wav", ".flac"}


def _caption(result: DownloadResult) -> str:
    lines = [result.title] if result.title else []
    stats = " · ".join(
        part
        for part in [
            f"المشاهدات {format_count(result.view_count)}"
            if result.view_count is not None
            else "",
            f"اللايكات {format_count(result.like_count)}"
            if result.like_count is not None
            else "",
        ]
        if part
    )
    meta = " · ".join(
        part
        for part in [
            result.uploader,
            format_duration(result.duration),
            stats,
            result.platform,
        ]
        if part
    )
    if meta:
        lines.append(meta)
    return "\n".join(lines)


async def send_result(client: Any, chat_id: Any, result: DownloadResult, **kwargs):
    """Send an already-downloaded file with the right Telegram type."""
    caption = kwargs.pop("caption", None) or _caption(result)
    suffix = result.path.suffix.lower()
    if result.audio or suffix in _AUDIO_EXTS:
        return await client.send_audio(
            chat_id,
            audio=str(result.path),
            caption=caption,
            title=result.title or None,
            performer=result.uploader or None,
            duration=result.duration or 0,
            **kwargs,
        )
    if suffix in _VIDEO_EXTS:
        return await client.send_video(
            chat_id,
            video=str(result.path),
            caption=caption,
            duration=result.duration or 0,
            supports_streaming=True,
            **kwargs,
        )
    return await client.send_document(
        chat_id, document=str(result.path), caption=caption, **kwargs
    )


async def send_download(
    client: Any,
    message: Any,
    url: str,
    *,
    downloader: Downloader | None = None,
    quality: str = "best",
    audio: bool = False,
    live_duration: int | None = None,
    live_from_start: bool = False,
    status_text: str = "بجيب الملف...",
    delete_after_send: bool = False,
    **send_kwargs: Any,
) -> DownloadResult:
    """Download ``url`` and reply with the file, showing progress."""
    downloader = downloader or Downloader()
    status = await message.reply(status_text)
    loop = asyncio.get_running_loop()
    last_edit = [0.0]

    def on_progress(progress: Progress) -> None:
        now = time.monotonic()
        if now - last_edit[0] < 3.0 or progress.percent is None:
            return
        last_edit[0] = now
        text = f"بينزل... {progress.percent:.0f}%"
        asyncio.run_coroutine_threadsafe(_safe_edit(status, text), loop)

    try:
        result = await downloader.download_async(
            url,
            quality=quality,
            audio=audio,
            live_duration=live_duration,
            live_from_start=live_from_start,
            on_progress=on_progress,
        )
        await send_result(client, message.chat.id, result, **send_kwargs)
        if delete_after_send:
            result.path.unlink(missing_ok=True)
        return result
    finally:
        await _safe_delete(status)


async def _safe_edit(message: Any, text: str) -> None:
    try:
        await message.edit_text(text)
    except Exception:
        # MESSAGE_NOT_MODIFIED and friends are not failures.
        log.debug("status edit skipped", exc_info=True)


async def _safe_delete(message: Any) -> None:
    try:
        await message.delete()
    except Exception:
        log.debug("status delete skipped", exc_info=True)
