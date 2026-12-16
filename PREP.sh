#!/usr/bin/env bash
set -euo pipefail
# Run only in the CI checkout, before the app starts.
repo="$PWD"
work="$repo/.lane/shots/build"
mkdir -p "$work"
# A fresh throwaway directory makes repeated preparation safe without deleting anything.
build=$(mktemp -d "$work/job-list.XXXXXX")
cp -R docs/book/plugin-examples/job-list-src "$build/job-list-src"
cp -R docs/book/plugin-examples/job-list "$build/job-list"
mkdir -p "$build/job-list-src/wit"
cp crates/craft-plugin/wit/plugin.wit "$build/job-list-src/wit/plugin.wit"
python3 - "$build" <<'PY'
import json, pathlib, sys
root = pathlib.Path(sys.argv[1])
p = root / 'job-list-src/src/lib.rs'
s = p.read_text()
def replace(old, new):
    global s
    assert old in s, old
    s = s.replace(old, new)
replace('world: "panel-plugin"', 'world: "panel-plugin-v2"')
replace('use craft::plugin::ui::{self,', 'use craft::plugin::ui_v2::{self as ui, BindableBool,')
replace('exports::craft::plugin::ui_provider::Guest', 'exports::craft::plugin::ui_provider_v2::Guest')
replace('entry: entry.into() }', 'entry: entry.into(), enabled: if entry == "remove" { Some(BindableBool::Bind("/picked".into())) } else { None } }')
replace('on_select: None,', 'on_select: Some("choose".into()),')
replace('unwrap_or("Pocket")', 'unwrap_or("Job 1")')
replace('        let mut jobs = read_jobs()?;', '''        if entry == "choose" {
            let picked = params["row"].as_str().is_some_and(|row| !row.is_empty());
            ui::set_data("jobs", &[Datum { path: "/picked".into(), value: Cell::Flag(picked) }])?;
            return Ok("{}".into());
        }
        let mut jobs = read_jobs()?;''')
replace('    let mut cells = Vec::new();', '    let mut cells = vec![Datum { path: "/picked".into(), value: Cell::Flag(false) }];')
p.write_text(s)
p = root / 'job-list/plugin.json'
m = json.loads(p.read_text())
m['runtime']['entries'][0]['input_schema']['properties']['name']['default'] = 'Job 1'
m['runtime']['entries'].append({'name':'choose', 'effect':'read', 'input_schema':{'type':'object','additionalProperties':True,'properties':{}}})
nodes = m['runtime']['ui']['panels'][0]['layout']['nodes']
for button in nodes[1]['widget']['toolbar']:
    if button['entry'] == 'remove':
        button['enabled'] = {'bind':'/picked'}
nodes[2]['widget']['table']['on_select'] = 'choose'
p.write_text(json.dumps(m, indent=2) + '\n')
PY
rustup target add wasm32-unknown-unknown
if ! command -v wasm-tools >/dev/null 2>&1; then
    cargo install wasm-tools --locked
fi
export CARGO_TARGET_DIR="$build/target"
cargo build --manifest-path "$build/job-list-src/Cargo.toml" --release --target wasm32-unknown-unknown
wasm-tools component new "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/job_list_src.wasm" -o "$build/job-list/job-list.wasm"
# Fixed package location used by shots.jsonl. No manual installation into app data.
mkdir -p "$repo/.lane/shots/package/job-list"
cp "$build/job-list/plugin.json" "$build/job-list/job-list.wasm" "$repo/.lane/shots/package/job-list/"
python3 - "$repo/.lane/shots/package" <<'PY'
import pathlib, sys, zipfile
root = pathlib.Path(sys.argv[1])
with zipfile.ZipFile(root / 'job-list.zip', 'w', zipfile.ZIP_DEFLATED) as z:
    for name in ('plugin.json', 'job-list.wasm'):
        z.write(root / 'job-list' / name, name)
PY
