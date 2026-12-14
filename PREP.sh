#!/usr/bin/env bash
set -euo pipefail
# Invoked from the checkout root by shotcheck; all outputs stay in the shot kit.
root="$PWD"
kit="$root/.lane/shots"
helper="$kit/wat-helper"
package="$kit/files/gears"
printf '%s\n' 'Preparing gears manifest and fixture converter'
mkdir -p "$helper/src" "$package"
python3 - "$root" "$helper" "$package" <<'PY'
import json, pathlib, re, sys
root, helper, package = map(pathlib.Path, sys.argv[1:])
lock = (root / 'Cargo.lock').read_text()
version = re.search(r'\[\[package\]\]\nname = "wat"\nversion = "([^"]+)"', lock).group(1)
(helper / 'Cargo.toml').write_text('[package]\nname = "shot-wat"\nversion = "0.0.0"\nedition = "2024"\n[workspace]\n[dependencies]\nwat = "=' + version + '"\n')
wit = (root / 'crates/craft-plugin/wit/plugin.wit').read_text()
api = re.search(r'package\s+([^@;]+)@([^;]+);', wit)
source = (root / 'crates/ui-egui/src/plugin_menu_fixture.wat').read_text()
source = source.replace('PLUGIN_PACKAGE', api[1]).replace('PLUGIN_VERSION', api[2])
(helper / 'fixture.wat').write_text(source)
entries = [dict(name=name, label=label, effect='read', input_schema={'type':'object','properties':{}},
                slots=[{'kind':'ribbon','name':'Assemble','label':label}])
           for name, label in [('spur','Spur Gear'), ('bevel','Bevel Gear'), ('worm','Worm Gear')]]
manifest = dict(id='gears', name='Gears', version='0.1.0', capabilities=['commands@0.2'],
                runtime=dict(module='gears.wasm', commands=[], entries=entries,
                             ribbon_groups=[dict(label='Gears', tab='Assemble', entries=['spur','bevel','worm'])]))
(package / 'plugin.json').write_text(json.dumps(manifest, indent=2) + '\n')
(helper / 'src/main.rs').write_text('''fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    std::fs::write(&args[2], wat::parse_file(&args[1])?)?;
    Ok(())
}
''')
PY
printf '%s\n' 'Converting the in-repo component fixture to gears.wasm'
CARGO_TARGET_DIR="$helper/target" cargo run --quiet --manifest-path "$helper/Cargo.toml" -- "$helper/fixture.wat" "$package/gears.wasm"
printf '%s\n' 'Gears package ready in .lane/shots/files/gears'
printf '%s\n' 'Zipping the package to .lane/shots/files/gears.zip (plugin.install takes a .zip)'
python3 - "$package" "$kit/files/gears.zip" <<'PY'
import sys, zipfile, pathlib
src, out = pathlib.Path(sys.argv[1]), sys.argv[2]
with zipfile.ZipFile(out, 'w', zipfile.ZIP_DEFLATED) as z:
    for f in sorted(src.iterdir()):
        z.write(f, f.name)
PY
rm -rf "$package"
