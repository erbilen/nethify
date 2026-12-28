"""Draws the icons of the app into assets, in every size.

    python scripts/app-icons.py

Needs Pillow. All of them are the mark of Nethify. The usual one, `glass`, is red; the others have colors of their own.
"""
import io
import math
import re
import struct
from pathlib import Path

from PIL import Image, ImageDraw
from PIL.PngImagePlugin import PngInfo

ASSETS = Path(__file__).resolve().parent.parent / "assets"
# The circle from top to bottom, and the waves.
LOOKS = {
    "glass": (("f0182c", "f0182c"), "121212"),
    "dark": (("343436", "141416"), "f0182c"),
    "graphite": (("4c4c4e", "2a2a2c"), "f4f4f4"),
    "silver": (("e2e2e5", "a4a4a8"), "1c1c1e"),
    "midnight": (("1d1240", "0a0618"), "9471ff"),
    "classic": (("4b2499", "6b45da"), "f8f0ff"),
}
SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)


def gradient(n, ends):
    top, bottom = ([int(c[i:i + 2], 16) for i in (0, 2, 4)] for c in ends)
    line = Image.new("RGB", (1, n))
    for y in range(n):
        k = y / (n - 1)
        line.putpixel((0, y), tuple(round(a + (b - a) * k) for a, b in zip(top, bottom)))
    return line.resize((n, n))


# The circle and its three waves, 24 by 24. `Icon::Spotify` in rust-glass has the same.
MARK = (
    "M12 0C5.4 0 0 5.4 0 12s5.4 12 12 12 12-5.4 12-12S18.66 0 12 0zm5.521 17.34c-.24.359-.66.48-1.021.24-"
    "2.82-1.74-6.36-2.101-10.561-1.141-.418.122-.779-.179-.899-.539-.12-.421.18-.78.54-.9 4.56-1.021 8.52"
    "-.6 11.64 1.32.42.18.479.659.301 1.02zm1.44-3.3c-.301.42-.841.6-1.262.3-3.239-1.98-8.159-2.58-11.939"
    "-1.38-.479.12-1.02-.12-1.14-.6-.12-.48.12-1.021.6-1.141C9.6 9.9 15 10.561 18.72 12.84c.361.181.54.78"
    ".241 1.2zm.12-3.36C15.24 8.4 8.82 8.16 5.16 9.301c-.6.179-1.2-.181-1.38-.721-.18-.601.18-1.2.72-1.38"
    "1 4.26-1.26 11.28-1.02 15.721 1.621.539.3.719 1.02.419 1.56-.299.421-1.02.599-1.559.3z"
)


def outlines(path):
    """The closed lines of a path with M, C, S and Z, as points."""
    tokens = re.findall(r"[a-zA-Z]|-?(?:\d+\.\d+|\.\d+|\d+)", path)
    shapes, line, at, start, handle, command, i = [], [], (0, 0), (0, 0), None, "", 0
    while i < len(tokens):
        if tokens[i].isalpha():
            command, i = tokens[i], i + 1
        if command in "zZ":
            shapes.append(line)
            line, at, handle = [], start, None
            continue
        count = {"m": 1, "s": 2, "c": 3}[command.lower()]
        numbers = [float(t) for t in tokens[i:i + 2 * count]]
        i += 2 * count
        ox, oy = at if command.islower() else (0, 0)
        points = [(ox + numbers[n], oy + numbers[n + 1]) for n in range(0, 2 * count, 2)]
        if count == 1:
            at = start = points[0]
            line, handle = [at], None
            continue
        if count == 2:
            points.insert(0, (2 * at[0] - handle[0], 2 * at[1] - handle[1]) if handle else at)
        a, (b, c, d) = at, points
        for n in range(1, 41):
            t = n / 40
            k = ((1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t ** 3)
            line.append(tuple(sum(w * p[axis] for w, p in zip(k, (a, b, c, d))) for axis in (0, 1)))
        at, handle = d, c
    return shapes


def mark(n, look):
    back, front = LOOKS[look]
    fine = max(4, math.ceil(2048 / n))
    size, room = n * fine, n * fine / 64
    out = gradient(size, back)
    k = (size - 2 * room) / 24
    draw = ImageDraw.Draw(out)
    for wave in outlines(MARK)[1:]:
        draw.polygon([(room + x * k, room + y * k) for x, y in wave], fill="#" + front)
    # A circle around the waves, not the one of the path, which is not quite round.
    circle = Image.new("L", (size, size))
    ImageDraw.Draw(circle).ellipse((room, room, size - 1 - room, size - 1 - room), fill=255)
    out = out.resize((n, n), Image.BOX).convert("RGBA")
    out.putalpha(circle.resize((n, n), Image.BOX))
    return out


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
        bytes_ = png(image)
        n = image.width % 256
        entries += struct.pack("<BBBBHHII", n, n, 0, 0, 1, 32, len(bytes_), at + len(data))
        data += bytes_
    return struct.pack("<HHH", 0, 1, len(images)) + entries + data


# The usual one is where the packages take it from.
(ASSETS / "rustify_logo.png").write_bytes(png(mark(1024, "glass")))
for look in LOOKS:
    usual = look == "glass"
    (ASSETS / ("rustify_logo_512.png" if usual else f"icons/{look}.png")).write_bytes(png(mark(512, look)))
    (ASSETS / ("rustify.ico" if usual else f"icons/{look}.ico")).write_bytes(ico([mark(n, look) for n in SIZES]))
