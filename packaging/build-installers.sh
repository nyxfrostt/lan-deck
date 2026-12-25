#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="0.1.0"
DIST_DIR="$ROOT_DIR/dist"
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

mkdir -p "$DIST_DIR"

echo "==> 1/4 Budowanie wersji release dla Linux (x86_64)..."
cargo build --release --manifest-path "$ROOT_DIR/Cargo.toml"

echo "==> 2/4 Tworzenie pakietu Debian/Ubuntu (.deb) oraz archiwum Linux (.tar.gz)..."
DEB_ROOT="$STAGE_DIR/lan-deck_${VERSION}_amd64"
mkdir -p "$DEB_ROOT/DEBIAN" \
         "$DEB_ROOT/usr/bin" \
         "$DEB_ROOT/usr/share/applications" \
         "$DEB_ROOT/usr/share/icons/hicolor/scalable/apps"

install -m 0755 "$ROOT_DIR/target/release/lan-deck" "$DEB_ROOT/usr/bin/lan-deck"
install -m 0644 "$ROOT_DIR/packaging/linux/lan-deck.desktop" "$DEB_ROOT/usr/share/applications/lan-deck.desktop"
install -m 0644 "$ROOT_DIR/assets/icon.svg" "$DEB_ROOT/usr/share/icons/hicolor/scalable/apps/lan-deck.svg"

cat > "$DEB_ROOT/DEBIAN/control" <<EOF
Package: lan-deck
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: amd64
Maintainer: LAN Deck <noreply@local>
Description: Telefon jako własny Stream Deck (LAN Macro Pad & PC Controller)
 Lekki serwer HTTP/WebSocket serwujący interfejs PWA dostępny w lokalnej sieci Wi-Fi.
EOF

dpkg-deb --build --root-owner-group "$DEB_ROOT" "$DIST_DIR/lan-deck_${VERSION}_amd64.deb"

# Portable Linux tar.gz
LINUX_PORTABLE="$STAGE_DIR/lan-deck-${VERSION}-linux-x86_64"
mkdir -p "$LINUX_PORTABLE"
install -m 0755 "$ROOT_DIR/target/release/lan-deck" "$LINUX_PORTABLE/lan-deck"
install -m 0755 "$ROOT_DIR/packaging/linux/install.sh" "$LINUX_PORTABLE/install.sh"
install -m 0644 "$ROOT_DIR/packaging/linux/lan-deck.desktop" "$LINUX_PORTABLE/lan-deck.desktop"
install -m 0644 "$ROOT_DIR/assets/icon.svg" "$LINUX_PORTABLE/lan-deck.svg"
tar -C "$STAGE_DIR" -czf "$DIST_DIR/lan-deck-${VERSION}-linux-x86_64.tar.gz" "lan-deck-${VERSION}-linux-x86_64"

echo "==> 3/4 Cross-kompilacja wersji release dla Windows (x86_64)..."
cargo build --release --target x86_64-pc-windows-gnu --manifest-path "$ROOT_DIR/Cargo.toml"

echo "==> 4/4 Tworzenie instalatora Windows (.exe NSIS) oraz paczki portable (.zip)..."
(cd "$ROOT_DIR/packaging/windows" && makensis -V2 installer.nsi)

WIN_PORTABLE="$STAGE_DIR/lan-deck-${VERSION}-windows-x86_64"
mkdir -p "$WIN_PORTABLE"
cp "$ROOT_DIR/target/x86_64-pc-windows-gnu/release/lan-deck.exe" "$WIN_PORTABLE/lan-deck.exe"
(cd "$STAGE_DIR" && zip -q -r "$DIST_DIR/lan-deck-${VERSION}-windows-x86_64.zip" "lan-deck-${VERSION}-windows-x86_64")

echo ""
echo "Gotowe! Wygenerowane instalatory i paczki w $DIST_DIR:"
ls -lh "$DIST_DIR"
