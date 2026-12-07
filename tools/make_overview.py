#!/usr/bin/env python3
"""Writes icons/overview.png: the twelve gear types, as the Type dropdown shows them, for the
README. Uses the type pictures in icons/ and the titles in tools/make_manifest.py.

Needs Node.js with Playwright and Chromium. Run from the repository root:
python3 tools/make_overview.py
"""
import pathlib
import re
import subprocess
import tempfile

root = pathlib.Path(__file__).resolve().parent.parent
types = re.findall(r'\("([a-z-]+)", "([^"]+)"\)', (root / "tools" / "make_manifest.py").read_text().split("TYPES = [")[1].split("]")[0])
INK, BG, CARD = "#34465b", "#f4f6f8", "#ffffff"

cells = ""
for key, title in types:
    svg = (root / "icons" / f"{key}.svg").read_text()
    cells += f'<div class="card"><div class="pic">{svg}</div><div class="name">{title}</div></div>'
html = f"""<!doctype html><html><head><meta charset="utf-8"><style>
body {{ margin: 0; background: {BG}; font-family: -apple-system, "Segoe UI", Roboto, Helvetica, Arial, sans-serif; }}
.grid {{ display: grid; grid-template-columns: repeat(6, 132px); gap: 14px; padding: 20px; width: max-content; }}
.card {{ background: {CARD}; border-radius: 10px; padding: 14px 8px 10px; text-align: center; color: {INK};
        box-shadow: 0 1px 2px rgba(52, 70, 91, 0.12); }}
.pic {{ width: 84px; height: 84px; margin: 0 auto 8px; }}
.pic svg {{ width: 100%; height: 100%; }}
.name {{ font-size: 13px; font-weight: 600; }}
</style></head><body><div class="grid">{cells}</div></body></html>"""

with tempfile.TemporaryDirectory() as tmp:
    page = pathlib.Path(tmp) / "overview.html"
    page.write_text(html, encoding="utf-8")
    out = root / "icons" / "overview.png"
    script = f"""
const {{ chromium }} = require('playwright');
(async () => {{
  const browser = await chromium.launch();
  const page = await browser.newPage({{ viewport: {{ width: 400, height: 200 }}, deviceScaleFactor: 2 }});
  await page.goto('file://{page}');
  // Fit the window to the grid first: a screenshot cannot reach outside it.
  const box = await page.locator('.grid').boundingBox();
  await page.setViewportSize({{ width: Math.ceil(box.x + box.width), height: Math.ceil(box.y + box.height) }});
  await page.screenshot({{ path: '{out}', clip: await page.locator('.grid').boundingBox() }});
  await browser.close();
}})();"""
    subprocess.run(["node", "-e", script], check=True)
print("icons/overview.png")
