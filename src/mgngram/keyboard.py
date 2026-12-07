"""A small fluent builder for inline keyboards.

Raw Kurigram keyboards are lists of lists of ``InlineKeyboardButton``,
which get unreadable past a few buttons. ``Keyboard`` keeps the same
result with a chainable API and validates each button at build time:
exactly one action per button, and callback data within Telegram's
1-64 byte limit.
"""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class _Button:
    text: str
    callback_data: str | None = None
    url: str | None = None


class Keyboard:
    """Chainable inline-keyboard builder.

    Example:
        markup = (
            Keyboard()
            .button("تشغيل", callback_data="play")
            .button("إيقاف", callback_data="stop")
            .row()
            .button("القناة", url="https://t.me/example")
            .build()
        )
    """

    def __init__(self) -> None:
        self._rows: list[list[_Button]] = [[]]

    def button(
        self,
        text: str,
        *,
        callback_data: str | None = None,
        url: str | None = None,
    ) -> Keyboard:
        if bool(callback_data) == bool(url):
            raise ValueError("A button needs exactly one of callback_data or url.")
        if callback_data is not None and not 1 <= len(callback_data.encode()) <= 64:
            raise ValueError("callback_data must be 1-64 bytes.")
        if not text.strip():
            raise ValueError("Button text must not be empty.")
        self._rows[-1].append(_Button(text=text, callback_data=callback_data, url=url))
        return self

    def row(self) -> Keyboard:
        """Start a new row. Empty rows are dropped at build time."""
        self._rows.append([])
        return self

    def rows(self) -> list[list[_Button]]:
        """The non-empty rows, for inspection and tests."""
        return [row for row in self._rows if row]

    def build(self):
        """Build the Kurigram ``InlineKeyboardMarkup``."""
        from pyrogram.types import InlineKeyboardButton, InlineKeyboardMarkup

        return InlineKeyboardMarkup(
            [
                [
                    InlineKeyboardButton(
                        button.text,
                        callback_data=button.callback_data,
                        url=button.url,
                    )
                    for button in row
                ]
                for row in self.rows()
            ]
        )
