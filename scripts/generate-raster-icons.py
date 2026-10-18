#!/usr/bin/env python3
"""Render the OFA icon's PNG, .icns and .ico exports (needs Pillow).

The shapes come from ofa_icon_art.py, the same ones the SVGs are written
from. macOS sizes use Apple's per-resolution margins (see assets/icons/README.md);
`just icons` on macOS can regenerate the same files, and Assets.car, from the SVGs.
"""
import io
import struct
import sys
from pathlib import Path

from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ofa_icon_art as art  # noqa: E402

ASSETS = Path(__file__).resolve().parents[1] / "assets/icons"
SCALE = 4  # supersampling
# Apple's margins for each pixel size.
MACOS_INSETS = {16: 1, 32: 2, 64: 6, 128: 12, 256: 25, 512: 50, 1024: 100}
# .icns entries: OSType and pixel size, which iconutil reads as the 10
# standard and Retina representations.
ICNS = [
    (b"icp4", 16), (b"ic11", 32), (b"icp5", 32), (b"ic12", 64), (b"ic07", 128),
    (b"ic13", 256), (b"ic08", 256), (b"ic14", 512), (b"ic09", 512), (b"ic10", 1024),
]


def hex_rgb(value):
    return tuple(int(value[i:i + 2], 16) for i in (1, 3, 5))


class Canvas:
    """Draws design-space shapes (1024 units) scaled and offset into pixels."""

    def __init__(self, pixels, factor, dx, dy):
        self.pixels, self.factor, self.dx, self.dy = pixels, factor, dx, dy
        self.size = pixels * SCALE
        self.image = Image.new("RGBA", (self.size, self.size), (0, 0, 0, 0))

    def point(self, x, y):
        return ((x * self.factor + self.dx) * SCALE, (y * self.factor + self.dy) * SCALE)

    def length(self, value):
        return value * self.factor * SCALE

    def paint(self, color, draw):
        mask = Image.new("L", (self.size, self.size), 0)
        draw(ImageDraw.Draw(mask))
        self.image.paste(Image.new("RGBA", (self.size, self.size), (*hex_rgb(color), 255)), mask=mask)

    def circle(self, color, cx, cy, r):
        x, y = self.point(cx, cy)
        radius = self.length(r)
        self.paint(color, lambda d: d.ellipse((x - radius, y - radius, x + radius, y + radius), fill=255))

    def ring(self, color, cx, cy, outer, inner):
        x, y = self.point(cx, cy)
        o, i = self.length(outer), self.length(inner)

        def draw(d):
            d.ellipse((x - o, y - o, x + o, y + o), fill=255)
            d.ellipse((x - i, y - i, x + i, y + i), fill=0)

        self.paint(color, draw)

    def polygon(self, color, points):
        scaled = [self.point(x, y) for x, y in points]
        self.paint(color, lambda d: d.polygon(scaled, fill=255))

    def rounded(self, color, x0, y0, x1, y1, radius):
        a, b = self.point(x0, y0), self.point(x1, y1)
        self.paint(color, lambda d: d.rounded_rectangle((*a, *b), radius=self.length(radius), fill=255))

    def rectangle(self, color, x0, y0, x1, y1):
        a, b = self.point(x0, y0), self.point(x1, y1)
        self.paint(color, lambda d: d.rectangle((*a, *b), fill=255))

    def result(self):
        return self.image.resize((self.pixels, self.pixels), Image.LANCZOS)


def draw_mark(canvas, variant):
    _, mark, accent = art.PALETTES[variant]
    c = art.CENTER
    canvas.ring(mark, c, c, art.RING_OUTER, art.RING_INNER)
    canvas.polygon(mark, [(c + x, c + y) for x, y in art.CHEVRON])
    left, top, right, bottom = art.CURSOR
    canvas.rectangle(mark, c + left, c + top, c + right, c + bottom)
    for x, y in art.node_centers():
        canvas.circle(accent, x, y, art.NODE_RADIUS)


def render(kind, variant, pixels, inset=None):
    """`tile` with a macOS inset, `square` full bleed, or `badge`."""
    background = art.PALETTES[variant][0]
    tile = art.TILE
    if kind == "tile":
        inset = MACOS_INSETS[pixels] if inset is None else inset
        factor = (pixels - 2 * inset) / tile["size"]
        canvas = Canvas(pixels, factor, inset - tile["x"] * factor, inset - tile["y"] * factor)
        canvas.rounded(
            background, tile["x"], tile["y"], tile["x"] + tile["size"], tile["y"] + tile["size"], tile["radius"]
        )
    elif kind == "square":
        factor = pixels / 1024
        canvas = Canvas(pixels, factor, 0, 0)
        canvas.rectangle(background, 0, 0, 1024, 1024)
    else:  # badge: the SVG's viewBox is -24 -96 1128 1128
        factor = pixels / 1128
        canvas = Canvas(pixels, factor, 24 * factor, 96 * factor)
        canvas.rounded(
            background, tile["x"], tile["y"], tile["x"] + tile["size"], tile["y"] + tile["size"], tile["radius"]
        )
    draw_mark(canvas, variant)
    if kind == "badge":
        cx, cy = art.BADGE["center"]
        canvas.circle(art.BADGE["fill"], cx, cy, art.BADGE["radius"])
        canvas.circle(art.BADGE["dot"], cx, cy, art.BADGE["dot_radius"])
    return canvas.result()


def png_bytes(image):
    buffer = io.BytesIO()
    image.save(buffer, "PNG", optimize=True)
    return buffer.getvalue()


def icns(variant):
    entries = b""
    for code, pixels in ICNS:
        data = png_bytes(render("tile", variant, pixels))
        entries += code + struct.pack(">I", len(data) + 8) + data
    return b"icns" + struct.pack(">I", len(entries) + 8) + entries


def write(path, data):
    path.write_bytes(data)
    print(f"Generated {path.relative_to(ASSETS.parents[1])}")


def main():
    for variant, tile_png, square_png, icns_name in (
        ("stable", "herdr-ui-icon-clean.png", "herdr-icon-square-clean.png", "Herdr.icns"),
        ("worktree", "herdr-worktree-1024.png", "herdr-square-worktree-1024.png", "Herdr-worktree.icns"),
    ):
        write(ASSETS / tile_png, png_bytes(render("tile", variant, 1024)))
        # The legacy square export is opaque.
        square = render("square", variant, 1024).convert("RGB")
        write(ASSETS / square_png, png_bytes(square))
        write(ASSETS / icns_name, icns(variant))
    badge = png_bytes(render("badge", "stable", 1024))
    write(ASSETS / "herdr-ui-icon-badge.png", badge)
    site = ASSETS.parents[1] / "site/assets/herdr-ui-icon-badge.png"
    write(site, badge)
    # One multi-size Windows icon for the executable, installer, and shortcuts.
    master = render("tile", "stable", 1024, inset=64)
    ico = io.BytesIO()
    master.save(ico, "ICO", sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
    write(ASSETS / "ofa.ico", ico.getvalue())
    # The phone web app's install icons (crates/ofa/src/remote/assets.rs).
    for pixels in (192, 512):
        pwa = render("tile", "stable", pixels, inset=pixels // 16)
        write(ASSETS / f"ofa-pwa-{pixels}.png", png_bytes(pwa))


if __name__ == "__main__":
    main()
