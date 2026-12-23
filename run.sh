#!/usr/bin/env bash
# run.sh APP OUT SCRIPT: one app on Mesa's OpenGL under xvfb, driven by SCRIPT. Fails, naming the reason,
# unless the app drew with Gl and every picture the script names was taken.
set -u
app=$1; out=$2; ctl=$(cd "$(dirname "$0")" && pwd); script=$ctl/$3; home=$(mktemp -d)
mkdir -p "$out"; token=$(openssl rand -hex 32); log=$out/${3%.jsonl}.app.log
HOME=$home XDG_CONFIG_HOME=$home/.config XDG_DATA_HOME=$home/.local/share SOLIDCRAFT_CONTROL_TOKEN=$token \
  WGPU_BACKEND=gl LIBGL_ALWAYS_SOFTWARE=1 SOLIDCRAFT_NO_TELEMETRY=1 DO_NOT_TRACK=1 SOLIDCRAFT_UPDATE_CHECK=0 \
  xvfb-run -a -s "-screen 0 1280x860x24" "$app" --new-instance --control 47777 > "$log" 2>&1 &
pid=$!
timeout 600 python3 -u "$ctl/drive.py" 47777 "$token" "$script" "$out" "$ctl" 2>&1 | tee "$out/${3%.jsonl}.drive.log"
pkill -f "^$app "; wait $pid 2>/dev/null
grep "graphics:" "$log" | sed 's/^/=== BACKEND /'
rc=0
grep -q "graphics: Gl," "$log" || { echo "=== SHOT did not draw with Gl"; tail -20 "$log"; rc=1; }
for f in $(grep -o '@SHOTS@/[a-z0-9-]*\.png' "$script" | sed 's/@SHOTS@\///'); do [ -s "$out/$f" ] || { echo "=== SHOT missing $f"; rc=1; }; done
exit $rc
