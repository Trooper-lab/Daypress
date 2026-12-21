#!/usr/bin/env bash
# Automated local cache cleanup after updates (git pull/merge, branch switches, CI checks).
# Keeps freshly compiled binaries intact while pruning stale incremental/temp build caches.
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
QUICK=0
if [ "${1:-}" = "--quick" ]; then
  QUICK=1
fi

human_size() {
  if [ -d "$1" ]; then
    du -sh "$1" 2>/dev/null | awk '{print $1}'
  else
    echo "0B"
  fi
}

BEFORE_TARGET="$(human_size "$ROOT/target")"

# 1. Remove temporary test artifacts & stale incremental Rust compilation caches
if [ -d "$ROOT/target" ]; then
  rm -rf "$ROOT/target/tmp" 2>/dev/null || true

  # In full mode (post-merge / manual), prune incremental caches older than 3 days
  # and stale deps/build artifacts older than 7 days. If target/ > 8GB, clear incremental/.
  TARGET_KB=$(du -sk "$ROOT/target" 2>/dev/null | awk '{print $1}' || echo 0)
  if [ "$TARGET_KB" -gt 8388608 ]; then
    echo "    target/ exceeds 8 GB (${BEFORE_TARGET}) — clearing incremental build caches..."
    rm -rf "$ROOT/target/debug/incremental" "$ROOT/target/release/incremental" 2>/dev/null || true
  else
    find "$ROOT/target" -maxdepth 4 -path "*/incremental/*" -mtime +3 -exec rm -rf {} + 2>/dev/null || true
  fi

  if [ "$QUICK" -eq 0 ]; then
    find "$ROOT/target" -path "*/deps/*" -type f -mtime +7 -delete 2>/dev/null || true
    find "$ROOT/target" -maxdepth 3 -path "*/build/*" -mtime +7 -exec rm -rf {} + 2>/dev/null || true
  fi
fi

# 2. Prune stale global Cargo registry source/cache extracts (never deletes downloaded crate tarballs)
if [ "$QUICK" -eq 0 ] && command -v cargo-cache >/dev/null 2>&1; then
  cargo cache --autoclean >/dev/null 2>&1 || true
elif [ "$QUICK" -eq 0 ] && [ -d "$HOME/.cargo/registry/src" ]; then
  find "$HOME/.cargo/registry/src" -mindepth 2 -maxdepth 2 -type d -mtime +14 -exec rm -rf {} + 2>/dev/null || true
fi

# 3. Clean stale local npx / tool temp caches older than 7 days
if [ "$QUICK" -eq 0 ]; then
  if [ -d "$HOME/.npm/_npx" ]; then
    find "$HOME/.npm/_npx" -mindepth 1 -maxdepth 1 -type d -mtime +7 -exec rm -rf {} + 2>/dev/null || true
  fi
  find /tmp -maxdepth 1 \( -name "daypress-*" -o -name "mwg-guide-*" \) -mtime +3 -exec rm -rf {} + 2>/dev/null || true
fi

# 4. Lightweight Git housekeeping
git -C "$ROOT" gc --auto --quiet 2>/dev/null || true

AFTER_TARGET="$(human_size "$ROOT/target")"
echo "==> Cache cleanup complete (target/: ${BEFORE_TARGET} -> ${AFTER_TARGET})"
