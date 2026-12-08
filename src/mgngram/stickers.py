"""Sticker maker (media extra): photos and text to Telegram stickers.

Telegram static stickers are 512x512 PNG/WebP with transparency.
``make_sticker`` fits a photo inside that canvas with an optional
caption bar; ``make_text_sticker`` draws wrapped Arabic/English text
on a rounded card.
"""

from __future__ import annotations

import io
import textwrap
from pathlib import Path
from typing import Any

from .cards import FontPaths, _CardRenderer

SIZE = 512


def _load_image(source: Any, renderer: _CardRenderer):
    if isinstance(source, (bytes, bytearray)):
        return renderer.Image.open(io.BytesIO(bytes(source))).convert("RGBA")
    if isinstance(source, (str, Path)):
        return renderer.Image.open(source).convert("RGBA")
    return source.convert("RGBA")


def make_sticker(
    source: Any,
    *,
    caption: str = "",
    fonts: FontPaths | None = None,
) -> io.BytesIO:
    """Photo sticker: fitted image, transparent padding, caption bar."""
    renderer = _CardRenderer(fonts)
    Image = renderer.Image
    image = _load_image(source, renderer)
    scale = min(SIZE / image.width, SIZE / image.height)
    resized = image.resize(
        (max(1, int(image.width * scale)), max(1, int(image.height * scale))),
        Image.LANCZOS,
    )
    canvas = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    canvas.alpha_composite(
        resized, ((SIZE - resized.width) // 2, (SIZE - resized.height) // 2)
    )
    if caption:
        bar_h = 84
        bar = Image.new("RGBA", (SIZE, bar_h), (0, 0, 0, 190))
        canvas.alpha_composite(bar, (0, SIZE - bar_h))
        font = renderer.font(True, 34 // 2)
        text = renderer.fit_text(caption, font, SIZE * 2 - 48)
        renderer.draw_text(
            canvas, (SIZE // 2, SIZE - bar_h // 2), text, font, "white", "mm"
        )
    output = io.BytesIO()
    canvas.save(output, format="PNG")
    output.seek(0)
    output.name = "sticker.png"
    return output


def make_text_sticker(
    text: str,
    *,
    background: tuple[int, int, int] = (18, 53, 36),
    foreground: str = "white",
    fonts: FontPaths | None = None,
) -> io.BytesIO:
    """Text sticker: wrapped text centred on a rounded card."""
    renderer = _CardRenderer(fonts)
    Image = renderer.Image
    canvas = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    card = Image.new("RGBA", (SIZE, SIZE), (*background, 255))
    card.putalpha(renderer.rounded_mask((SIZE, SIZE), 72))
    canvas.alpha_composite(card, (0, 0))

    lines: list[str] = []
    for paragraph in str(text).splitlines() or [""]:
        lines.extend(textwrap.wrap(paragraph, width=14) or [""])
    lines = lines[:6]
    font = renderer.font(True, 30)
    line_h = 76
    start_y = SIZE // 2 - (len(lines) - 1) * line_h // 2
    for index, line in enumerate(lines):
        fitted = renderer.fit_text(line, font, SIZE * 2 - 80)
        renderer.draw_text(
            canvas, (SIZE // 2, start_y + index * line_h), fitted, font,
            foreground, "mm",
        )
    output = io.BytesIO()
    canvas.save(output, format="PNG")
    output.seek(0)
    output.name = "sticker.png"
    return output
