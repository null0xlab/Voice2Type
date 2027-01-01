#!/usr/bin/env python3
"""Generates high-resolution installer artwork from the official Voice2Type logo.

Outputs:
  packaging/windows/assets/welcome.bmp   (328x628, 2x Modern UI welcome/finish panel)
  packaging/windows/assets/header.bmp    (450x171, 3x Modern UI page header)
  packaging/macos/dmg-background.png     (660x420, 1x DMG background)
  packaging/macos/dmg-background@2x.png  (1320x840, Retina DMG background)

Only the supplied official logo bitmap is resampled; it is never redrawn or recoloured.
"""

from __future__ import annotations

import math
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[2]
LOGO_SOURCE = ROOT / "assets" / "brand" / "voice2type-logo.png"
WIN_OUT = ROOT / "packaging" / "windows" / "assets"
MAC_OUT = ROOT / "packaging" / "macos"

PRIMARY = (31, 78, 95)
PRIMARY_DARK = (17, 47, 59)
PRIMARY_SOFT = (46, 104, 124)
ACCENT = (176, 141, 87)
ACCENT_LIGHT = (207, 169, 110)
CANVAS = (250, 248, 244)
SURFACE = (255, 255, 255)
BORDER = (228, 222, 212)
TEXT = (28, 27, 26)
MUTED = (107, 103, 96)

FONT_CANDIDATES_BOLD = [
    r"C:\Windows\Fonts\segoeuib.ttf",
    r"C:\Windows\Fonts\seguisb.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
]
FONT_CANDIDATES_REGULAR = [
    r"C:\Windows\Fonts\segoeui.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
]


def load_font(candidates: list[str], size: int) -> ImageFont.FreeTypeFont:
    for candidate in candidates:
        path = Path(candidate)
        if path.exists():
            try:
                return ImageFont.truetype(str(path), size)
            except OSError:
                continue
    return ImageFont.load_default(size)


def load_logo(size: int) -> Image.Image:
    logo = Image.open(LOGO_SOURCE).convert("RGBA")
    return logo.resize((size, size), Image.Resampling.LANCZOS)


def vertical_gradient(size: tuple[int, int], top: tuple[int, int, int], bottom: tuple[int, int, int]) -> Image.Image:
    width, height = size
    strip = Image.new("RGB", (1, height))
    for y in range(height):
        t = y / max(1, height - 1)
        color = tuple(round(top[i] + (bottom[i] - top[i]) * t) for i in range(3))
        strip.putpixel((0, y), color)
    return strip.resize((width, height), Image.Resampling.NEAREST)


def paste_logo(canvas: Image.Image, center: tuple[int, int], size: int, shadow: bool = True) -> None:
    logo = load_logo(size)
    x = center[0] - size // 2
    y = center[1] - size // 2
    if shadow:
        margin = max(8, size // 5)
        shadow_layer = Image.new("RGBA", (size + margin * 2, size + margin * 2), (0, 0, 0, 0))
        shadow_mask = Image.new("L", shadow_layer.size, 0)
        mask = Image.new("L", (size, size), 0)
        ImageDraw.Draw(mask).rounded_rectangle((0, 0, size - 1, size - 1), radius=size // 5, fill=150)
        shadow_mask.paste(mask, (margin, margin))
        shadow_mask = shadow_mask.filter(ImageFilter.GaussianBlur(size / 10))
        shadow_layer.paste((0, 0, 0, 255), (0, 0), shadow_mask)
        canvas.alpha_composite(shadow_layer, (x - margin, y - margin + max(2, size // 22)))
    canvas.alpha_composite(logo, (x, y))


def draw_centered_text(draw: ImageDraw.ImageDraw, center_x: int, y: int, text: str, font: ImageFont.FreeTypeFont, fill: tuple[int, ...], spacing: int = 0) -> int:
    if spacing == 0:
        bbox = draw.textbbox((0, 0), text, font=font)
        width = bbox[2] - bbox[0]
        draw.text((center_x - width / 2 - bbox[0], y - bbox[1]), text, font=font, fill=fill)
        return bbox[3] - bbox[1]
    widths = [draw.textlength(char, font=font) for char in text]
    total = sum(widths) + spacing * (len(text) - 1)
    cursor = center_x - total / 2
    ascent, descent = font.getmetrics()
    for char, width in zip(text, widths):
        draw.text((cursor, y), char, font=font, fill=fill)
        cursor += width + spacing
    return ascent + descent


def welcome_panel() -> Image.Image:
    scale = 2
    width, height = 164 * scale, 314 * scale
    canvas = vertical_gradient((width, height), PRIMARY, PRIMARY_DARK).convert("RGBA")

    rings = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    rings_draw = ImageDraw.Draw(rings)
    center = (width // 2, 196)
    for index, radius in enumerate((250, 310, 375, 445, 520)):
        alpha = 26 - index * 4
        rings_draw.ellipse(
            (center[0] - radius, center[1] - radius, center[0] + radius, center[1] + radius),
            outline=(255, 255, 255, alpha),
            width=2,
        )
    canvas.alpha_composite(rings)

    glow = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    glow_draw = ImageDraw.Draw(glow)
    glow_draw.ellipse((width // 2 - 180, 60, width // 2 + 180, 420), fill=(111, 179, 196, 36))
    glow = glow.filter(ImageFilter.GaussianBlur(70))
    canvas.alpha_composite(glow)

    accent_arc = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    accent_draw = ImageDraw.Draw(accent_arc)
    accent_draw.arc((width // 2 - 210, 86, width // 2 + 210, 506), start=205, end=335, fill=ACCENT_LIGHT + (170,), width=5)
    canvas.alpha_composite(accent_arc)

    paste_logo(canvas, (width // 2, 190), 196)

    draw = ImageDraw.Draw(canvas)
    title_font = load_font(FONT_CANDIDATES_BOLD, 44)
    tag_font = load_font(FONT_CANDIDATES_REGULAR, 15)
    draw_centered_text(draw, width // 2, 330, "Voice2Type", title_font, (255, 255, 255, 255))
    draw.line((width // 2 - 42, 400, width // 2 + 42, 400), fill=ACCENT_LIGHT + (230,), width=2)
    tag = "LOCAL VOICE TYPING"
    draw_centered_text(draw, width // 2, 424, tag, tag_font, (224, 235, 238, 210), spacing=4)

    bar_heights = [22, 46, 72, 38, 96, 58, 30, 66, 44, 20]
    bar_width = 7
    gap = 12
    total = len(bar_heights) * bar_width + (len(bar_heights) - 1) * gap
    start_x = width // 2 - total // 2
    baseline = height - 62
    for index, bar_height in enumerate(bar_heights):
        color = ACCENT_LIGHT + (190,) if index == 4 else (255, 255, 255, 96)
        x = start_x + index * (bar_width + gap)
        draw.rounded_rectangle((x, baseline - bar_height, x + bar_width, baseline), radius=bar_width // 2, fill=color)
    return canvas


def header_bitmap() -> Image.Image:
    scale = 3
    width, height = 150 * scale, 57 * scale
    canvas = Image.new("RGBA", (width, height), SURFACE + (255,))
    draw = ImageDraw.Draw(canvas)
    logo_size = 38 * scale
    paste_logo(canvas, (8 * scale + logo_size // 2, height // 2), logo_size, shadow=False)
    title_font = load_font(FONT_CANDIDATES_BOLD, 44)
    sub_font = load_font(FONT_CANDIDATES_REGULAR, 19)
    text_x = 8 * scale + logo_size + 10 * scale
    draw.text((text_x, 34), "Voice2Type", font=title_font, fill=PRIMARY + (255,))
    draw.text((text_x + 2, 92), "LOCAL VOICE TYPING", font=sub_font, fill=ACCENT + (255,))
    return canvas


def dmg_background(scale: int) -> Image.Image:
    width, height = 660 * scale, 420 * scale

    def s(value: float) -> int:
        return round(value * scale)

    canvas = vertical_gradient((width, height), CANVAS, (242, 238, 231)).convert("RGBA")
    draw = ImageDraw.Draw(canvas)
    glow = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    glow_draw = ImageDraw.Draw(glow)
    glow_draw.ellipse((s(250), s(-120), s(410), s(90)), fill=(31, 78, 95, 26))
    glow = glow.filter(ImageFilter.GaussianBlur(s(46)))
    canvas.alpha_composite(glow)
    draw = ImageDraw.Draw(canvas)

    paste_logo(canvas, (s(330), s(74)), s(78))
    title_font = load_font(FONT_CANDIDATES_BOLD, s(27))
    sub_font = load_font(FONT_CANDIDATES_REGULAR, s(13))
    small_font = load_font(FONT_CANDIDATES_REGULAR, s(10.5))
    draw_centered_text(draw, s(330), s(122), "Voice2Type", title_font, TEXT + (255,))
    draw_centered_text(draw, s(330), s(160), "Drag Voice2Type to Applications to install", sub_font, MUTED + (255,))

    well_radius = s(64)
    for center_x in (s(176), s(484)):
        draw.rounded_rectangle(
            (center_x - well_radius, s(248) - well_radius, center_x + well_radius, s(248) + well_radius),
            radius=s(28),
            fill=(255, 255, 255, 190),
            outline=BORDER + (255,),
            width=max(1, s(1.5)),
        )

    arrow_y = s(248)
    arrow_start = s(256)
    arrow_end = s(404)
    draw.line((arrow_start, arrow_y, arrow_end - s(12), arrow_y), fill=ACCENT + (255,), width=max(2, s(3)))
    head = s(11)
    draw.polygon(
        [(arrow_end, arrow_y), (arrow_end - head, arrow_y - head), (arrow_end - head, arrow_y + head)],
        fill=ACCENT + (255,),
    )
    draw_centered_text(draw, s(330), s(356), "Local voice typing  ·  Private  ·  Works offline", small_font, (128, 122, 112, 255))
    return canvas


def save_bmp(image: Image.Image, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    rgb = Image.new("RGB", image.size, (255, 255, 255))
    rgb.paste(image.convert("RGB"))
    rgb.save(path, format="BMP")
    print(f"wrote {path.relative_to(ROOT)} ({rgb.size[0]}x{rgb.size[1]}, {path.stat().st_size} bytes)")


def save_png(image: Image.Image, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    image.convert("RGB").save(path, format="PNG", optimize=True)
    print(f"wrote {path.relative_to(ROOT)} ({image.size[0]}x{image.size[1]}, {path.stat().st_size} bytes)")


def main() -> int:
    if not LOGO_SOURCE.exists():
        raise SystemExit(f"official logo source missing: {LOGO_SOURCE}")
    save_bmp(welcome_panel(), WIN_OUT / "welcome.bmp")
    save_bmp(header_bitmap(), WIN_OUT / "header.bmp")
    save_png(dmg_background(1), MAC_OUT / "dmg-background.png")
    save_png(dmg_background(2), MAC_OUT / "dmg-background@2x.png")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
