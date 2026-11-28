#!/usr/bin/env bash
set -euo pipefail

SOURCE_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
PREFIX=${RMCM_PREFIX:-/usr/local}
INSTALL_DIR="$PREFIX/lib/rmcm"
BIN_DIR="$PREFIX/bin"

if ! command -v python3 >/dev/null 2>&1; then
    echo "Could not detect python3. Please install Python 3.8 or newer." >&2
    exit 1
fi

if [ "$(id -u)" -ne 0 ] && [ ! -w "$PREFIX" ]; then
    if ! command -v sudo >/dev/null 2>&1; then
        echo "Installing to $PREFIX requires root. Re-run as root or set RMCM_PREFIX to a writable directory." >&2
        exit 1
    fi
    SUDO=(sudo)
else
    SUDO=()
fi

"${SUDO[@]}" mkdir -p "$INSTALL_DIR" "$BIN_DIR"
"${SUDO[@]}" python3 -m venv --clear "$INSTALL_DIR"
"${SUDO[@]}" "$INSTALL_DIR/bin/python" -m pip install --quiet --upgrade pip
"${SUDO[@]}" "$INSTALL_DIR/bin/python" -m pip install --quiet "$SOURCE_DIR"
"${SUDO[@]}" ln -sfn "$INSTALL_DIR/bin/rmcm" "$BIN_DIR/rmcm"

echo "Installed rmcm globally to $BIN_DIR/rmcm (from $INSTALL_DIR)."

if ! command -v rmcm >/dev/null 2>&1; then
    echo "Note: $BIN_DIR is not on your PATH."
fi
