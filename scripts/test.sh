#!/usr/bin/env bash
# Runs the LAFLIX test suite: Rust workspace tests, frontend typecheck and Vitest.
# Stops at the first failing step and exits with its code.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if ! command -v cargo >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/cargo" ]; then
    export PATH="$HOME/.cargo/bin:$PATH"
fi
cd "$ROOT"

echo "== Rust tests =="
echo "cargo test --workspace --exclude laflix-desktop"
cargo test --workspace --exclude laflix-desktop

echo ""
echo "== Frontend typecheck =="
echo "npm --prefix frontend run typecheck"
npm --prefix frontend run typecheck

echo ""
echo "== Frontend tests =="
echo "npm --prefix frontend test"
npm --prefix frontend test

echo ""
echo "All test suites passed."
