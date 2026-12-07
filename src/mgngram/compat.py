"""Compatibility helpers for Kurigram API changes.

Kurigram evolves fast and sometimes removes a method that older code
relies on. The first case MGNGRAM hit in production bots:
``get_profile_photos`` no longer exists in Kurigram 2.2.28, so profile
photos come from the ``User`` object returned by ``get_users`` instead.

Helpers here keep that knowledge in one tested place, so bot code does
not break the next time upstream moves a symbol.
"""

from __future__ import annotations

from typing import Any


async def get_profile_photo_file_id(
    client: Any,
    user_id: int | str,
    *,
    big: bool = True,
) -> str | None:
    """Return the current profile-photo file id for a user, or ``None``.

    Uses ``client.get_users`` and reads ``user.photo`` (a ``ChatPhoto``),
    which is the supported path in Kurigram 2.2.28.
    """
    user = await client.get_users(user_id)
    if user is None:
        return None
    photo = getattr(user, "photo", None)
    if photo is None:
        return None
    return photo.big_file_id if big else photo.small_file_id


async def download_profile_photo(
    client: Any,
    user_id: int | str,
    file_name: str | None = None,
    *,
    big: bool = True,
) -> str | None:
    """Download a user's current profile photo. Returns the path or ``None``."""
    file_id = await get_profile_photo_file_id(client, user_id, big=big)
    if file_id is None:
        return None
    if file_name is None:
        return await client.download_media(file_id)
    return await client.download_media(file_id, file_name=file_name)
