"""Persistent key-value storage for user and chat settings.

One small synchronous interface, four backends:

- ``MemoryStorage`` - tests and throwaway bots.
- ``SQLiteStorage`` - stdlib only, the default recommendation.
- ``RedisStorage`` - optional ``mgngram[storage]`` extra, or inject
  any client with ``get``/``set``/``delete``/``scan_iter``.
- ``PostgresStorage`` - optional ``mgngram[storage]`` extra, or inject
  a DB-API connection.

Values must be JSON-serialisable. Namespaces keep users, chats and
library state apart in the same database.
"""

from __future__ import annotations

import json
import sqlite3
import threading
from pathlib import Path
from typing import Any, Protocol


class Storage(Protocol):
    def get(self, namespace: str, key: str, default: Any = None) -> Any: ...
    def set(self, namespace: str, key: str, value: Any) -> None: ...
    def delete(self, namespace: str, key: str) -> bool: ...
    def keys(self, namespace: str) -> list[str]: ...
    def clear(self, namespace: str) -> None: ...
    def close(self) -> None: ...


class MemoryStorage:
    def __init__(self) -> None:
        self._data: dict[str, dict[str, Any]] = {}
        self._lock = threading.Lock()

    def get(self, namespace: str, key: str, default: Any = None) -> Any:
        with self._lock:
            return self._data.get(namespace, {}).get(key, default)

    def set(self, namespace: str, key: str, value: Any) -> None:
        with self._lock:
            self._data.setdefault(namespace, {})[key] = value

    def delete(self, namespace: str, key: str) -> bool:
        with self._lock:
            return self._data.get(namespace, {}).pop(key, None) is not None

    def keys(self, namespace: str) -> list[str]:
        with self._lock:
            return sorted(self._data.get(namespace, {}))

    def clear(self, namespace: str) -> None:
        with self._lock:
            self._data.pop(namespace, None)

    def close(self) -> None:
        pass


class SQLiteStorage:
    """SQLite-backed storage. Safe to share across threads."""

    def __init__(self, path: str | Path = "mgngram.db") -> None:
        self.path = str(path)
        self._lock = threading.Lock()
        self._conn = sqlite3.connect(self.path, check_same_thread=False)
        with self._lock:
            self._conn.execute("PRAGMA journal_mode=WAL")
            self._conn.execute(
                """
                CREATE TABLE IF NOT EXISTS mgngram_kv (
                    namespace TEXT NOT NULL,
                    key TEXT NOT NULL,
                    value TEXT NOT NULL,
                    updated_at REAL NOT NULL DEFAULT (unixepoch()),
                    PRIMARY KEY (namespace, key)
                )
                """
            )
            self._conn.commit()

    def get(self, namespace: str, key: str, default: Any = None) -> Any:
        with self._lock:
            row = self._conn.execute(
                "SELECT value FROM mgngram_kv WHERE namespace = ? AND key = ?",
                (namespace, key),
            ).fetchone()
        return json.loads(row[0]) if row else default

    def set(self, namespace: str, key: str, value: Any) -> None:
        with self._lock:
            self._conn.execute(
                """
                INSERT INTO mgngram_kv (namespace, key, value)
                VALUES (?, ?, ?)
                ON CONFLICT(namespace, key) DO UPDATE SET
                    value = excluded.value,
                    updated_at = unixepoch()
                """,
                (namespace, key, json.dumps(value, ensure_ascii=False)),
            )
            self._conn.commit()

    def delete(self, namespace: str, key: str) -> bool:
        with self._lock:
            cursor = self._conn.execute(
                "DELETE FROM mgngram_kv WHERE namespace = ? AND key = ?",
                (namespace, key),
            )
            self._conn.commit()
            return cursor.rowcount > 0

    def keys(self, namespace: str) -> list[str]:
        with self._lock:
            rows = self._conn.execute(
                "SELECT key FROM mgngram_kv WHERE namespace = ? ORDER BY key",
                (namespace,),
            ).fetchall()
        return [row[0] for row in rows]

    def clear(self, namespace: str) -> None:
        with self._lock:
            self._conn.execute(
                "DELETE FROM mgngram_kv WHERE namespace = ?", (namespace,)
            )
            self._conn.commit()

    def close(self) -> None:
        with self._lock:
            self._conn.close()


class RedisStorage:
    """Redis-backed storage. Pass a client or a redis:// URL."""

    def __init__(self, client: Any = None, *, url: str = "redis://localhost:6379/0",
                 prefix: str = "mgngram") -> None:
        if client is None:
            try:
                import redis
            except ImportError as error:
                raise ImportError(
                    "redis is not installed. Install the storage extra: "
                    "pip install mgngram[storage]"
                ) from error
            client = redis.Redis.from_url(url, decode_responses=True)
        self._client = client
        self._prefix = prefix

    def _key(self, namespace: str, key: str) -> str:
        return f"{self._prefix}:{namespace}:{key}"

    def get(self, namespace: str, key: str, default: Any = None) -> Any:
        raw = self._client.get(self._key(namespace, key))
        if raw is None:
            return default
        if isinstance(raw, bytes):
            raw = raw.decode()
        return json.loads(raw)

    def set(self, namespace: str, key: str, value: Any) -> None:
        self._client.set(
            self._key(namespace, key), json.dumps(value, ensure_ascii=False)
        )

    def delete(self, namespace: str, key: str) -> bool:
        return bool(self._client.delete(self._key(namespace, key)))

    def keys(self, namespace: str) -> list[str]:
        pattern = self._key(namespace, "*")
        found = []
        for raw in self._client.scan_iter(match=pattern):
            key = raw.decode() if isinstance(raw, bytes) else raw
            found.append(key[len(self._prefix) + len(namespace) + 2 :])
        return sorted(found)

    def clear(self, namespace: str) -> None:
        for key in self.keys(namespace):
            self.delete(namespace, key)

    def close(self) -> None:
        close = getattr(self._client, "close", None)
        if close:
            close()


class PostgresStorage:
    """Postgres-backed storage. Pass a DB-API connection or a DSN."""

    def __init__(self, connection: Any = None, *, dsn: str = "") -> None:
        if connection is None:
            try:
                import psycopg
            except ImportError as error:
                raise ImportError(
                    "psycopg is not installed. Install the storage extra: "
                    "pip install mgngram[storage]"
                ) from error
            connection = psycopg.connect(dsn, autocommit=True)
        self._conn = connection
        self._lock = threading.Lock()
        with self._lock, self._conn.cursor() as cursor:
            cursor.execute(
                """
                CREATE TABLE IF NOT EXISTS mgngram_kv (
                    namespace TEXT NOT NULL,
                    key TEXT NOT NULL,
                    value JSONB NOT NULL,
                    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
                    PRIMARY KEY (namespace, key)
                )
                """
            )

    def get(self, namespace: str, key: str, default: Any = None) -> Any:
        with self._lock, self._conn.cursor() as cursor:
            cursor.execute(
                "SELECT value FROM mgngram_kv WHERE namespace = %s AND key = %s",
                (namespace, key),
            )
            row = cursor.fetchone()
        if not row:
            return default
        value = row[0]
        return json.loads(value) if isinstance(value, str) else value

    def set(self, namespace: str, key: str, value: Any) -> None:
        with self._lock, self._conn.cursor() as cursor:
            cursor.execute(
                """
                INSERT INTO mgngram_kv (namespace, key, value)
                VALUES (%s, %s, %s::jsonb)
                ON CONFLICT (namespace, key) DO UPDATE SET
                    value = excluded.value, updated_at = now()
                """,
                (namespace, key, json.dumps(value, ensure_ascii=False)),
            )

    def delete(self, namespace: str, key: str) -> bool:
        with self._lock, self._conn.cursor() as cursor:
            cursor.execute(
                "DELETE FROM mgngram_kv WHERE namespace = %s AND key = %s",
                (namespace, key),
            )
            return cursor.rowcount > 0

    def keys(self, namespace: str) -> list[str]:
        with self._lock, self._conn.cursor() as cursor:
            cursor.execute(
                "SELECT key FROM mgngram_kv WHERE namespace = %s ORDER BY key",
                (namespace,),
            )
            return [row[0] for row in cursor.fetchall()]

    def clear(self, namespace: str) -> None:
        with self._lock, self._conn.cursor() as cursor:
            cursor.execute(
                "DELETE FROM mgngram_kv WHERE namespace = %s", (namespace,)
            )

    def close(self) -> None:
        self._conn.close()


class SettingsStore:
    """User/chat settings dicts over any storage backend."""

    def __init__(self, storage: Storage) -> None:
        self.storage = storage

    def get_user(self, user_id: Any) -> dict[str, Any]:
        return self.storage.get("users", str(user_id), {}) or {}

    def set_user(self, user_id: Any, values: dict[str, Any]) -> dict[str, Any]:
        merged = {**self.get_user(user_id), **values}
        self.storage.set("users", str(user_id), merged)
        return merged

    def get_chat(self, chat_id: Any) -> dict[str, Any]:
        return self.storage.get("chats", str(chat_id), {}) or {}

    def set_chat(self, chat_id: Any, values: dict[str, Any]) -> dict[str, Any]:
        merged = {**self.get_chat(chat_id), **values}
        self.storage.set("chats", str(chat_id), merged)
        return merged

    def user_ids(self) -> list[str]:
        return self.storage.keys("users")

    def chat_ids(self) -> list[str]:
        return self.storage.keys("chats")
