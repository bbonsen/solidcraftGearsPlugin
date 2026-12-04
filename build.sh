#!/usr/bin/env bash
# Builds gears-0.12.2.zip, ready for SolidCraft's Preferences > Plugins > Install plugin…
# Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-tools
set -euo pipefail
cd "$(dirname "$0")"
cargo test --quiet
cargo build --release --target wasm32-unknown-unknown
wasm-tools component new target/wasm32-unknown-unknown/release/gears.wasm -o package/gears.wasm
wasm-tools validate package/gears.wasm
rm -f gears-0.12.2.zip
python3 - <<'PY'
import zipfile
with zipfile.ZipFile("gears-0.12.2.zip", "w", zipfile.ZIP_DEFLATED) as z:
    for f in ("plugin.json", "gears.wasm"):
        z.write(f"package/{f}", f"gears-0.12.2/{f}")
    z.write("LICENSE", "gears-0.12.2/LICENSE")
    # The Gear command's icon, named by x-solidcraft-icon in plugin.json.
    z.write("icons/gear-command.svg", "gears-0.12.2/icons/gear.svg")
PY
echo "built gears-0.12.2.zip"
