#!/usr/bin/env bash
# Builds the LAFLIX frontend and the release desktop binary (and optionally bundles).
# Usage: ./scripts/build.sh [--bundle]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if ! command -v cargo >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/cargo" ]; then
    export PATH="$HOME/.cargo/bin:$PATH"
fi
cd "$ROOT"

BUNDLE=0
for arg in "$@"; do
  case "$arg" in
    --bundle) BUNDLE=1 ;;
    -h|--help)
      echo "Usage: ./scripts/build.sh [--bundle]"
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      echo "Usage: ./scripts/build.sh [--bundle]" >&2
      exit 2
      ;;
  esac
done

echo "Building LAFLIX frontend..."
npm --prefix frontend run build

echo ""
echo "Building desktop binary (cargo build --release -p laflix-desktop)..."
cargo build --release -p laflix-desktop
echo "Desktop binary: target/release/laflix"

if [ "$BUNDLE" -eq 1 ]; then
  echo ""
  echo "Bundling installers (npx @tauri-apps/cli@2 build in apps/desktop)..."
  (cd "$ROOT/apps/desktop" && npx @tauri-apps/cli@2 build)
  echo "Bundles are under target/release/bundle (workspace cargo target directory)."
else
  echo ""
  echo "Skipped installer bundling. Re-run with --bundle to build installers."
fi
