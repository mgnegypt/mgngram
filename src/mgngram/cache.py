"""Small TTL caches so bots stop re-asking Telegram the same thing.

User lookups and profile-photo file ids are the classic repeat
requests in music and group bots. ``TTLCache`` is the generic piece;
``UserCache`` wraps a Kurigram client with cached ``get_users`` and
profile-photo lookups, with a shorter lifetime for negative results
(users without a photo, unknown ids) so they recover quickly.
"""

from __future__ import annotations

import threading
import time
from collections import OrderedDict
from collections.abc import Callable, Hashable
from typing import Any, Generic, TypeVar

from .compat import get_profile_photo_file_id

K = TypeVar("K", bound=Hashable)
V = TypeVar("V")

_MISSING = object()


class TTLCache(Generic[K, V]):
    """Least-recently-used cache where entries expire after ``ttl``."""

    def __init__(
        self,
        ttl: float = 300.0,
        *,
        maxsize: int = 1024,
        clock: Callable[[], float] = time.monotonic,
    ) -> None:
        if ttl <= 0 or maxsize < 1:
            raise ValueError("ttl must be > 0 and maxsize must be >= 1")
        self.ttl = ttl
        self.maxsize = maxsize
        self._clock = clock
        self._data: OrderedDict[K, tuple[float, V]] = OrderedDict()
        self._lock = threading.Lock()
        self.hits = 0
        self.misses = 0

    def get(self, key: K, default: Any = None) -> Any:
        with self._lock:
            entry = self._data.get(key)
            if entry is None:
                self.misses += 1
                return default
            expires_at, value = entry
            if self._clock() >= expires_at:
                del self._data[key]
                self.misses += 1
                return default
            self._data.move_to_end(key)
            self.hits += 1
            return value

    def set(self, key: K, value: V, *, ttl: float | None = None) -> None:
        with self._lock:
            self._data[key] = (self._clock() + (self.ttl if ttl is None else ttl), value)
            self._data.move_to_end(key)
            while len(self._data) > self.maxsize:
                self._data.popitem(last=False)

    def delete(self, key: K) -> None:
        with self._lock:
            self._data.pop(key, None)

    def clear(self) -> None:
        with self._lock:
            self._data.clear()

    def __len__(self) -> int:
        with self._lock:
            now = self._clock()
            expired = [k for k, (exp, _) in self._data.items() if now >= exp]
            for key in expired:
                del self._data[key]
            return len(self._data)


class UserCache:
    """Cached user and profile-photo lookups over a Kurigram client."""

    def __init__(
        self,
        client: Any,
        *,
        ttl: float = 3600.0,
        negative_ttl: float = 300.0,
        maxsize: int = 4096,
        clock: Callable[[], float] = time.monotonic,
    ) -> None:
        self._client = client
        self._negative_ttl = negative_ttl
        self._users: TTLCache[Any, Any] = TTLCache(ttl, maxsize=maxsize, clock=clock)
        self._photos: TTLCache[Any, Any] = TTLCache(ttl, maxsize=maxsize, clock=clock)

    async def get_user(self, user_id: int | str) -> Any:
        cached = self._users.get(user_id, _MISSING)
        if cached is not _MISSING:
            return cached
        user = await self._client.get_users(user_id)
        self._users.set(
            user_id, user, ttl=None if user is not None else self._negative_ttl
        )
        return user

    async def get_photo_file_id(
        self, user_id: int | str, *, big: bool = True
    ) -> str | None:
        key = (user_id, big)
        cached = self._photos.get(key, _MISSING)
        if cached is not _MISSING:
            return cached
        file_id = await get_profile_photo_file_id(self._client, user_id, big=big)
        self._photos.set(
            key, file_id, ttl=None if file_id is not None else self._negative_ttl
        )
        return file_id

    def invalidate(self, user_id: int | str) -> None:
        self._users.delete(user_id)
        self._photos.delete((user_id, True))
        self._photos.delete((user_id, False))

    @property
    def stats(self) -> dict[str, int]:
        return {
            "user_hits": self._users.hits,
            "user_misses": self._users.misses,
            "photo_hits": self._photos.hits,
            "photo_misses": self._photos.misses,
        }
