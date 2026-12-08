"""Upstream API surface checks and update detection.

Kurigram moves fast: methods get removed or renamed between releases
(``get_profile_photos`` is the case that bit real bots). MGNGRAM records
the exact symbols it and its examples rely on, with the parameters it
calls them with, and can verify them against whatever Kurigram is
installed - before a bot breaks at runtime.

``mgngram check`` runs the surface check locally.
``mgngram update-check`` asks GitHub for the latest Kurigram release
and compares it with the pinned one; it never changes the pin itself.
"""

from __future__ import annotations

import inspect
import json
import urllib.request
from collections.abc import Callable
from dataclasses import dataclass, field
from typing import Any

from .upstream import UPSTREAM_REPO, UPSTREAM_TAG, UPSTREAM_VERSION


@dataclass(frozen=True)
class SymbolSpec:
    """One upstream symbol MGNGRAM depends on."""

    path: str  # e.g. "pyrogram.Client.get_users"
    params: tuple[str, ...] = ()  # parameter names MGNGRAM passes
    note: str = ""


# Every symbol MGNGRAM code and examples call, verified against the
# Kurigram v2.2.28 source. Add a row here in the same commit that starts
# using a new upstream symbol.
REQUIRED_SYMBOLS: tuple[SymbolSpec, ...] = (
    SymbolSpec("pyrogram.Client"),
    SymbolSpec("pyrogram.filters"),
    SymbolSpec("pyrogram.Client.get_users", ("user_ids",)),
    SymbolSpec("pyrogram.Client.download_media", ("message", "file_name")),
    SymbolSpec("pyrogram.Client.send_message", ("chat_id", "text", "reply_markup")),
    SymbolSpec("pyrogram.Client.edit_message_text", ("chat_id", "message_id", "text")),
    SymbolSpec("pyrogram.Client.answer_callback_query", ("callback_query_id",)),
    SymbolSpec("pyrogram.types.Message.reply", ("text", "reply_markup")),
    SymbolSpec("pyrogram.types.Message.reply_photo", ("photo", "caption")),
    SymbolSpec("pyrogram.types.Message.delete", ("revoke",)),
    SymbolSpec("pyrogram.Client.get_chat", ("chat_id",)),
    SymbolSpec("pyrogram.Client.on_callback_query"),
    SymbolSpec("pyrogram.types.Message.edit_reply_markup", ("reply_markup",)),
    SymbolSpec("pyrogram.types.CallbackQuery.answer", ("text", "show_alert")),
    SymbolSpec(
        "pyrogram.Client.restrict_chat_member",
        ("chat_id", "user_id", "permissions", "until_date"),
    ),
    SymbolSpec("pyrogram.Client.ban_chat_member", ("chat_id", "user_id", "until_date")),
    SymbolSpec("pyrogram.Client.unban_chat_member", ("chat_id", "user_id")),
    SymbolSpec("pyrogram.Client.get_chat_member", ("chat_id", "user_id")),
    SymbolSpec("pyrogram.types.ChatPermissions", ("can_send_messages",)),
    SymbolSpec("pyrogram.filters.group"),
    SymbolSpec("pyrogram.filters.new_chat_members"),
    SymbolSpec(
        "pyrogram.types.InlineKeyboardButton", ("text", "callback_data", "url")
    ),
    SymbolSpec("pyrogram.types.InlineKeyboardMarkup", ("inline_keyboard",)),
    SymbolSpec("pyrogram.types.User"),
    SymbolSpec("pyrogram.types.ChatPhoto"),
)

# Symbols upstream removed, and the MGNGRAM helper that replaces each.
# The check reports these as covered, not as failures.
REMOVED_SYMBOLS: dict[str, str] = {
    "pyrogram.Client.get_profile_photos": "mgngram.get_profile_photo_file_id",
}


@dataclass
class SymbolResult:
    spec: SymbolSpec
    status: str  # "ok", "missing", or "signature_changed"
    detail: str = ""


@dataclass
class SurfaceReport:
    results: list[SymbolResult] = field(default_factory=list)
    removed_covered: dict[str, str] = field(default_factory=dict)

    @property
    def ok(self) -> bool:
        return all(result.status == "ok" for result in self.results)

    @property
    def problems(self) -> list[SymbolResult]:
        return [result for result in self.results if result.status != "ok"]


def _resolve(path: str) -> Any:
    parts = path.split(".")
    obj: Any = __import__(parts[0])
    for part in parts[1:]:
        obj = getattr(obj, part)
    return obj


def check_api_surface(
    specs: tuple[SymbolSpec, ...] = REQUIRED_SYMBOLS,
    *,
    resolver: Callable[[str], Any] = _resolve,
) -> SurfaceReport:
    """Verify every required symbol exists with the expected parameters."""
    report = SurfaceReport(removed_covered=dict(REMOVED_SYMBOLS))
    for spec in specs:
        try:
            obj = resolver(spec.path)
        except (ImportError, AttributeError) as error:
            report.results.append(SymbolResult(spec, "missing", str(error)))
            continue
        if spec.params:
            try:
                parameters = inspect.signature(obj).parameters
            except (TypeError, ValueError):
                parameters = {}
            if parameters and not any(
                p.kind is inspect.Parameter.VAR_KEYWORD for p in parameters.values()
            ):
                missing = [name for name in spec.params if name not in parameters]
                if missing:
                    report.results.append(
                        SymbolResult(
                            spec,
                            "signature_changed",
                            f"missing parameters: {', '.join(missing)}",
                        )
                    )
                    continue
        report.results.append(SymbolResult(spec, "ok"))
    return report


def _version_tuple(version: str) -> tuple[int, ...]:
    cleaned = version.strip().lstrip("v").split("-")[0].split("+")[0]
    parts = []
    for piece in cleaned.split("."):
        digits = "".join(ch for ch in piece if ch.isdigit())
        parts.append(int(digits) if digits else 0)
    return tuple(parts)


def _fetch_latest_release() -> dict[str, Any]:
    request = urllib.request.Request(
        "https://api.github.com/repos/kurigram-org/kurigram/releases/latest",
        headers={"Accept": "application/vnd.github+json", "User-Agent": "mgngram"},
    )
    with urllib.request.urlopen(request, timeout=15) as response:
        return json.load(response)


@dataclass
class UpdateInfo:
    pinned_tag: str
    latest_tag: str | None
    update_available: bool
    release_url: str | None = None


def check_for_upstream_update(
    fetch: Callable[[], dict[str, Any]] = _fetch_latest_release,
) -> UpdateInfo:
    """Compare the pinned Kurigram release with the latest on GitHub.

    Detection only: moving the pin follows docs/UPSTREAM.md, with the
    surface check above run against the new release first.
    """
    release = fetch()
    latest_tag = release.get("tag_name")
    available = bool(latest_tag) and _version_tuple(latest_tag) > _version_tuple(
        UPSTREAM_VERSION
    )
    return UpdateInfo(
        pinned_tag=UPSTREAM_TAG,
        latest_tag=latest_tag,
        update_available=available,
        release_url=release.get("html_url") or UPSTREAM_REPO,
    )
