#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
app="${1:-$root/target/debug/databuntu}"
driver_bin="${TAURI_DRIVER:-$(command -v tauri-driver || echo "$HOME/.cargo/bin/tauri-driver")}"

if [ ! -x "$app" ]; then
  echo "error: $app not found; build it with 'pnpm tauri build --debug --no-bundle'" >&2
  exit 1
fi
if [ ! -x "$driver_bin" ]; then
  echo "error: tauri-driver not found; install it with 'cargo install tauri-driver --locked'" >&2
  exit 1
fi

if [ -z "${DISPLAY:-}" ] && [ -z "${WAYLAND_DISPLAY:-}" ]; then
  exec xvfb-run -a -s "-screen 0 1440x900x24" "$0" "$app"
fi

scratch="$(mktemp -d)"
export XDG_CONFIG_HOME="$scratch/config" XDG_DATA_HOME="$scratch/data"

"$driver_bin" --port 4444 > "$scratch/driver.log" 2>&1 &
driver_pid=$!
trap 'kill "$driver_pid" 2>/dev/null || true; rm -rf "$scratch"' EXIT

for _ in $(seq 1 50); do
  curl -fs http://127.0.0.1:4444/status > /dev/null 2>&1 && break
  sleep 0.2
done

node "$root/e2e/smoke.mjs" "$app"
