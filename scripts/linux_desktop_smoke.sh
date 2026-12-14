#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "usage: $0 <codexrs-binary>" >&2
  exit 2
fi

binary=$1
if [[ ! -x "$binary" ]]; then
  echo "Linux desktop smoke binary is not executable: $binary" >&2
  exit 2
fi

smoke_root=$(mktemp -d)
cleanup() {
  rm -rf -- "$smoke_root"
}
trap cleanup EXIT

install -d -m 0700 \
  "$smoke_root/home" \
  "$smoke_root/data" \
  "$smoke_root/runtime" \
  "$smoke_root/codex"
log_file="$smoke_root/codexrs.log"

set +e
env -u WAYLAND_DISPLAY -u ZED_HEADLESS \
  HOME="$smoke_root/home" \
  XDG_DATA_HOME="$smoke_root/data" \
  XDG_RUNTIME_DIR="$smoke_root/runtime" \
  CODEX_HOME="$smoke_root/codex" \
  CODEX_RS_DATA_DIR="$smoke_root/data/codexrs" \
  CODEX_RS_CODEX_BIN=/bin/false \
  LIBGL_ALWAYS_SOFTWARE=1 \
  xvfb-run --auto-servernum --server-args="-screen 0 1280x800x24 -nolisten tcp" \
  timeout --signal=TERM --kill-after=5s 20s bash -s -- "$binary" \
  >"$log_file" 2>&1 <<'SMOKE'
set -euo pipefail

# A timeout alone cannot distinguish a working window from a hung process
# or an application that exits immediately with timeout's own status (124).
"$1" &
app=$!
sleep 15 &
timer=$!
status=0
wait -n -p finished "$app" "$timer" || status=$?
if [[ $finished == "$app" ]]; then
  kill "$timer" 2>/dev/null || true
  wait "$timer" || true
  echo "Linux desktop smoke exited during startup (status $status)" >&2
  exit 1
fi

# GPUI sets both WM_CLASS and _NET_WM_PID. Do not accept a window from another process.
result=0
if ! owner=$(xdotool search --onlyvisible --limit 1 --class '^com[.]codexrs[.]CodexRS$' getwindowpid) ||
  [[ $owner != "$app" ]]; then
  echo "Linux desktop smoke found no visible codexRS window" >&2
  result=1
fi
kill -TERM "$app"
wait "$app" || [[ $? -eq 143 ]]
exit "$result"
SMOKE
status=$?
set -e

if [[ $status -ne 0 ]]; then
  echo "Linux desktop smoke failed (status $status)" >&2
  tail -c 16384 "$log_file" >&2
  exit 1
fi
