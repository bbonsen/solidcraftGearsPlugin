#!/usr/bin/env python3
"""Writes icons/banner.png, the README's first picture (SolidCraft's plugin list shows it): the
title beside a 3D scene of the gear types, rendered from models the plugin itself built.

1. Build the models in SolidCraft's engine (one STL per body):
   (cd engine-check && cargo run --release --bin banner_meshes -- /tmp/gear-meshes)
2. Render: python3 tools/make_banner.py /tmp/gear-meshes

Needs Node.js with Playwright and Chromium; three.js is fetched with npm into a cache folder.
"""
import http.server
import json
import os
import pathlib
import subprocess
import sys
import threading

root = pathlib.Path(__file__).resolve().parent.parent
meshes = pathlib.Path(sys.argv[1]).resolve()
cache = pathlib.Path(os.environ.get("XDG_CACHE_HOME", pathlib.Path.home() / ".cache")) / "gears-banner"
THREE = "0.169.0"
if not (cache / "node_modules" / "three" / "package.json").exists():
    cache.mkdir(parents=True, exist_ok=True)
    subprocess.run(["npm", "install", "--prefix", str(cache), f"three@{THREE}"], check=True)

W, H = 1280, 640
SCENE_W = 820
STEEL = {"color": "#c9ced6", "metalness": 0.35, "roughness": 0.42}
DARK = {"color": "#7d8794", "metalness": 0.4, "roughness": 0.45}
BRASS = {"color": "#d9a74a", "metalness": 0.55, "roughness": 0.36}
ACCENT = {"color": "#e0663c", "metalness": 0.15, "roughness": 0.5}


def parts(key, *materials):
    return [[f"m/{key}.{i}.stl", m] for i, m in enumerate(materials)]


# Model coordinates: mm, Z up, each model's own origin; `place` puts it on the floor, after
# turning it `spin` degrees about Z. The worm lies across the wheel's rim at the 40 mm centre
# distance (pitch radii 30 and 10), mid-face.
WORM = {"rotate": [90, 0, 0], "at": [40, 18.85, 5]}
ITEMS = [
    {"parts": parts("planetary", "brass", "steel", "steel", "steel", "dark"), "place": [0, 0, 0], "spin": 8},
    {"parts": parts("hypoid", "steel", "accent"), "place": [-95, 110, 0], "spin": 215},
    {"parts": parts("herringbone", "accent"), "place": [15, 128, 0]},
    {"parts": parts("worm-wheel", "brass") + [["m/worm.0.stl", "steel", WORM]], "place": [100, 92, 0], "spin": 250},
    {"parts": parts("cycloidal-drive", "accent", "dark"), "place": [154, -16, 0]},
    {"parts": parts("helical", "steel"), "place": [102, -79, 0]},
    {"parts": parts("bevel", "brass", "steel"), "place": [-118, -62, 0], "spin": 60},
    {"parts": parts("spur", "brass"), "place": [-112, 30, 0]},
    {"parts": parts("cycloidal", "steel", "accent"), "place": [-187, 96, 0], "spin": 300},
    {"parts": parts("rack", "dark", "brass"), "place": [-20, -187, 0], "spin": 37},
]
LAYOUT = {
    "width": W, "height": H, "items": ITEMS, "edge": "#2b2f36", "shadow": 0.22,
    "materials": {"steel": STEEL, "dark": DARK, "brass": BRASS, "accent": ACCENT},
    "camera": {"from": [420, 520, 520], "at": [20, 30, 0], "size": 128, "focus": SCENE_W},
}
ARGS = json.loads(os.environ.get("BANNER_LAYOUT", "{}"))
LAYOUT["camera"].update(ARGS.get("camera", {}))

page = f"""<!doctype html><html><head><meta charset="utf-8">
<script type="importmap">{{"imports": {{"three": "/three/build/three.module.js", "three/addons/": "/three/examples/jsm/"}}}}</script>
<style>
html, body {{ margin: 0; }}
.banner {{ position: relative; width: {W}px; height: {H}px; overflow: hidden;
  background: radial-gradient(ellipse 70% 90% at 72% 55%, #ffffff 0%, #eef1f4 55%, #e2e7ec 100%);
  font-family: "Inter", "Segoe UI", Roboto, Helvetica, Arial, sans-serif; }}
.grid {{ position: absolute; inset: 0;
  background-image: linear-gradient(#d3dae2 1px, transparent 1px), linear-gradient(90deg, #d3dae2 1px, transparent 1px);
  background-size: 32px 32px; opacity: .45;
  -webkit-mask-image: linear-gradient(90deg, #000 0%, rgba(0,0,0,.5) 40%, transparent 75%); }}
.scene {{ position: absolute; right: 0; top: 0; }}
.text {{ position: absolute; left: 72px; top: 0; bottom: 0; display: flex; flex-direction: column; justify-content: center; }}
.kicker {{ display: inline-flex; align-items: center; gap: 10px; font-size: 17px; font-weight: 700; letter-spacing: .22em;
  color: #c4532c; text-transform: uppercase; }}
.kicker::before {{ content: ""; width: 34px; height: 3px; background: #c4532c; border-radius: 2px; }}
h1 {{ margin: 18px 0 0; font-size: 96px; line-height: .98; font-weight: 800; letter-spacing: -.035em; color: #1d2733; }}
h1 span {{ color: #b9852f; }}
.sub {{ margin-top: 26px; font-size: 21px; line-height: 1.45; color: #56626f; max-width: 430px; }}
</style></head><body><div class="banner"><div class="grid"></div>
<div class="scene"></div>
<div class="text"><div class="kicker">SolidCraft plugin</div><h1>Gear<br><span>design</span></h1>
<div class="sub">Twelve gear types, from spur to hypoid, built as editable SolidCraft features</div></div></div>
<script>window.LAYOUT = {json.dumps(LAYOUT)};</script>
<script type="module">
// The scene script appends its canvas to <body>: move it into the banner once it is there.
new MutationObserver(() => {{ const c = document.querySelector('body > canvas'); if (c) document.querySelector('.scene').appendChild(c); }})
  .observe(document.body, {{ childList: true }});
</script>
<script type="module" src="/scene.js"></script></body></html>"""


class Files(http.server.SimpleHTTPRequestHandler):
    def translate_path(self, path):
        path = path.split("?")[0]
        if path == "/":
            return "/dev/null"
        for prefix, base in (("/three/", cache / "node_modules" / "three"), ("/m/", meshes)):
            if path.startswith(prefix):
                return str(base / path[len(prefix):])
        return str(root / "tools" / "banner" / path.lstrip("/"))

    def do_GET(self):
        if self.path == "/":
            body = page.encode()
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        else:
            super().do_GET()

    def log_message(self, *a):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Files)
threading.Thread(target=server.serve_forever, daemon=True).start()
out = pathlib.Path(os.environ.get("BANNER_OUT", root / "icons" / "banner.png"))
script = f"""
const {{ chromium }} = require('playwright');
(async () => {{
  const browser = await chromium.launch({{ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] }});
  const page = await browser.newPage({{ viewport: {{ width: {W}, height: {H} }}, deviceScaleFactor: 2 }});
  page.on('console', m => console.log('page:', m.text()));
  page.on('pageerror', e => console.log('page error:', e.message));
  await page.goto('http://127.0.0.1:{server.server_address[1]}/');
  await page.waitForFunction('window.DONE === true', null, {{ timeout: 240000 }});
  await page.locator('.banner').screenshot({{ path: '{out}' }});
  await browser.close();
}})();"""
subprocess.run(["node", "-e", script], check=True)
print(out)
