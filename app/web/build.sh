#!/usr/bin/env sh
set -eu
cd "$(dirname "$0")/../.."
redraw_config=$(python3 app/web/slint-redraw.py)
cargo build --locked --release --config "$redraw_config" -p arx-demo --lib --target wasm32-unknown-unknown
mkdir -p target/site
"${WASM_BINDGEN:-wasm-bindgen}" --target web --no-typescript --out-dir target/site/pkg target/wasm32-unknown-unknown/release/arx_demo.wasm
# Select winit 0.30's contentRect × devicePixelRatio path for the demo canvas.
# Chromium device mode can return host pixels for devicePixelContentBoxSize (crbug.com/40887901).
bindings=target/site/pkg/arx_demo.js
awk '
    /const ret = ResizeObserverEntry\.prototype;/ { sub(/ResizeObserverEntry\.prototype/, "{}"); matches++ }
    { print }
    END { if (matches != 1) { print "Review winit canvas sizing for these Wasm bindings" > "/dev/stderr"; exit 1 } }
' "$bindings" > "$bindings.tmp"
mv "$bindings.tmp" "$bindings"
python3 i18n/check.py --web target/site/index.html
