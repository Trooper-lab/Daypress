#!/usr/bin/env bash
# Installs Git hooks for automated pre-push CI verification and post-update cache cleanup.
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
HOOKS_DIR="$ROOT/.git/hooks"
chmod +x "$ROOT/scripts/ci-check.sh" "$ROOT/scripts/cleanup-caches.sh"

cat > "$HOOKS_DIR/pre-push" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
ROOT="$(git rev-parse --show-toplevel)"
if [ "${SKIP_CI_HOOK:-0}" = "1" ]; then
  echo "Skipping pre-push CI hook (SKIP_CI_HOOK=1)."
  exit 0
fi
exec "$ROOT/scripts/ci-check.sh"
EOF

cat > "$HOOKS_DIR/post-merge" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
ROOT="$(git rev-parse --show-toplevel)"
if [ -x "$ROOT/scripts/cleanup-caches.sh" ]; then
  "$ROOT/scripts/cleanup-caches.sh"
fi
EOF

cat > "$HOOKS_DIR/post-checkout" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
# Only run on branch checkouts ($3 == 1), not individual file checkouts
if [ "${3:-0}" = "1" ]; then
  ROOT="$(git rev-parse --show-toplevel)"
  if [ -x "$ROOT/scripts/cleanup-caches.sh" ]; then
    "$ROOT/scripts/cleanup-caches.sh" --quick
  fi
fi
EOF

chmod +x "$HOOKS_DIR/pre-push" "$HOOKS_DIR/post-merge" "$HOOKS_DIR/post-checkout"
echo "Installed pre-push, post-merge, and post-checkout hooks in $HOOKS_DIR"
