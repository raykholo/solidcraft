#!/usr/bin/env bash
# Run from the SolidCraft checkout root on CI before the app starts: builds the Dutchman plugin package
# from the PR head and leaves dutchman-plugin.zip in .lane/shots/files (added to @FILES@).
set -euo pipefail
sha=2b8c7a8516e63f27640aa19cefaf5cd9b679a3b5
work=$(mktemp -d)
git init -q "$work/d"
git -C "$work/d" fetch -q --depth 1 https://github.com/dutchman-cad/dutchman.git "$sha"
git -C "$work/d" checkout -q FETCH_HEAD
cd "$work/d"
rustup toolchain install 1.98.0 --profile minimal -t wasm32-unknown-unknown > /dev/null 2>&1
cargo install -q --locked wasm-tools --version =1.263.0 --root "$work/wt" 2>&1 | tail -3
export WASM_TOOLS="$work/wt/bin/wasm-tools"
cargo +1.98.0 build --release --target wasm32-unknown-unknown -p dutchman-plugin 2>&1 | tail -5
bash scripts/package-plugin.sh target/wasm32-unknown-unknown/release/dutchman_plugin.wasm "$work/pkg" 2>&1 | tail -5
cp "$work/pkg/dutchman-plugin.zip" "$OLDPWD/.lane/shots/files/dutchman-plugin.zip"
ls -la "$OLDPWD/.lane/shots/files"
