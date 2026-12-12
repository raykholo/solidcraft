#!/usr/bin/env bash
# Build the Dutchman plugin package from a public Dutchman commit, leave it in .lane/shots/files and in the shots folder.
set -uo pipefail
SHA=caa0a4077bcac0f398677792d12159484e17e3fc
D="${RUNNER_TEMP:-/tmp}/dm"
rm -rf "$D"; mkdir -p "$D"; cd "$D"
git init -q . && git fetch -q --depth 1 https://github.com/dutchman-cad/dutchman "$SHA" && git checkout -q FETCH_HEAD || { echo "fetch failed"; exit 1; }
rustup target add wasm32-unknown-unknown
cargo install -q --locked wasm-tools --version 1.263.0 || echo "wasm-tools install failed"
CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
  cargo build --release --locked --target wasm32-unknown-unknown -p dutchman-plugin 2>&1 | tail -5
PLUGIN_WASM_MAX_BYTES=200000000 bash scripts/package-plugin.sh target/wasm32-unknown-unknown/release/dutchman_plugin.wasm plugin-out 2>&1 | tail -5
ls -la plugin-out
mkdir -p "$OLDPWD/.lane/shots/files" "$GITHUB_WORKSPACE/shots"
cp plugin-out/dutchman-plugin.zip "$OLDPWD/.lane/shots/files/dutchman-plugin.zip"
cp plugin-out/dutchman-plugin.zip "$GITHUB_WORKSPACE/shots/dutchman-plugin.zip"
echo "PREP done"
