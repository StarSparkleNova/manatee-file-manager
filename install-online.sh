#!/usr/bin/env sh
# Install Manatee from the latest GitHub release — no Rust toolchain needed.
#
#   curl -fsSL https://raw.githubusercontent.com/StarSparkleNova/manatee-file-manager/master/install-online.sh | sh
#
# Options (environment variables):
#   PREFIX=/usr/local   install system-wide (uses sudo)
#   VERSION=v0.1.0      pin a specific release
set -eu

REPO="StarSparkleNova/manatee-file-manager"
PREFIX="${PREFIX:-$HOME/.local}"
VERSION="${VERSION:-}"

case "$(uname -m)" in
    x86_64|amd64) TARGET="x86_64-unknown-linux-gnu" ;;
    aarch64|arm64) TARGET="aarch64-unknown-linux-gnu" ;;
    *) echo "error: unsupported architecture $(uname -m)" >&2; exit 1 ;;
esac

if [ -z "$VERSION" ]; then
    LATEST="$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" || true)"
    if command -v python3 >/dev/null 2>&1; then
        VERSION="$(printf '%s' "$LATEST" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("tag_name",""))' 2>/dev/null || true)"
    fi
    if [ -z "$VERSION" ]; then
        VERSION="$(printf '%s' "$LATEST" | grep -m1 '"tag_name"' | sed -E 's/.*"tag_name"[[:space:]]*:[[:space:]]*"([^"]+)".*/\1/')"
    fi
fi
if [ -z "$VERSION" ]; then
    echo "error: could not determine the latest release" >&2
    exit 1
fi

ASSET="manatee-$TARGET.tar.gz"
URL="https://github.com/$REPO/releases/download/$VERSION/$ASSET"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "Downloading $ASSET ($VERSION)…"
if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$URL" -o "$TMP/$ASSET"
else
    wget -q "$URL" -O "$TMP/$ASSET"
fi

tar -C "$TMP" -xzf "$TMP/$ASSET"
SRC="$TMP/manatee-$TARGET"

SUDO=""
if [ "$PREFIX" = "/usr/local" ] && [ "$(id -u)" != "0" ]; then
    SUDO="sudo"
fi

echo "Installing to $PREFIX"
$SUDO install -d "$PREFIX/bin"
$SUDO install -m 0755 "$SRC/manatee" "$PREFIX/bin/manatee"

for size in 16 24 32 48 64 128 256 512; do
    $SUDO install -d "$PREFIX/share/icons/hicolor/${size}x${size}/apps"
    $SUDO install -m 0644 "$SRC/icons/${size}x${size}/apps/manatee.png" \
        "$PREFIX/share/icons/hicolor/${size}x${size}/apps/manatee.png"
done

$SUDO install -d "$PREFIX/share/applications"
$SUDO install -m 0644 "$SRC/manatee.desktop" "$PREFIX/share/applications/manatee.desktop"

command -v update-desktop-database >/dev/null 2>&1 && \
    $SUDO update-desktop-database "$PREFIX/share/applications" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && \
    $SUDO gtk-update-icon-cache -f -t "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true

echo
echo "Manatee $VERSION installed."
case ":$PATH:" in
    *":$PREFIX/bin:"*) ;;
    *) echo "Add to PATH:  export PATH=\"$PREFIX/bin:\$PATH\"" ;;
esac