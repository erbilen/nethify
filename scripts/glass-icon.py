"""Makes the app icon of glass: the mark of Nethify on the glass that the app uses for what is chosen.

    python scripts/glass-icon.py

Needs Pillow and NumPy. Every size is drawn by itself, so that the edge stays a fine line in all of them.
"""
import io
import struct
from pathlib import Path

import numpy as np
from PIL import Image
from PIL.PngImagePlugin import PngInfo

ASSETS = Path(__file__).resolve().parent.parent / "assets"
SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)
# The glass: its gray and how much of what is behind it stays hidden. On the dark page of the
# settings that is the gray of a chosen button there, and on white the mark can still be read.
GRAY, HIDES = 124 / 255, 0.78


def mark(size):
    """The three black lines of the logo."""
    logo = np.asarray(Image.open(ASSETS / "nethify_logo.png").convert("RGBA").resize((size, size), Image.BICUBIC)) / 255
    y, x = (np.mgrid[0:size, 0:size] + 0.5) / size - 0.5
    return np.clip(1 - (logo[..., 0] - 0.07) / 0.86, 0, 1) * (logo[..., 3] > 0.99) * (np.hypot(x, y) < 0.45)


def draw(n):
    fine = max(4, -(-1024 // n))
    size = n * fine
    y, x = (np.mgrid[0:size, 0:size] + 0.5) / size - 0.5
    far = np.hypot(x, y)
    inside = 0.488 - far
    disc = np.clip(inside * size + 0.5, 0, 1)
    # Light comes from above and below, less from the sides.
    side = 0.5 + 0.5 * np.abs(y / np.maximum(far, 1e-6)) ** 1.5
    line = max(1 / n, 0.010)
    rim = np.clip(1.5 - np.abs(inside - line / 2) / line * 2, 0, 1) * 0.44 * side
    glow = 0.13 * np.exp(-np.clip(inside, 0, 1) / 0.055) * side
    white = np.maximum(rim, glow)
    alpha = HIDES + (1 - HIDES) * white
    gray = (GRAY * HIDES * (1 - white) + white) / alpha
    bars = mark(size) * 0.97
    gray = (bars + gray * alpha * (1 - bars)) / (bars + alpha * (1 - bars))
    alpha = (bars + alpha * (1 - bars)) * disc
    # Averages the light, not the bare color, so the edge does not get dark.
    small = lambda a: a.reshape(n, fine, n, fine).mean((1, 3))
    seen = small(alpha)
    gray = small(gray * alpha) / np.maximum(seen, 1e-6)
    pixels = np.dstack([gray] * 3 + [seen])
    return Image.fromarray((pixels.clip(0, 1) * 255 + 0.5).astype(np.uint8), "RGBA")


def png(image):
    # By this the app knows its own files in the folders of a Linux desktop.
    note = PngInfo()
    note.add_text("Software", "Nethify icon")
    out = io.BytesIO()
    image.save(out, "PNG", optimize=True, pnginfo=note)
    return out.getvalue()


def ico(images):
    entries, data, at = b"", b"", 6 + 16 * len(images)
    for image in images:
        one, n = png(image), image.width % 256
        entries += struct.pack("<BBBBHHII", n, n, 0, 0, 1, 32, len(one), at + len(data))
        data += one
    return struct.pack("<HHH", 0, 1, len(images)) + entries + data


if __name__ == "__main__":
    (ASSETS / "icons/liquid.png").write_bytes(png(draw(512)))
    (ASSETS / "icons/liquid.ico").write_bytes(ico([draw(n) for n in SIZES]))
