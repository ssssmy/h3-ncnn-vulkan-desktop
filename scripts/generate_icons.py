#!/usr/bin/env python3
"""Generate placeholder app icons for local development builds."""

from pathlib import Path

from PIL import Image, ImageDraw


def make(size: int) -> Image.Image:
    img = Image.new("RGBA", (size, size), (15, 110, 86, 255))
    draw = ImageDraw.Draw(img)
    margin = size // 6
    draw.rounded_rectangle(
        (margin, margin, size - margin, size - margin),
        radius=max(size // 6, 1),
        fill=(247, 248, 245, 255),
    )
    draw.ellipse(
        (size * 0.32, size * 0.32, size * 0.68, size * 0.68),
        fill=(15, 110, 86, 255),
    )
    return img


def main() -> None:
    root = Path(__file__).resolve().parents[1] / "src-tauri" / "icons"
    root.mkdir(parents=True, exist_ok=True)

    for size, name in [(32, "32x32.png"), (128, "128x128.png"), (256, "128x128@2x.png")]:
        make(size).save(root / name)

    make(512).save(root / "icon.png")

    images = [make(size) for size in (16, 32, 48, 64, 128, 256)]
    images[0].save(
        root / "icon.ico",
        format="ICO",
        sizes=[(image.width, image.height) for image in images],
    )

    # Placeholder for cross-platform config completeness on Windows.
    make(512).save(root / "icon.icns")
    print("generated", sorted(path.name for path in root.iterdir()))


if __name__ == "__main__":
    main()
