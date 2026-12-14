#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "==> [1/4] Validating frontend JS syntax..."
find gui/ui -name '*.js' -exec node --check {} +

echo "==> [2/4] Validating ES / EN / FR i18n key parity..."
node scripts/check-i18n.mjs

echo "==> [3/4] Running full Rust workspace test battery (unit + E2E integration)..."
cargo test --workspace

echo "==> [4/4] Checking workspace targets (and mobile-lite profile if present)..."
cargo check --workspace --all-targets
if grep -q 'mobile-lite' crates/core/Cargo.toml 2>/dev/null; then
  cargo check -p dedupp-core --no-default-features --features mobile-lite
  cargo check -p dedupp-gui --no-default-features --features mobile-lite
fi

echo "✅ Full regression suite passed."
