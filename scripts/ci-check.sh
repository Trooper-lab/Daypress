#!/usr/bin/env bash
# Local mirror of .github/workflows/ci.yml + security audit.
# Installed automatically as .git/hooks/pre-push via ./scripts/install-hooks.sh.
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
cd "$ROOT"

echo "==> [1/5] Checking Rust formatting (cargo fmt --all -- --check)"
cargo fmt --all -- --check

echo "==> [2/5] Running Clippy with -D warnings"
RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets -- -D warnings

echo "==> [3/5] Running workspace tests"
if command -v cargo-nextest >/dev/null 2>&1; then
  cargo nextest run --workspace --status-level fail --final-status-level fail --failure-output immediate-final
else
  cargo test --workspace
fi

if command -v cargo-audit >/dev/null 2>&1; then
  echo "==> [4/5] Running RustSec security audit (cargo audit)"
  cargo audit || echo "WARN: cargo audit reported advisories (review above)."
else
  echo "==> [4/5] Skipping cargo audit (not installed)"
fi

if command -v cargo-deny >/dev/null 2>&1 && [ -f "$ROOT/deny.toml" ]; then
  echo "==> [5/5] Running dependency & license checks (cargo deny)"
  cargo deny check advisories bans || echo "WARN: cargo deny reported findings (review above)."
else
  echo "==> [5/5] Skipping cargo deny (not installed or no deny.toml)"
fi

if [ "${DAYPRESS_SKIP_CACHE_CLEANUP:-0}" != "1" ] && [ -x "$ROOT/scripts/cleanup-caches.sh" ]; then
  "$ROOT/scripts/cleanup-caches.sh" --quick
fi

echo "==> All Daypress checks passed."
