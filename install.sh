#!/usr/bin/env bash
# Build and install Manatee File Manager for the current user.
#
#   ./install.sh            build release and install to ~/.local
#   ./install.sh --system   install to /usr/local (requires sudo)
#   ./install.sh --no-build install the existing target/release/manatee
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

PREFIX="${PREFIX:-$HOME/.local}"
BINDIR="$PREFIX/bin"
APPDIR="$PREFIX/share/applications"
ICONDIR="$PREFIX/share/icons/hicolor"
SYSTEM=0
BUILD=1

for arg in "$@"; do
    case "$arg" in
        --system) SYSTEM=1; PREFIX="/usr/local"; BINDIR="$PREFIX/bin"; APPDIR="$PREFIX/share/applications"; ICONDIR="$PREFIX/share/icons/hicolor" ;;
        --no-build) BUILD=0 ;;
        --help|-h)
            sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
    esac
done

if [[ "$BUILD" == "1" ]]; then
    echo "Building release binary…"
    cargo build --release
fi

BIN="$ROOT/target/release/manatee"
if [[ ! -x "$BIN" ]]; then
    echo "error: $BIN not found (run without --no-build)" >&2
    exit 1
fi

SUDO=""
if [[ "$SYSTEM" == "1" && "$(id -u)" != "0" ]]; then
    SUDO="sudo"
fi

echo "Installing binary to $BINDIR"
$SUDO install -d "$BINDIR"
$SUDO install -m 0755 "$BIN" "$BINDIR/manatee"

echo "Installing icons to $ICONDIR"
for size in 16 24 32 48 64 128 256 512; do
    src="$ROOT/assets/icons/manatee-$size.png"
    [[ -f "$src" ]] || continue
    $SUDO install -d "$ICONDIR/${size}x${size}/apps"
    $SUDO install -m 0644 "$src" "$ICONDIR/${size}x${size}/apps/manatee.png"
done

echo "Installing desktop entry to $APPDIR"
$SUDO install -d "$APPDIR"
$SUDO install -m 0644 "$ROOT/manatee.desktop" "$APPDIR/manatee.desktop"

# Refresh caches when available (ignore failures in minimal environments).
if command -v update-desktop-database >/dev/null 2>&1; then
    $SUDO update-desktop-database "$APPDIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    $SUDO gtk-update-icon-cache -f -t "$ICONDIR" >/dev/null 2>&1 || true
fi

echo
echo "Manatee installed."
echo "  Binary:  $BINDIR/manatee"
if [[ ":$PATH:" != *":$BINDIR:"* ]]; then
    echo "  Note:    $BINDIR is not on your PATH."
    echo "           Add: export PATH=\"$BINDIR:\$PATH\""
fi
