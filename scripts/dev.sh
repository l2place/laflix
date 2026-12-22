#!/usr/bin/env bash
# Starts the LAFLIX standalone API and the Vite dev server together.
# - LAFLIX_DATA_DIR defaults to <repo>/.laflix-dev when unset.
# - Waits for the API's dev-port/dev-token files (up to 120 s) before starting Vite.
# - Stops both children when this script exits (Ctrl+C or Vite exiting).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if ! command -v cargo >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/cargo" ]; then
    export PATH="$HOME/.cargo/bin:$PATH"
fi
cd "$ROOT"

if ! command -v cargo >/dev/null 2>&1; then
  echo "ERROR: cargo was not found on PATH. Install Rust from https://rustup.rs/ first." >&2
  exit 1
fi
if ! command -v npm >/dev/null 2>&1; then
  echo "ERROR: npm was not found on PATH. Install Node.js 20+ first." >&2
  exit 1
fi

if [ -z "${LAFLIX_DATA_DIR:-}" ]; then
  export LAFLIX_DATA_DIR="$ROOT/.laflix-dev"
fi
DATA_DIR="$LAFLIX_DATA_DIR"
mkdir -p "$DATA_DIR"

PORT_FILE="$DATA_DIR/dev-port"
TOKEN_FILE="$DATA_DIR/dev-token"
# Remove stale discovery files so we never pick up a previous run's port.
rm -f "$PORT_FILE" "$TOKEN_FILE"

API_PID=""
WEB_PID=""

kill_tree() {
  local pid="$1"
  [ -z "$pid" ] && return 0
  local kids=""
  if command -v pgrep >/dev/null 2>&1; then
    kids="$(pgrep -P "$pid" 2>/dev/null || true)"
  fi
  local kid
  for kid in $kids; do
    kill_tree "$kid"
  done
  kill "$pid" 2>/dev/null || true
}

cleanup() {
  trap - EXIT INT TERM
  echo ""
  echo "Stopping LAFLIX dev processes..."
  if [ -n "$WEB_PID" ]; then kill_tree "$WEB_PID"; fi
  if [ -n "$API_PID" ]; then kill_tree "$API_PID"; fi
  wait 2>/dev/null || true
  echo "Stopped."
}
trap cleanup EXIT INT TERM

echo "Starting LAFLIX API (cargo run -p laflix-api --bin laflix-server)..."
echo "  LAFLIX_DATA_DIR = $DATA_DIR"
cargo run -p laflix-api --bin laflix-server &
API_PID=$!

# Wait up to 120 seconds (240 * 0.5 s) for the discovery files.
READY=0
for _ in $(seq 1 240); do
  if ! kill -0 "$API_PID" 2>/dev/null; then
    echo "ERROR: The API process exited before becoming ready." >&2
    exit 1
  fi
  if [ -s "$PORT_FILE" ] && [ -s "$TOKEN_FILE" ]; then
    PORT_TEXT="$(tr -d '[:space:]' < "$PORT_FILE")"
    case "$PORT_TEXT" in
      ''|*[!0-9]*) ;;
      *)
        READY=1
        break
        ;;
    esac
  fi
  sleep 0.5
done

if [ "$READY" -ne 1 ]; then
  echo "ERROR: Timed out after 120 seconds waiting for the API to write $PORT_FILE and $TOKEN_FILE." >&2
  exit 1
fi

echo ""
echo "  Frontend:  http://127.0.0.1:5173"
echo "  API:       http://127.0.0.1:${PORT_TEXT} (token in $TOKEN_FILE)"
echo "  Press Ctrl+C to stop both processes."
echo ""

echo "Starting Vite dev server (npm --prefix frontend run dev)..."
npm --prefix frontend run dev &
WEB_PID=$!

# Wait for Vite; `wait` returns non-zero if interrupted, which is fine.
wait "$WEB_PID"
