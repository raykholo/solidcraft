#!/usr/bin/env bash
# run.sh APP OUT: one app on Mesa's OpenGL under xvfb, driven by shots.jsonl. Fails unless it drew with Gl and took all 3 pictures.
set -u
app=$1; out=$2; ctl=$(cd "$(dirname "$0")" && pwd); home=$(mktemp -d)
mkdir -p "$out"; token=$(openssl rand -hex 32)
HOME=$home XDG_CONFIG_HOME=$home/.config XDG_DATA_HOME=$home/.local/share SOLIDCRAFT_CONTROL_TOKEN=$token \
  WGPU_BACKEND=gl LIBGL_ALWAYS_SOFTWARE=1 \
  xvfb-run -a -s "-screen 0 1280x860x24" "$app" --new-instance --control 47777 > "$out/app.log" 2>&1 &
pid=$!
timeout 600 python3 "$ctl/drive.py" 47777 "$token" "$ctl/shots.jsonl" "$out" "$out"
pkill -f "^$app "; wait $pid 2>/dev/null
grep "graphics:" "$out/app.log" | sed 's/^/=== BACKEND /'
grep -q "graphics: Gl," "$out/app.log" && [ -s "$out/persp-300.png" ] && [ -s "$out/persp-1000.png" ] && [ -s "$out/ortho-300.png" ]
