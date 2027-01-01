"""Generates the Voice2Type Calliope lyre identity assets from one SVG geometry."""

from __future__ import annotations

import shutil
import struct
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets" / "logo"
SVG_DIR = OUT / "svg"
PNG_DIR = OUT / "png"
MONO_DIR = OUT / "monochrome"

LIGHT = {
    "background": "#FAF8F4",
    "surface": "#FFFFFF",
    "text": "#1C1B1A",
    "muted": "#6B6760",
    "primary": "#1F4E5F",
    "accent": "#B08D57",
}
DARK = {
    "background": "#141517",
    "surface": "#1D1F22",
    "text": "#F2EFE9",
    "muted": "#A5A29B",
    "primary": "#6FB3C4",
    "accent": "#CFA96E",
}
TILE_TEXT = "#FAF8F4"

FRAME = [
    ("path", "M40 60 A24 24 0 0 0 88 60"),
    ("path", "M40 60 L34 30"),
    ("path", "M88 60 L94 30"),
    ("path", "M34 30 H94"),
    ("path", "M34 30 L28 25"),
    ("path", "M94 30 L100 25"),
]
STRINGS = [
    ("path", "M54.5 39 V72"),
    ("path", "M64 39 V83"),
    ("path", "M73.5 39 V70"),
]
CURSOR = [
    ("path", "M83.5 18 V108"),
    ("path", "M76.5 18 H90.5"),
    ("path", "M76.5 108 H90.5"),
]


def strokes(items: list[tuple[str, str]], color: str, width: float) -> str:
    body = "".join(f'<{tag} d="{d}"/>' for tag, d in items)
    return (
        f'<g fill="none" stroke="{color}" stroke-width="{width}" '
        f'stroke-linecap="round" stroke-linejoin="round">{body}</g>'
    )


def mark(color: str, frame_color: str, accent_color: str, cursor_color: str) -> str:
    return "\n".join(
        [
            strokes(FRAME, frame_color, 8.5),
            strokes(STRINGS, accent_color, 6.0),
            strokes(CURSOR, cursor_color, 8.0),
        ]
    )


def tile_svg(frame: str, accent: str, cursor: str, tile: str, size: int = 128) -> str:
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" width="{size}" height="{size}">
<rect x="4" y="4" width="120" height="120" rx="27" fill="{tile}"/>
{mark(tile, frame, accent, cursor)}
</svg>
"""


def mark_svg(frame: str, accent: str, cursor: str) -> str:
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" width="128" height="128">
{mark("none", frame, accent, cursor)}
</svg>
"""


def mono_svg(color: str) -> str:
    return mark_svg(color, color, color)


def write_sources() -> dict[str, Path]:
    SVG_DIR.mkdir(parents=True, exist_ok=True)
    files = {
        "app_icon": tile_svg(TILE_TEXT, LIGHT["accent"], LIGHT["accent"], LIGHT["primary"]),
        "app_icon_dark": tile_svg(DARK["text"], DARK["accent"], DARK["accent"], DARK["surface"]),
        "mark_light": mark_svg(LIGHT["primary"], LIGHT["accent"], LIGHT["primary"]),
        "mark_dark": mark_svg(DARK["primary"], DARK["accent"], DARK["text"]),
        "mono_black": mono_svg("#000000"),
        "mono_white": mono_svg("#FFFFFF"),
    }
    paths: dict[str, Path] = {}
    for name, content in files.items():
        path = SVG_DIR / f"voice2type-{name.replace('_', '-')}.svg"
        path.write_text(content, encoding="utf-8", newline="\n")
        paths[name] = path
    return paths


def find_magick() -> str:
    exe = shutil.which("magick")
    if not exe:
        raise SystemExit("ImageMagick (magick) is required to rasterize the logo sources")
    return exe


def render(magick: str, svg: Path, png: Path, size: int) -> None:
    png.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        [magick, "-background", "none", "-density", "384", str(svg), "-resize", f"{size}x{size}", str(png)],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def main() -> int:
    magick = find_magick()
    svgs = write_sources()
    PNG_DIR.mkdir(parents=True, exist_ok=True)
    MONO_DIR.mkdir(parents=True, exist_ok=True)
    sizes = [16, 24, 32, 48, 64, 128, 256, 512, 1024]
    rendered: dict[int, Path] = {}
    for size in sizes:
        png = PNG_DIR / f"voice2type-{size}.png"
        render(magick, svgs["app_icon"], png, size)
        rendered[size] = png
    for size in [16, 24, 32, 48, 64]:
        render(magick, svgs["mark_light"], PNG_DIR / f"voice2type-mark-{size}.png", size)
        render(magick, svgs["mono_black"], MONO_DIR / f"voice2type-mono-black-{size}.png", size)
        render(magick, svgs["mono_white"], MONO_DIR / f"voice2type-mono-white-{size}.png", size)
        render(
            magick,
            svgs["mono_black"],
            MONO_DIR / f"voice2type-tray-template-{size}.png",
            size,
        )
    ico_sizes = [16, 24, 32, 48, 64, 128, 256]
    ico_layers = [str(rendered[size]) for size in ico_sizes]
    subprocess.run([magick, *ico_layers, str(OUT / "voice2type.ico")], check=True, stderr=subprocess.DEVNULL)
    write_icns(rendered)
    print(f"rendered {len(sizes)} PNG sizes, ICO and ICNS into {OUT}")
    return 0


def png_chunk(kind: bytes, data: bytes) -> bytes:
    return struct.pack(">I", len(data) + 8) + kind + data


def write_icns(rendered: dict[int, Path]) -> None:
    entries = [
        (b"icp4", 16),
        (b"icp5", 32),
        (b"icp6", 64),
        (b"ic07", 128),
        (b"ic08", 256),
        (b"ic09", 512),
        (b"ic10", 1024),
        (b"ic11", 32),
        (b"ic12", 64),
        (b"ic13", 256),
        (b"ic14", 512),
    ]
    body = bytearray()
    for kind, size in entries:
        data = rendered[size].read_bytes()
        body += png_chunk(kind, data)
    header = b"icns" + struct.pack(">I", 8 + len(body))
    (OUT / "voice2type.icns").write_bytes(header + bytes(body))


if __name__ == "__main__":
    sys.exit(main())
