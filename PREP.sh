#!/usr/bin/env bash
set -euo pipefail
# Invoked from the branch checkout, before the screenshot app starts.
checkout="$PWD"
work="$checkout/.lane/slider-example"
mkdir -p "$work"
cp -R "$checkout/docs/book/plugin-examples/plate-maker-src" "$work/"
mkdir -p "$work/plate-maker-src/wit" "$work/package"
cp "$checkout/crates/craft-plugin/wit/plugin.wit" "$work/plate-maker-src/wit/plugin.wit"
python3 - "$checkout" "$work" <<'PY'
import json, pathlib, sys
checkout, work = map(pathlib.Path, sys.argv[1:])
m = json.loads((checkout / 'docs/book/plugin-examples/plate-maker/plugin.json').read_text())
m['name'] = 'Slider Example'
m['description'] = 'Number field example.'
m['runtime']['entries'][0]['input_schema'] = {
    'type': 'object', 'properties': {
        'width': {'type': 'number', 'title': 'Width', 'unit': 'mm',
                  'default': 10, 'minimum': 1, 'maximum': 50,
                  'multipleOf': 0.5, 'x-solidcraft-widget': 'slider'},
        'count': {'type': 'number', 'title': 'Count', 'default': 0.1,
                  'minimum': 0, 'maximum': 0.3, 'multipleOf': 0.1,
                  'x-solidcraft-widget': 'slider'}
    }
}
(work / 'package/plugin.json').write_text(json.dumps(m, indent=2) + '\n')
PY
# Prerequisites from the book; install tools only if the runner lacks them.
rustup target add wasm32-unknown-unknown
if ! command -v wasm-tools >/dev/null 2>&1; then
    cargo install wasm-tools
fi
cd "$work/plate-maker-src"
export CARGO_TARGET_DIR="$work/target"
cargo build --release --target wasm32-unknown-unknown
wasm-tools component new "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/plate_maker_src.wasm" -o "$work/package/plate-maker.wasm"
# A local ZIP is the plugin.install input; the unpacked package is also retained.
python3 - "$work" <<'PY'
import pathlib, sys, zipfile
work = pathlib.Path(sys.argv[1])
with zipfile.ZipFile(work / 'package.zip', 'w', zipfile.ZIP_DEFLATED) as z:
    for name in ('plugin.json', 'plate-maker.wasm'):
        z.write(work / 'package' / name, name)
PY
