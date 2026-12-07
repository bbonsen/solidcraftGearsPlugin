#!/usr/bin/env python3
"""Draws bevel and hypoid pairs as the plugin builds and places them, for checking by eye.
Needs matplotlib. Run from the repository root: python3 tools/preview_pair.py <out.png>"""
import json, subprocess, sys
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from mpl_toolkits.mplot3d.art3d import Poly3DCollection

def pair(*args):
    out = subprocess.run(["cargo", "run", "-q", "--release", "--example", "pair_mesh_json", "--", *args],
                         check=True, capture_output=True, text=True).stdout
    return json.loads(out)

def draw(ax, rings, colour):
    # Side walls of the sweep, without what the back and front cone trims cut away.
    faces = []
    for a, b in zip(rings, rings[1:]):
        n = len(a)
        for i in range(n):
            quad = [a[i], a[(i + 1) % n], b[(i + 1) % n], b[i]]
            if all(q[3] for q in quad):
                faces.append([q[:3] for q in quad])
    ax.add_collection3d(Poly3DCollection(faces, facecolors=colour, edgecolor="none", alpha=1.0, shade=True))

cases = [("Bevel pair 20:40 (straight teeth)", pair("bevel", "20", "40")),
         ("Hypoid pair 37:11, spiral 30°, offset 8 mm", pair("hypoid", "37", "11", "30", "8"))]
fig = plt.figure(figsize=(12, 5.6), dpi=110)
for i, (title, p) in enumerate(cases):
    ax = fig.add_subplot(1, 2, i + 1, projection="3d")
    draw(ax, p["gear"], "#7fb2e5")
    draw(ax, p["mate"], "#e5a46f")
    pts = [q[:3] for part in (p["gear"], p["mate"]) for ring in part for q in ring if q[3]]
    lo = [min(q[k] for q in pts) for k in range(3)]
    hi = [max(q[k] for q in pts) for k in range(3)]
    c = [(a + b) / 2 for a, b in zip(lo, hi)]
    r = max(b - a for a, b in zip(lo, hi)) / 2
    ax.set_xlim(c[0] - r, c[0] + r); ax.set_ylim(c[1] - r, c[1] + r); ax.set_zlim(c[2] - r, c[2] + r)
    ax.set_box_aspect((1, 1, 1)); ax.view_init(elev=24, azim=-58); ax.set_axis_off()
    ax.set_title(title, fontsize=11)
plt.tight_layout()
plt.savefig(sys.argv[1] if len(sys.argv) > 1 else "pairs.png")
