#!/usr/bin/env python3
"""Generate the LAFLIX app icon source (1024x1024 PNG) for the Tauri icon pipeline.

Usage:
    python scripts/gen_icon.py
Then (from apps/desktop):
    npx @tauri-apps/cli@2 icon app-icon.png
"""
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "apps" / "desktop" / "app-icon.png"


def rounded_mask(size: int, radius: int) -> Image.Image:
    mask = Image.new("L", (size, size), 0)
    draw = ImageDraw.Draw(mask)
    draw.rounded_rectangle((0, 0, size - 1, size - 1), radius=radius, fill=255)
    return mask


def main() -> None:
    size = 1024
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    tile = Image.new("RGBA", (size, size), (229, 9, 20, 255))
    draw = ImageDraw.Draw(tile)
    s = size / 56.0
    # Heavy custom "L" (matches the in-app SVG mark: M15 11 h12 v22 h17 v12 H15 Z)
    draw.polygon([(15 * s, 11 * s), (27 * s, 11 * s), (27 * s, 33 * s), (44 * s, 33 * s), (44 * s, 45 * s), (15 * s, 45 * s)], fill=(255, 255, 255, 255))
    # Forward play-cut in the top-right quadrant
    draw.polygon([(34.5 * s, 11 * s), (46 * s, 11 * s), (46 * s, 22.5 * s)], fill=(255, 255, 255, 235))
    # Subtle top highlight on the stem
    draw.rectangle([15 * s, 11 * s, 27 * s, 14.2 * s], fill=(255, 255, 255, 90))
    img.paste(tile, (0, 0), rounded_mask(size, int(13 * s)))
    OUT.parent.mkdir(parents=True, exist_ok=True)
    img.save(OUT)
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
