#!/usr/bin/env bash
# Run on CI from the checkout root BEFORE drive.py; requires wasm-tools and the wasm Rust target.
set -euo pipefail
cargo xtask plugin-examples
wasm-tools component new target/plugin-examples/wasm32-unknown-unknown/release/box_importer_src.wasm -o .lane/shots/files/box-importer.wasm
python3 - <<'PY'
import json, pathlib, zipfile
root = pathlib.Path('.lane/shots/files')
base = json.loads(pathlib.Path('docs/book/plugin-examples/box-importer/plugin.json').read_text())
for suffix in ('a', 'b'):
    manifest = dict(base, id='shot-box-'+suffix, name='Box Importer '+suffix.upper())
    with zipfile.ZipFile(root / ('importer-'+suffix+'.zip'), 'w') as z:
        z.writestr('plugin.json', json.dumps(manifest))
        z.write(root/'box-importer.wasm', 'box-importer.wasm')
PY
