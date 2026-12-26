"""Draws s7daemon's icons: s7daemon.ico (the exe, the tray) and s7daemon-busy.ico (the tray while a
run goes), each at 16, 20, 24, 32, 40, 48, 64 and 256 px. A rounded square in the quick window's
accent with two white arrows chasing each other round a block (a small square from 20 px up): a
block kept in step, legible at 16 px on a light or a dark taskbar. The busy one is the warning
colour of the window.

Run from anywhere: python3 -I tools/s7daemon-app/res/make_icons.py  (needs Pillow)
"""

import math
import os
import sys

from PIL import Image, ImageDraw

ACCENT = (0x3B, 0x82, 0xF6, 255)
BUSY = (0xD2, 0x99, 0x22, 255)
EDGE = (0x1E, 0x40, 0x8A, 255)
BUSY_EDGE = (0x7A, 0x55, 0x0E, 255)
WHITE = (255, 255, 255, 255)
SIZES = (16, 20, 24, 32, 40, 48, 64, 256)
# drawn this many times larger, then scaled down: smooth edges without blurring the strokes
OVER = 8


def arrow_arc(d, cx, cy, r, start, end, width, head):
    """An arc from `start` to `end` degrees (clockwise, as PIL counts) with a head at its end."""
    box = (cx - r, cy - r, cx + r, cy + r)
    d.arc(box, start, end, fill=WHITE, width=int(width))
    a = math.radians(end)
    # the tip a little past the arc's end, along the tangent; the base across the stroke
    tx, ty = -math.sin(a), math.cos(a)
    x, y = cx + r * math.cos(a), cy + r * math.sin(a)
    nx, ny = math.cos(a), math.sin(a)
    tip = (x + tx * head * 1.1, y + ty * head * 1.1)
    left = (x + nx * head - tx * head * 0.2, y + ny * head - ty * head * 0.2)
    right = (x - nx * head - tx * head * 0.2, y - ny * head - ty * head * 0.2)
    d.polygon([tip, left, right], fill=WHITE)


def icon(px, fill, edge):
    n = px * OVER
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    inset = n * 0.03
    radius = n * 0.22
    d.rounded_rectangle(
        (inset, inset, n - inset, n - inset), radius=radius, fill=fill, outline=edge, width=max(OVER, int(n * 0.03))
    )
    c = n / 2
    r = n * 0.27
    width = max(2 * OVER, n * 0.12) if px <= 24 else n * 0.1
    head = max(2.6 * OVER, n * 0.15)
    # two arcs with a gap before each head: the sync's circle of arrows
    arrow_arc(d, c, c, r, 200, 330, width, head)
    arrow_arc(d, c, c, r, 20, 150, width, head)
    if px >= 20:
        b = n * 0.075
        d.rectangle((c - b, c - b, c + b, c + b), fill=WHITE)
    return img.resize((px, px), Image.LANCZOS)


def save(path, fill, edge):
    images = [icon(s, fill, edge) for s in SIZES]
    images[-1].save(path, format="ICO", sizes=[(s, s) for s in SIZES], append_images=images[:-1])


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    save(os.path.join(here, "s7daemon.ico"), ACCENT, EDGE)
    save(os.path.join(here, "s7daemon-busy.ico"), BUSY, BUSY_EDGE)
    if "--preview" in sys.argv:
        # the sizes side by side on a light and a dark strip, the busy one under each, 4 times larger
        width = sum(SIZES[:6]) + 10 * 7
        strip = Image.new("RGBA", (width, 240), (240, 240, 240, 255))
        strip.paste((32, 32, 32, 255), (0, 120, width, 240))
        for top in (0, 120):
            x = 10
            for s in SIZES[:6]:
                strip.alpha_composite(icon(s, ACCENT, EDGE), (x, top + 8))
                strip.alpha_composite(icon(s, BUSY, BUSY_EDGE), (x, top + 64))
                x += s + 10
        strip = strip.resize((strip.width * 4, strip.height * 4), Image.NEAREST)
        strip.save(sys.argv[sys.argv.index("--preview") + 1])

if __name__ == "__main__":
    main()
