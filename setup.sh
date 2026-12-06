#!/usr/bin/env bash
set -euo pipefail

SOURCE_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
PREFIX=${RMCM_PREFIX:-/usr/local}
BIN_DIR="$PREFIX/bin"

if ! command -v cargo >/dev/null 2>&1; then
    echo "Could not find cargo. Install the Rust toolchain and a C compiler." >&2
    exit 1
fi

PARENT="$BIN_DIR"
while [ ! -e "$PARENT" ] && [ ! -L "$PARENT" ]; do
    PARENT=$(dirname -- "$PARENT")
done
SUDO=()
if [ "$(id -u)" -ne 0 ] && [ ! -w "$PARENT" ]; then
    if ! command -v sudo >/dev/null 2>&1; then
        echo "Installing to $PREFIX requires root. Re-run as root or set RMCM_PREFIX to a writable directory." >&2
        exit 1
    fi
    SUDO=(sudo)
fi

# Build as the invoking user, even when the final copy requires sudo.
STAGING_DIR=$(mktemp -d)
trap 'rm -rf -- "$STAGING_DIR"' EXIT
echo "Building rmcm..."
cargo install --quiet --locked --path "$SOURCE_DIR" --root "$STAGING_DIR" --no-track
"${SUDO[@]}" install -d -- "$BIN_DIR"
"${SUDO[@]}" install -m 755 -- "$STAGING_DIR/bin/rmcm" "$BIN_DIR/rmcm"

echo "Installed rmcm to $BIN_DIR/rmcm."

if [ "$(command -v rmcm || true)" != "$BIN_DIR/rmcm" ]; then
    echo "Note: use $BIN_DIR/rmcm directly or put $BIN_DIR first on your PATH."
fi
