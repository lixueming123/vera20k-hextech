#!/bin/zsh
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
DIST_DIR="$SCRIPT_DIR/mod"
MOD_DIR="$SCRIPT_DIR/../../Mods/Hextech"
REPO_ROOT="$SCRIPT_DIR/../../.."

echo "==> Building hextech-rules & hextech-ui (wasm32-unknown-unknown)..."
cd "$SCRIPT_DIR"
cargo build --release

TARGET_DIR="${CARGO_TARGET_DIR:-$SCRIPT_DIR/target}"
RULES_WASM="$TARGET_DIR/wasm32-unknown-unknown/release/hextech_rules.wasm"
UI_WASM="$TARGET_DIR/wasm32-unknown-unknown/release/hextech_ui.wasm"

mkdir -p "$DIST_DIR"
cp "$RULES_WASM" "$DIST_DIR/rules.wasm"
cp "$UI_WASM" "$DIST_DIR/ui.wasm"

if [ -d "$MOD_DIR" ]; then
    cp "$RULES_WASM" "$MOD_DIR/rules.wasm"
    cp "$UI_WASM" "$MOD_DIR/ui.wasm"
    cp "$DIST_DIR/mod.ini" "$MOD_DIR/mod.ini"
    echo "==> Installed:"
    ls -lh "$MOD_DIR/rules.wasm" "$MOD_DIR/ui.wasm" "$MOD_DIR/mod.ini"
else
    echo "==> Built:"
    ls -lh "$DIST_DIR/rules.wasm" "$DIST_DIR/ui.wasm"
fi

ASSET_BIN="$REPO_ROOT/target/debug/asset"
if [ ! -x "$ASSET_BIN" ]; then
    ASSET_BIN="$(ls -t "$REPO_ROOT"/target/owned-worktrees/*/debug/asset 2>/dev/null | head -n 1 || true)"
fi
if [ -n "$ASSET_BIN" ] && [ -x "$ASSET_BIN" ]; then
    echo "==> Verifying rules.wasm with asset wasm-check..."
    "$ASSET_BIN" wasm-check "$DIST_DIR/rules.wasm"
else
    echo "Note: asset binary not built yet; build it with:"
    echo "  python3 -m tools.cargo_run -- build --bin asset"
fi
