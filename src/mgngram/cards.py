"""Drawn "now playing" song cards (optional media extra).

Two templates, both 1280x720 PNG, rendered at double size and
downscaled for clean edges:

- ``tray`` (default): tilted user/chat cards behind the cover, red
  glow background, dark control tray with the title - the design from
  Mahmoud's third music bot.
- ``glass``: blurred cover background, centred cover card, glass
  bottom bar with title, artist and duration.

Arabic text uses Pillow's raqm shaping when available, otherwise
arabic-reshaper + python-bidi when installed. Fonts are caller
supplied (Cairo Bold/Regular recommended for Arabic); without them a
system DejaVu or Pillow's default font is used.
"""

from __future__ import annotations

import io
import os
from dataclasses import dataclass
from pathlib import Path

W, H, S = 1280, 720, 2
TEMPLATES = ("tray", "glass")


@dataclass(frozen=True)
class FontPaths:
    bold: str | None = None
    regular: str | None = None

    @classmethod
    def from_env(cls) -> FontPaths:
        return cls(
            bold=os.environ.get("MGNGAM_FONT_BOLD") or None,
            regular=os.environ.get("MGNGAM_FONT_REGULAR") or None,
        )


def _pil():
    try:
        from PIL import Image, ImageDraw, ImageFilter, ImageFont, ImageOps, features
    except ImportError as error:
        raise ImportError(
            "Pillow is not installed. Install the media extra: "
            "pip install mgngram[media]"
        ) from error
    return Image, ImageDraw, ImageFilter, ImageFont, ImageOps, features


class _CardRenderer:
    def __init__(self, fonts: FontPaths | None) -> None:
        (
            self.Image,
            self.ImageDraw,
            self.ImageFilter,
            self.ImageFont,
            self.ImageOps,
            features,
        ) = _pil()
        self.raqm = features.check("raqm")
        fonts = fonts or FontPaths.from_env()
        self.font_bold = fonts.bold
        self.font_regular = fonts.regular

    # -- text ---------------------------------------------------------
    def ar(self, text: object) -> str:
        text = str(text)
        if self.raqm:
            return text
        try:
            import arabic_reshaper
            from bidi.algorithm import get_display

            return get_display(arabic_reshaper.reshape(text))
        except ImportError:
            return text

    def font(self, bold: bool, size: int):
        path = self.font_bold if bold else self.font_regular
        candidates = [path] if path else []
        candidates += [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"
            if bold
            else "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ]
        for candidate in candidates:
            if candidate and Path(candidate).exists():
                return self.ImageFont.truetype(candidate, int(size * S))
        return self.ImageFont.load_default()

    def fit_text(self, text: str, font, max_width: float) -> str:
        text = str(text)
        if font.getlength(self.ar(text)) <= max_width:
            return self.ar(text)
        while text and font.getlength(self.ar(text + "…")) > max_width:
            text = text[:-1]
        return self.ar(text + "…")

    def draw_text(self, img, xy, text, font, fill, anchor="ls") -> None:
        layer = self.Image.new("RGBA", img.size, (0, 0, 0, 0))
        kwargs = {}
        if self.raqm and any("\u0600" <= char <= "\u06ff" for char in str(text)):
            # Raqm needs the direction told explicitly, otherwise Arabic
            # is shaped left-to-right and comes out mirrored.
            kwargs = {"direction": "rtl", "language": "ar"}
        self.ImageDraw.Draw(layer).text(
            xy, text, font=font, fill=fill, anchor=anchor, **kwargs
        )
        img.alpha_composite(layer)

    # -- shapes -------------------------------------------------------
    def rounded_mask(self, size, radius):
        mask = self.Image.new("L", size, 0)
        self.ImageDraw.Draw(mask).rounded_rectangle(
            (0, 0, size[0] - 1, size[1] - 1), radius, fill=255
        )
        return mask

    def placeholder(self):
        return self.Image.new("RGB", (512, 512), (60, 70, 90))

    def _gradient_alpha(self, width: int, height: int, start: float, peak: int = 200):
        """Vertical alpha ramp: transparent until ``start``, then dark."""
        ramp = self.Image.new("L", (1, height), 0)
        pixels = []
        for y in range(height):
            ratio = (y / height - start) / max(1.0 - start, 0.01)
            pixels.append(int(max(0.0, min(1.0, ratio)) * peak))
        ramp.putdata(pixels)
        return ramp.resize((width, height))

    def card(
        self,
        img,
        width: int,
        height: int,
        radius: int,
        *,
        border: int = 6,
        name: str = "",
        tag: str = "",
        align: str = "left",
    ):
        width, height, radius, border = width * S, height * S, radius * S, border * S
        inner_w, inner_h = width - 2 * border, height - 2 * border
        source = img if img is not None else self.placeholder()
        inner = self.ImageOps.fit(
            source.convert("RGB"), (inner_w, inner_h), self.Image.LANCZOS
        ).convert("RGBA")
        if name or tag:
            gradient = self._gradient_alpha(inner_w, inner_h, 0.45)
            inner.paste(
                self.Image.new("RGBA", (inner_w, inner_h), (0, 0, 0, 255)),
                (0, 0),
                gradient,
            )
        card = self.Image.new("RGBA", (width, height), (0, 0, 0, 255))
        card.paste(
            inner, (border, border), self.rounded_mask((inner_w, inner_h), max(radius - border, 1))
        )
        if name or tag:
            pad = 26 * S
            tag_font, name_font = self.font(False, 14), self.font(True, 22)
            base = int(height * 0.84) - 22 * S
            x, anchor = (pad, "ls") if align == "left" else (width - pad, "rs")
            max_width = width - 2 * pad - 90 * S
            self.draw_text(
                card, (x, base - 28 * S), self.fit_text(tag, tag_font, max_width),
                tag_font, (255, 255, 255, 190), anchor,
            )
            self.draw_text(
                card, (x, base), self.fit_text(name, name_font, max_width),
                name_font, "white", anchor,
            )
        card.putalpha(self.rounded_mask((width, height), radius))
        return card

    def with_shadow(self, card, blur=18, offset=(0, 12), opacity=130):
        blur *= S
        pad = blur * 3
        out = self.Image.new(
            "RGBA", (card.width + 2 * pad, card.height + 2 * pad), (0, 0, 0, 0)
        )
        shadow = self.Image.new("RGBA", out.size, (0, 0, 0, 0))
        alpha = card.getchannel("A").point(lambda a: a * opacity // 255)
        shadow.paste((0, 0, 0, 255), (pad + offset[0] * S, pad + offset[1] * S), alpha)
        out = self.Image.alpha_composite(
            out, shadow.filter(self.ImageFilter.GaussianBlur(blur))
        )
        out.alpha_composite(card, (pad, pad))
        return out

    def place(self, canvas, card, cx: int, cy: int, angle: float = 0) -> None:
        if angle:
            card = card.rotate(angle, self.Image.BICUBIC, expand=True)
        shadowed = self.with_shadow(card)
        canvas.alpha_composite(
            shadowed, (cx * S - shadowed.width // 2, cy * S - shadowed.height // 2)
        )

    # -- templates ----------------------------------------------------
    def _tray_background(self):
        canvas = self.Image.new("RGBA", (W * S, H * S), (16, 0, 0, 255))
        glow = self.Image.new("RGBA", canvas.size, (0, 0, 0, 0))
        draw = self.ImageDraw.Draw(glow)
        draw.ellipse((-500 * S, -350 * S, 700 * S, 650 * S), fill=(205, 0, 0, 255))
        draw.ellipse((800 * S, 350 * S, 1600 * S, 950 * S), fill=(205, 0, 0, 220))
        glow = glow.filter(self.ImageFilter.GaussianBlur(180 * S))
        canvas.alpha_composite(glow)
        return canvas

    def _draw_tray(self, canvas, cy: int = 638) -> None:
        tray = (33, 29, 27, 255)
        layer = self.Image.new("RGBA", canvas.size, (0, 0, 0, 0))
        draw = self.ImageDraw.Draw(layer)
        k = S
        draw.rounded_rectangle((122 * k, 517 * k, 1150 * k, 690 * k), 120 * k, fill=tray)
        draw.polygon(
            [(122 * k, 600 * k), (1150 * k, 600 * k), (1113 * k, H * k), (164 * k, H * k)],
            fill=tray,
        )
        for x in (487, 513):  # previous
            draw.polygon(
                [(x * k + 26 * k, (cy - 22) * k), (x * k + 26 * k, (cy + 22) * k), (x * k, cy * k)],
                fill="white",
            )
        for x in (752, 778):  # next
            draw.polygon(
                [(x * k, (cy - 22) * k), (x * k, (cy + 22) * k), (x * k + 27 * k, cy * k)],
                fill="white",
            )
        draw.ellipse((610 * k, (cy - 30) * k, 670 * k, (cy + 30) * k), fill="white")
        draw.rounded_rectangle((627 * k, (cy - 14) * k, 637 * k, (cy + 14) * k), k, fill=tray)
        draw.rounded_rectangle((643 * k, (cy - 14) * k, 653 * k, (cy + 14) * k), k, fill=tray)
        canvas.alpha_composite(layer)

    def render_tray(self, data: SongCard) -> io.BytesIO:
        canvas = self._tray_background()
        self.place(
            canvas,
            self.card(data.user_image, 340, 450, 40, name=data.user_name,
                      tag=data.user_tag, align="right"),
            949, 371, angle=-5,
        )
        self.place(
            canvas,
            self.card(data.chat_image, 340, 450, 40, name=data.chat_name,
                      tag=data.chat_tag, align="left"),
            331, 363, angle=5,
        )
        self.place(canvas, self.card(data.cover_image, 380, 440, 50), 640, 342)
        self._draw_tray(canvas)
        title_font, sub_font = self.font(True, 24), self.font(False, 15)
        sub = " · ".join(part for part in (data.artist, data.duration) if part)
        self.draw_text(
            canvas, (640 * S, 553 * S), self.fit_text(data.title, title_font, 760 * S),
            title_font, "white", "ms",
        )
        self.draw_text(
            canvas, (640 * S, 577 * S), self.fit_text(sub, sub_font, 760 * S),
            sub_font, (176, 170, 164, 255), "ms",
        )
        return self._to_png(canvas)

    def render_glass(self, data: SongCard) -> io.BytesIO:
        from PIL import ImageEnhance

        cover = data.cover_image if data.cover_image is not None else self.placeholder()
        background = self.ImageOps.fit(
            cover.convert("RGB"), (W * S, H * S), self.Image.LANCZOS
        )
        background = background.filter(self.ImageFilter.GaussianBlur(70 * S))
        background = ImageEnhance.Color(
            ImageEnhance.Brightness(background).enhance(0.55)
        ).enhance(1.3)
        canvas = background.convert("RGBA")

        self.place(
            canvas,
            self.card(data.chat_image, 280, 340, 24, name=data.chat_name,
                      tag=data.chat_tag, align="left"),
            285, 330, angle=5,
        )
        self.place(
            canvas,
            self.card(data.user_image, 280, 340, 24, name=data.user_name,
                      tag=data.user_tag, align="right"),
            995, 330, angle=-5,
        )
        self.place(
            canvas,
            self.card(cover, 330, 450, 30, name=data.title, tag=data.artist, align="left"),
            640, 320,
        )

        bar = self.Image.new("RGBA", canvas.size, (0, 0, 0, 0))
        self.ImageDraw.Draw(bar).rounded_rectangle(
            (150 * S, 618 * S, 1130 * S, 690 * S), 36 * S, fill=(0, 0, 0, 110),
            outline=(255, 255, 255, 70), width=S,
        )
        canvas.alpha_composite(bar)
        title_font, sub_font = self.font(True, 17), self.font(False, 14)
        self.draw_text(
            canvas, (190 * S, 649 * S), self.fit_text(data.title, title_font, 700 * S),
            title_font, "white",
        )
        self.draw_text(
            canvas, (190 * S, 672 * S), self.fit_text(data.artist, sub_font, 700 * S),
            sub_font, (255, 255, 255, 180),
        )
        if data.duration:
            self.draw_text(
                canvas, (1090 * S, 654 * S), data.duration, sub_font, "white", anchor="rm"
            )
        return self._to_png(canvas)

    def _to_png(self, canvas) -> io.BytesIO:
        out = canvas.convert("RGB").resize((W, H), self.Image.LANCZOS)
        buffer = io.BytesIO()
        out.save(buffer, "PNG")
        buffer.seek(0)
        buffer.name = "card.png"  # type: ignore[attr-defined]
        return buffer


@dataclass
class SongCard:
    """Everything a now-playing card shows. Images are PIL images."""

    title: str
    artist: str = ""
    duration: str = ""
    cover_image: object | None = None
    user_image: object | None = None
    chat_image: object | None = None
    user_name: str = ""
    chat_name: str = ""
    user_tag: str = "Requested by"
    chat_tag: str = "Playing in"
    template: str = "tray"
    fonts: FontPaths | None = None

    def render(self) -> io.BytesIO:
        if self.template not in TEMPLATES:
            raise ValueError(
                f"Unknown card template {self.template!r}; choose from {TEMPLATES}."
            )
        renderer = _CardRenderer(self.fonts)
        if self.template == "glass":
            return renderer.render_glass(self)
        return renderer.render_tray(self)


def render_song_card(**kwargs: object) -> io.BytesIO:
    """Convenience wrapper: ``render_song_card(title=..., ...)``."""
    return SongCard(**kwargs).render()  # type: ignore[arg-type]


# -- extra card templates (welcome / stats / quote) -------------------
# Same 1280x720 canvas and black/green identity as the logo.

def _wrap(renderer: _CardRenderer, text: str, font, max_width: float, limit: int = 4):
    words = str(text).split()
    lines: list[str] = []
    current = ""
    for word in words:
        trial = f"{current} {word}".strip()
        if font.getlength(renderer.ar(trial)) <= max_width or not current:
            current = trial
        else:
            lines.append(current)
            current = word
        if len(lines) >= limit:
            break
    if current and len(lines) < limit:
        lines.append(current)
    return lines


def _identity_background(renderer: _CardRenderer):
    canvas = renderer.Image.new("RGBA", (W * S, H * S), (11, 15, 12, 255))
    glow = renderer.Image.new("RGBA", canvas.size, (0, 0, 0, 0))
    draw = renderer.ImageDraw.Draw(glow)
    draw.ellipse(
        (W * S * 0.55, -H * S * 0.45, W * S * 1.25, H * S * 0.55),
        fill=(31, 191, 107, 90),
    )
    draw.ellipse(
        (-W * S * 0.25, H * S * 0.55, W * S * 0.35, H * S * 1.35),
        fill=(31, 191, 107, 55),
    )
    canvas.alpha_composite(glow.filter(renderer.ImageFilter.GaussianBlur(90 * S)))
    return canvas


@dataclass
class WelcomeCard:
    """Group welcome card: member photo, name and chat name."""

    user_name: str
    chat_name: str = ""
    user_image: object | None = None
    greeting: str = "أهلًا بيك"
    fonts: FontPaths | None = None

    def render(self) -> io.BytesIO:
        renderer = _CardRenderer(self.fonts)
        canvas = _identity_background(renderer)
        photo = renderer.card(self.user_image, 300, 300, 36, border=5)
        renderer.place(canvas, photo, 300, H // 2)
        x = 1190 * S
        renderer.draw_text(
            canvas, (x, 300 * S),
            renderer.fit_text(self.greeting, renderer.font(False, 34), 680 * S),
            renderer.font(False, 34), (125, 255, 176, 255), anchor="rs",
        )
        renderer.draw_text(
            canvas, (x, 395 * S),
            renderer.fit_text(self.user_name, renderer.font(True, 64), 680 * S),
            renderer.font(True, 64), "white", anchor="rs",
        )
        if self.chat_name:
            renderer.draw_text(
                canvas, (x, 465 * S),
                renderer.fit_text(
                    f"في {self.chat_name}", renderer.font(False, 32), 680 * S
                ),
                renderer.font(False, 32), (255, 255, 255, 200), anchor="rs",
            )
        return renderer._to_png(canvas)


@dataclass
class StatsCard:
    """Stats card: title plus up to four label/value pairs."""

    title: str
    stats: list[tuple[str, str]]
    fonts: FontPaths | None = None

    def render(self) -> io.BytesIO:
        renderer = _CardRenderer(self.fonts)
        canvas = _identity_background(renderer)
        renderer.draw_text(
            canvas, (W * S // 2, 150 * S),
            renderer.fit_text(self.title, renderer.font(True, 52), 1000 * S),
            renderer.font(True, 52), "white", anchor="ms",
        )
        shown = self.stats[:4]
        if shown:
            slot = W // len(shown)
            for index, (label, value) in enumerate(shown):
                cx = (slot * index + slot // 2) * S
                renderer.draw_text(
                    canvas, (cx, 400 * S),
                    renderer.fit_text(value, renderer.font(True, 72), (slot - 40) * S),
                    renderer.font(True, 72), (125, 255, 176, 255), anchor="ms",
                )
                renderer.draw_text(
                    canvas, (cx, 465 * S),
                    renderer.fit_text(label, renderer.font(False, 30), (slot - 40) * S),
                    renderer.font(False, 30), (255, 255, 255, 210), anchor="ms",
                )
        return renderer._to_png(canvas)


@dataclass
class QuoteCard:
    """Quote card: wrapped quote text with optional author photo."""

    text: str
    author: str = ""
    author_image: object | None = None
    fonts: FontPaths | None = None

    def render(self) -> io.BytesIO:
        renderer = _CardRenderer(self.fonts)
        canvas = _identity_background(renderer)
        if self.author_image is not None:
            photo = renderer.card(self.author_image, 220, 220, 30, border=5)
            renderer.place(canvas, photo, 240, H // 2 - 40)
            text_x, max_width = 1180 * S, 760 * S
        else:
            text_x, max_width = 1160 * S, 1040 * S
        font = renderer.font(True, 44)
        lines = _wrap(renderer, self.text, font, max_width)
        start_y = (H // 2 - 40) * S - (len(lines) - 1) * 34 * S
        for index, line in enumerate(lines):
            renderer.draw_text(
                canvas, (text_x, start_y + index * 68 * S),
                renderer.ar(line), font, "white", anchor="rs",
            )
        if self.author:
            renderer.draw_text(
                canvas, (text_x, start_y + len(lines) * 68 * S + 20 * S),
                renderer.fit_text(
                    f"— {self.author}", renderer.font(False, 30), max_width
                ),
                renderer.font(False, 30), (125, 255, 176, 255), anchor="rs",
            )
        return renderer._to_png(canvas)


def render_welcome_card(**kwargs: object) -> io.BytesIO:
    return WelcomeCard(**kwargs).render()  # type: ignore[arg-type]


def render_stats_card(**kwargs: object) -> io.BytesIO:
    return StatsCard(**kwargs).render()  # type: ignore[arg-type]


def render_quote_card(**kwargs: object) -> io.BytesIO:
    return QuoteCard(**kwargs).render()  # type: ignore[arg-type]
