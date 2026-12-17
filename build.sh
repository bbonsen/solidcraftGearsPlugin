#!/usr/bin/env bash
# Builds gears-<version>.zip (VERSION in tools/make_manifest.py), ready for SolidCraft's Preferences > Plugins > Install plugin…
# Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-tools
set -euo pipefail
cd "$(dirname "$0")"
# One version for the manifest and the archive: the generator's VERSION (#4).
VERSION=$(python3 -c "import re; print(re.search(r'^VERSION = \"([0-9]+\.[0-9]+\.[0-9]+)\"', open('tools/make_manifest.py').read(), re.M).group(1))")
export VERSION
python3 tools/make_manifest.py
cargo test --quiet
cargo build --release --target wasm32-unknown-unknown
wasm-tools component new target/wasm32-unknown-unknown/release/gears.wasm -o package/gears.wasm
wasm-tools validate package/gears.wasm
rm -f "gears-$VERSION.zip"
python3 - <<'PY'
import os, zipfile
v = os.environ["VERSION"]
with zipfile.ZipFile(f"gears-{v}.zip", "w", zipfile.ZIP_DEFLATED) as z:
    for f in ("plugin.json", "gears.wasm"):
        z.write(f"package/{f}", f"gears-{v}/{f}")
    z.write("LICENSE", f"gears-{v}/LICENSE")
    # The Gear command's icon and the Type dropdown's pictures, named by x-solidcraft-icon in plugin.json.
    z.write("icons/gear-command.svg", f"gears-{v}/icons/gear.svg")
    import json
    for option in json.load(open("package/plugin.json"))["runtime"]["entries"][0]["input_schema"]["properties"]["type"]["oneOf"]:
        name = option["x-solidcraft-icon"].split("/")[-1]
        z.write(f"icons/{name}", f"gears-{v}/{option['x-solidcraft-icon']}")
PY
echo "built gears-$VERSION.zip"
