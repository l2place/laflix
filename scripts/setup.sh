#!/usr/bin/env bash
# Checks LAFLIX prerequisites and installs frontend dependencies.
# Usage: ./scripts/setup.sh [--skip-frontend]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if ! command -v cargo >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/cargo" ]; then
    export PATH="$HOME/.cargo/bin:$PATH"
fi
cd "$ROOT"

SKIP_FRONTEND=0
for arg in "$@"; do
  case "$arg" in
    --skip-frontend) SKIP_FRONTEND=1 ;;
    -h|--help)
      echo "Usage: ./scripts/setup.sh [--skip-frontend]"
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      echo "Usage: ./scripts/setup.sh [--skip-frontend]" >&2
      exit 2
      ;;
  esac
done

fail() {
  echo "ERROR: $*" >&2
  exit 1
}

echo "LAFLIX setup"
echo "Repository: $ROOT"
echo ""

# --- Rust -------------------------------------------------------------------
if ! command -v rustc >/dev/null 2>&1 || ! command -v cargo >/dev/null 2>&1; then
  fail "Rust (rustc/cargo) was not found on PATH. Install it from https://rustup.rs/ and reopen your terminal."
fi
echo "rustc: $(rustc --version)"
echo "cargo: $(cargo --version)"

# --- Node / npm -------------------------------------------------------------
if ! command -v node >/dev/null 2>&1; then
  fail "Node.js was not found on PATH. Install Node.js 20 or newer from https://nodejs.org/."
fi
NODE_VERSION="$(node --version)"
NODE_MAJOR="$(node -p "process.versions.node.split('.')[0]")"
if [ "${NODE_MAJOR:-0}" -lt 20 ]; then
  fail "Node.js 20 or newer is required (found $NODE_VERSION)."
fi
echo "node:  $NODE_VERSION"

if ! command -v npm >/dev/null 2>&1; then
  fail "npm was not found on PATH. It normally ships with Node.js."
fi
echo "npm:   $(npm --version)"

# --- mpv (optional) ---------------------------------------------------------
MPV_FOUND=""
if [ -n "${LAFLIX_MPV_PATH:-}" ] && [ -f "$LAFLIX_MPV_PATH" ] && [ -x "$LAFLIX_MPV_PATH" ]; then
  MPV_FOUND="$LAFLIX_MPV_PATH"
elif command -v mpv >/dev/null 2>&1; then
  MPV_FOUND="$(command -v mpv)"
fi
if [ -n "$MPV_FOUND" ]; then
  echo "mpv:   found ($MPV_FOUND)"
else
  echo "mpv:   NOT FOUND (optional for building/tests; required for playback)"
  echo "       Install it with your package manager (brew install mpv, apt install mpv, ...)"
  echo "       or set LAFLIX_MPV_PATH."
fi
echo ""

# --- Frontend dependencies --------------------------------------------------
if [ "$SKIP_FRONTEND" -eq 1 ]; then
  echo "Skipping frontend dependency install (--skip-frontend)."
else
  echo "Installing frontend dependencies (npm --prefix frontend install)..."
  npm --prefix frontend install
  echo "Frontend dependencies installed."
fi

echo ""
echo "Next steps:"
echo "  1. Install mpv 0.37+ if you have not, or set LAFLIX_MPV_PATH."
echo "  2. Run the dev stack:    ./scripts/dev.sh"
echo "     or manually:"
echo "       Terminal 1: cargo run -p laflix-api --bin laflix-server"
echo "       Terminal 2: npm --prefix frontend run dev"
echo "     (set LAFLIX_DATA_DIR to the same folder for both when running manually;"
echo "      scripts/dev.sh uses <repo>/.laflix-dev by default)"
echo "  3. Open http://127.0.0.1:5173, then install Cinemeta under Add-ons -> Browse."
echo "  4. Desktop shell: cd apps/desktop && npx @tauri-apps/cli@2 dev"
echo "  5. Tests: ./scripts/test.sh"
echo ""
echo "Setup checks complete."
