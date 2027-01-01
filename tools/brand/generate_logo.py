"""Builds the Voice2Type icon family from the supplied official logo artwork.

The source artwork is copied byte-for-byte into assets/brand and only resized
with high-quality resampling. It is never redrawn, recoloured or reinterpreted.
"""

from __future__ import annotations

import argparse
import shutil
import struct
import sys
from pathlib import Path

from PIL import Image, ImageOps

ROOT = Path(__file__).resolve().parents[2]
BRAND_DIR = ROOT / "assets" / "brand"
DEFAULT_SOURCE = BRAND_DIR / "voice2type-logo.png"
OUT = ROOT / "assets" / "logo"
PNG_DIR = OUT / "png"

SIZES = [16, 24, 32, 48, 64, 128, 256, 512, 1024]
ICO_SIZES = [16, 24, 32, 48, 64, 128, 256]
ICNS_ENTRIES = [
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


def render(source: Image.Image, size: int) -> Image.Image:
    if size > source.width:
        return source.resize((size, size), Image.Resampling.LANCZOS)
    if size * 2 <= source.width:
        half = source.resize((size * 2, size * 2), Image.Resampling.LANCZOS)
        return half.resize((size, size), Image.Resampling.LANCZOS)
    return source.resize((size, size), Image.Resampling.LANCZOS)


def png_chunk(kind: bytes, data: bytes) -> bytes:
    return struct.pack(">I", len(data) + 8) + kind + data


def write_icns(rendered: dict[int, Image.Image]) -> None:
    body = bytearray()
    for kind, size in ICNS_ENTRIES:
        buffer_path = PNG_DIR / f".icns-{size}-{kind.decode('ascii')}.png"
        rendered[size].save(buffer_path, format="PNG", optimize=True)
        body += png_chunk(kind, buffer_path.read_bytes())
        buffer_path.unlink()
    header = b"icns" + struct.pack(">I", 8 + len(body))
    (OUT / "voice2type.icns").write_bytes(header + bytes(body))


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source", type=Path, default=DEFAULT_SOURCE)
    args = parser.parse_args()
    source_path: Path = args.source
    if not source_path.is_file():
        print(f"logo source not found: {source_path}", file=sys.stderr)
        return 1
    BRAND_DIR.mkdir(parents=True, exist_ok=True)
    PNG_DIR.mkdir(parents=True, exist_ok=True)
    brand_copy = BRAND_DIR / "voice2type-logo.png"
    if source_path.resolve() != brand_copy.resolve():
        shutil.copyfile(source_path, brand_copy)
    with Image.open(brand_copy) as opened:
        opened.load()
        width, height = opened.size
        mode = opened.mode
        frames = getattr(opened, "n_frames", 1)
        has_alpha = mode in ("RGBA", "LA", "PA") or "transparency" in opened.info
        print(f"source: {width}x{height} mode={mode} frames={frames} alpha={has_alpha}")
        source = ImageOps.exif_transpose(opened).convert("RGBA")
    if width != height:
        print("warning: source is not square; padding with transparency", file=sys.stderr)
        side = max(width, height)
        canvas = Image.new("RGBA", (side, side), (0, 0, 0, 0))
        canvas.paste(source, ((side - width) // 2, (side - height) // 2))
        source = canvas
    if width < 1024 or height < 1024:
        print(
            f"warning: source resolution {width}x{height} is below 1024x1024; "
            "sizes above the source are upscaled with Lanczos resampling and may look soft",
            file=sys.stderr,
        )
    rendered: dict[int, Image.Image] = {}
    for size in SIZES:
        image = render(source, size)
        rendered[size] = image
        image.save(PNG_DIR / f"voice2type-{size}.png", format="PNG", optimize=True)
    ico_images = [render(source, size) for size in ICO_SIZES]
    ico_images[-1].save(
        OUT / "voice2type.ico",
        format="ICO",
        sizes=[(size, size) for size in ICO_SIZES],
        append_images=ico_images[:-1],
    )
    write_icns(rendered)
    for size in (32, 64):
        (PNG_DIR / f"voice2type-{size}.rgba").write_bytes(rendered[size].tobytes())
    for obsolete in (
        BRAND_DIR / "voice2type-logo.webp",
        BRAND_DIR / "voice2type-logo-1024.png",
        OUT / "svg",
        OUT / "monochrome",
    ):
        if obsolete.is_dir():
            shutil.rmtree(obsolete)
        elif obsolete.exists():
            obsolete.unlink()
    for obsolete in PNG_DIR.glob("voice2type-mark-*.png"):
        obsolete.unlink()
    print(f"rendered {len(SIZES)} PNG sizes, ICO, ICNS and raw RGBA into {OUT}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
