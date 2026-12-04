#!/usr/bin/env python3
"""Writes icons/gear-command.svg, the Gear command's icon, from the plugin's own spur profile.

Drawn as SolidCraft's modelling-feature icons are (crates/look/icons/STYLE_GUIDE.md): one
isometric volume with the style guide's projection, ink outlines 2.55 wide with round caps and
joins, and only icon palette roles, so it follows the theme, the accent and colour-vision
settings. The gear is the result, so it takes the active (blue) roles: top face active-1, sides
active-2.

Needs shapely (the silhouette is the union of the top, the bottom and the side walls).
Run from the repository root: python3 tools/make_plugin_icon.py
"""
import json
import math
import pathlib
import subprocess
import sys

from shapely.geometry import Polygon
from shapely.ops import unary_union

INK, ACTIVE_1, ACTIVE_2 = "#34465b", "#b9ddf8", "#328bd3"
OUTLINE = 2.55

root = pathlib.Path(__file__).resolve().parent.parent
# Few, big teeth stay legible down to the 16 px menu rows.
TEETH = int(sys.argv[1]) if len(sys.argv) > 1 else 8
OUT = sys.argv[2] if len(sys.argv) > 2 else "icons/gear-command.svg"
gear = json.loads(subprocess.run(
    ["cargo", "run", "-q", "--example", "profile_json", "--", str(TEETH), "0.38"],
    cwd=root, check=True, capture_output=True, text=True).stdout)
plan = gear["points"]
r_tip = gear["tip"]
height = 0.55 * r_tip          # face width, as a share of the tip radius: a sturdy gear
bore = 0.30 * r_tip

def iso(x, y, z):
    """The style guide's projection (before scaling): x right/down, y left/down, z up."""
    return ((x - y) * math.sqrt(3) / 2, (x + y) / 2 - z)

top = [iso(x, y, height) for x, y in plan]
bottom = [iso(x, y, 0.0) for x, y in plan]
walls = [Polygon([bottom[i], bottom[i - 1], top[i - 1], top[i]]) for i in range(len(plan))]
walls = [w for w in walls if w.is_valid and w.area > 1e-9]
silhouette = unary_union([Polygon(top), Polygon(bottom), *walls]).buffer(0)
hole = [iso(bore * math.cos(a), bore * math.sin(a), height) for a in (2 * math.pi * k / 72 for k in range(72))]

# Fit inside 5..59 (strokes included), centred on (32, 32).
minx, miny, maxx, maxy = silhouette.bounds
scale = (54 - OUTLINE) / max(maxx - minx, maxy - miny)
cx, cy = (minx + maxx) / 2, (miny + maxy) / 2
def screen(p):
    return (32 + (p[0] - cx) * scale, 32 + (p[1] - cy) * scale)

def path(points):
    pts = [screen(p) for p in points]
    return "M" + " L".join(f"{x:.2f} {y:.2f}" for x, y in pts) + " Z"

outline = list(silhouette.exterior.coords)[:-1]
svg = f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <title>Gear</title>
  <path d="{path(outline)}" fill="{ACTIVE_2}" stroke="{INK}" stroke-width="{OUTLINE}" stroke-linejoin="round" stroke-linecap="round"/>
  <path d="{path(top)} {path(hole)}" fill="{ACTIVE_1}" fill-rule="evenodd" stroke="{INK}" stroke-width="{OUTLINE}" stroke-linejoin="round" stroke-linecap="round"/>
</svg>
'''
out = root / OUT
out.write_text(svg, encoding="utf-8")
print(f"{out.relative_to(root)}: {len(svg.encode())} bytes")
