#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${HOME}/.local/bin"
APP_DIR="${HOME}/.local/share/applications"
ICON_DIR="${HOME}/.local/share/icons/hicolor/scalable/apps"

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"
install -m 0755 "$SCRIPT_DIR/lan-deck" "$BIN_DIR/lan-deck"
install -m 0644 "$SCRIPT_DIR/lan-deck.desktop" "$APP_DIR/lan-deck.desktop"
install -m 0644 "$SCRIPT_DIR/lan-deck.svg" "$ICON_DIR/lan-deck.svg"

echo "Zainstalowano LAN Deck w $BIN_DIR/lan-deck"
echo "Uruchom poleceniem: lan-deck (lub z menu aplikacji)"
