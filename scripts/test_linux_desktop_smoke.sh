#!/usr/bin/env bash
set -euo pipefail

script_dir=$(dirname -- "$0")
fixture=$(mktemp -d)
trap 'rm -rf -- "$fixture"' EXIT

expect_failure() {
  printf '#!/bin/sh\n%s\n' "$1" >"$fixture/client"
  chmod +x "$fixture/client"
  if bash "$script_dir/linux_desktop_smoke.sh" "$fixture/client" >"$fixture/log" 2>&1 ||
    ! grep -Fq -- "$2" "$fixture/log"; then
    echo "Expected desktop smoke to fail with: $2" >&2
    tail -c 16384 "$fixture/log" >&2
    exit 1
  fi
}

expect_failure 'exit 124' 'exited during startup (status 124)'
expect_failure 'exec sleep 60' 'found no visible codexRS window'
