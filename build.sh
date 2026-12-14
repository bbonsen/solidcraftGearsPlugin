#!/usr/bin/env bash
# Builds gears-0.15.1.zip, ready for SolidCraft's Preferences > Plugins > Install plugin…
# Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-tools
set -euo pipefail
cd "$(dirname "$0")"
# The zip's name and the packaged manifest must name the same release (#4).
python3 - <<'PY'
import json, re, sys
archive = "0.15.1"
manifest = json.load(open("package/plugin.json"))["version"]
generator = re.search(r'^VERSION = "([^"]+)"', open("tools/make_manifest.py").read(), re.M).group(1)
if not (archive == manifest == generator):
    sys.exit(f"version mismatch: archive {archive}, package/plugin.json {manifest}, "
             f"tools/make_manifest.py {generator}; run python3 tools/make_manifest.py")
PY
cargo test --quiet
cargo build --release --target wasm32-unknown-unknown
wasm-tools component new target/wasm32-unknown-unknown/release/gears.wasm -o package/gears.wasm
wasm-tools validate package/gears.wasm
rm -f gears-0.15.1.zip
python3 - <<'PY'
import zipfile
with zipfile.ZipFile("gears-0.15.1.zip", "w", zipfile.ZIP_DEFLATED) as z:
    for f in ("plugin.json", "gears.wasm"):
        z.write(f"package/{f}", f"gears-0.15.1/{f}")
    z.write("LICENSE", "gears-0.15.1/LICENSE")
    # The Gear command's icon and the Type dropdown's pictures, named by x-solidcraft-icon in plugin.json.
    z.write("icons/gear-command.svg", "gears-0.15.1/icons/gear.svg")
    import json
    for option in json.load(open("package/plugin.json"))["runtime"]["entries"][0]["input_schema"]["properties"]["type"]["oneOf"]:
        name = option["x-solidcraft-icon"].split("/")[-1]
        z.write(f"icons/{name}", f"gears-0.15.1/{option['x-solidcraft-icon']}")
PY
echo "built gears-0.15.1.zip"
