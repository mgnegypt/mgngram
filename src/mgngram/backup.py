"""Backup and restore for MGNGRAM storage (JSON export/import)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

# Namespaces MGNGRAM itself uses; backup covers all of them by default
# by reading the SQLite table directly when available.
_KNOWN_NAMESPACES = (
    "users",
    "chats",
    "group_settings",
    "group_warns",
    "fsm",
    "points",
    "fedban",
    "stats",
)


def export_storage(storage: Any, namespaces: list[str] | None = None) -> dict[str, Any]:
    """Export storage contents to a JSON-serialisable dict."""
    if namespaces is None:
        namespaces = _discover_namespaces(storage)
    data: dict[str, Any] = {}
    for namespace in namespaces:
        entries = {
            key: storage.get(namespace, key) for key in storage.keys(namespace)
        }
        if entries:
            data[namespace] = entries
    return {"format": "mgngram-backup", "version": 1, "data": data}


def _discover_namespaces(storage: Any) -> list[str]:
    conn = getattr(storage, "_conn", None)
    if conn is not None:
        try:
            rows = conn.execute(
                "SELECT DISTINCT namespace FROM mgngram_kv"
            ).fetchall()
            return [row[0] for row in rows]
        except Exception:
            pass
    return list(_KNOWN_NAMESPACES)


def import_storage(storage: Any, payload: dict[str, Any]) -> int:
    """Import a backup dict; returns the number of entries restored."""
    if payload.get("format") != "mgngram-backup":
        raise ValueError("Not an MGNGRAM backup file.")
    count = 0
    for namespace, entries in (payload.get("data") or {}).items():
        for key, value in entries.items():
            storage.set(namespace, key, value)
            count += 1
    return count


def backup_to_file(storage: Any, path: str | Path) -> Path:
    path = Path(path)
    path.write_text(
        json.dumps(export_storage(storage), ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    return path


def restore_from_file(storage: Any, path: str | Path) -> int:
    payload = json.loads(Path(path).read_text(encoding="utf-8"))
    return import_storage(storage, payload)
