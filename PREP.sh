set -e
d="$RUNNER_TEMP/home/.local/share/solidcraft/plugins/long-page"
mkdir -p "$d"
cp ../ctl/files/plugin.json ../ctl/files/long-page.wasm "$d/"
ls -la "$d"
