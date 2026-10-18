"""The OFA icon: one set of shapes, drawn as SVG here and rasterized by
generate-raster-icons.py, so every export comes from the same geometry.

An open ring (the O of OFA) holds a terminal prompt, and three small nodes sit
on the ring: agents orbiting the work. The shapes use flat colors, no
gradients or shadows, and stay readable at 16 px. Standard library only.
"""
import math

CENTER = 512
RING_OUTER = 290
RING_INNER = 200
NODE_DISTANCE = 330
NODE_RADIUS = 52
# Clockwise from the top, so one node sits above and two below.
NODE_ANGLES = (-90, 30, 150)
# The prompt chevron and its cursor, relative to the center.
CHEVRON = ((-100, -120), (-45, -120), (55, 0), (-45, 120), (-100, 120), (0, 0))
CURSOR = (30, 66, 132, 118)  # left, top, right, bottom

# (tile background, mark, accent badge) per variant.
PALETTES = {
    "stable": ("#111827", "#f4f1e9", "#2dd4bf"),
    "worktree": ("#8e2b38", "#f4f1e9", "#ffb4a2"),
}
BADGE = {"center": (880, 164), "radius": 118, "fill": "#e5484d", "dot": "#ffffff", "dot_radius": 42}
# The macOS tile: 896 px, centered in the 1024 px design canvas.
TILE = {"x": 64, "y": 64, "size": 896, "radius": 192}

KAPPA = 0.5522847498


def circle_path(cx, cy, r, clockwise=True):
    """A circle as four cubic Beziers; absolute M, C, Z commands only."""
    k = KAPPA * r
    if clockwise:
        points = [(cx + r, cy), (cx, cy + r), (cx - r, cy), (cx, cy - r)]
        controls = [
            ((cx + r, cy + k), (cx + k, cy + r)),
            ((cx - k, cy + r), (cx - r, cy + k)),
            ((cx - r, cy - k), (cx - k, cy - r)),
            ((cx + k, cy - r), (cx + r, cy - k)),
        ]
    else:
        points = [(cx + r, cy), (cx, cy - r), (cx - r, cy), (cx, cy + r)]
        controls = [
            ((cx + r, cy - k), (cx + k, cy - r)),
            ((cx - k, cy - r), (cx - r, cy - k)),
            ((cx - r, cy + k), (cx - k, cy + r)),
            ((cx + k, cy + r), (cx + r, cy + k)),
        ]
    parts = [f"M {points[0][0]:g} {points[0][1]:g}"]
    for (c1, c2), end in zip(controls, points[1:] + points[:1]):
        parts.append(
            f"C {c1[0]:g} {c1[1]:g} {c2[0]:g} {c2[1]:g} {end[0]:g} {end[1]:g}"
        )
    parts.append("Z")
    return " ".join(parts)


def polygon_path(points):
    head, *rest = points
    commands = [f"M {head[0]:g} {head[1]:g}"]
    commands += [f"L {x:g} {y:g}" for x, y in rest]
    commands.append("Z")
    return " ".join(commands)


def node_centers():
    return [
        (
            CENTER + NODE_DISTANCE * math.cos(math.radians(angle)),
            CENTER + NODE_DISTANCE * math.sin(math.radians(angle)),
        )
        for angle in NODE_ANGLES
    ]


def mark_path():
    """The ring, prompt chevron, and cursor as one even-odd path."""
    chevron = [(CENTER + x, CENTER + y) for x, y in CHEVRON]
    left, top, right, bottom = (
        CURSOR[0] + CENTER, CURSOR[1] + CENTER, CURSOR[2] + CENTER, CURSOR[3] + CENTER,
    )
    cursor = [(left, top), (right, top), (right, bottom), (left, bottom)]
    return " ".join(
        [
            circle_path(CENTER, CENTER, RING_OUTER),
            circle_path(CENTER, CENTER, RING_INNER, clockwise=False),
            polygon_path(chevron),
            polygon_path(cursor),
        ]
    )


def nodes_path():
    return " ".join(circle_path(x, y, NODE_RADIUS) for x, y in node_centers())


def glyph(mark, accent):
    return (
        f'<path id="mark" d="{mark_path()}" transform="translate(0 0) scale(1 1)" '
        f'fill="{mark}" fill-rule="evenodd" />\n'
        f'  <path id="agents" d="{nodes_path()}" fill="{accent}" />'
    )


def svg(kind, variant):
    """`tile` (macOS), `square` (full bleed), `linux` (disc), or `badge`."""
    background, mark, accent = PALETTES[variant]
    title = "OFA"
    desc = {
        "tile": "An open ring holding a terminal prompt, with three agent nodes, on a rounded tile.",
        "square": "An open ring holding a terminal prompt, with three agent nodes, on a square.",
        "linux": "An open ring holding a terminal prompt, with three agent nodes, on a disc.",
        "badge": "The OFA icon with a red notification badge.",
    }[kind]
    view = "0 0 1024 1024" if kind != "badge" else "-24 -96 1128 1128"
    if kind == "linux":
        shape = f'<circle cx="512" cy="512" r="448" fill="{background}" />'
    elif kind == "square":
        shape = f'<rect x="0" y="0" width="1024" height="1024" fill="{background}" />'
    else:
        shape = (
            f'<rect x="{TILE["x"]}" y="{TILE["y"]}" width="{TILE["size"]}" '
            f'height="{TILE["size"]}" rx="{TILE["radius"]}" fill="{background}" />'
        )
    extra = ""
    if kind == "badge":
        cx, cy = BADGE["center"]
        extra = (
            f'\n  <circle cx="{cx}" cy="{cy}" r="{BADGE["radius"]}" fill="{BADGE["fill"]}" />'
            f'\n  <circle cx="{cx}" cy="{cy}" r="{BADGE["dot_radius"]}" fill="{BADGE["dot"]}" />'
        )
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" '
        f'viewBox="{view}" role="img" aria-labelledby="title desc">\n'
        f'  <title id="title">{title}</title>\n'
        f'  <desc id="desc">{desc}</desc>\n'
        f"  {shape}\n  {glyph(mark, accent)}{extra}\n</svg>\n"
    )
