# LAN Deck — Telefon jako własny Stream Deck

Lekki serwer napisany w **Rust** (Windows / Linux), który udostępnia responsywny panel dotykowy **PWA** w lokalnej sieci Wi-Fi. Zeskanuj kod QR telefonem, połóż go obok klawiatury i steruj komputerem bez kabli i bez dodatkowych aplikacji ze sklepu.

## Funkcjonalności
- **Jedna binarka (`rust-embed`):** frontend HTML/CSS/JS wbudowany bezpośrednio w plik wykonywalny — zero Node.js/npm w runtime.
- **Szybkie parowanie QR + Token:** przy starcie serwer wykrywa lokalne IP, generuje 6-znakowy PIN i wyświetla kod QR w terminalu. Połączenia WebSocket wymagają tokenu (`401` dla nieautoryzowanych).
- **Wiele stron / profili:** przełączane paskiem zakładek (`Ogólne`, `Praca`, `Media`), z konfigurowalną siatką (`cols`, `rows`).
- **6 typów kafelków:** `hotkey`, `media`, `command`, `open_url`, `text` (snippety), `widget` (podgląd **CPU**, **RAM** i **zegara** na żywo co 1.5 s).
- **Przeładowanie na żywo:** edytuj `config.toml` i kliknij **Reload** na telefonie — bez restartu serwera.
- **PWA na telefon:** ciemny motyw Stream Deck, responsywność pion/poziom, haptyka (`navigator.vibrate`), blokada zoomu i **Wake Lock API**.

## Szybki start

### Z gotowych instalatorów (GitHub Releases)
- **Windows:** pobierz `lan-deck-0.1.0-windows-x86_64-setup.exe` (kreator instalacji z regułą zapory TCP 8420) lub wersję portable `.zip`.
- **Ubuntu / Debian:** pobierz `lan-deck_0.1.0_amd64.deb` i uruchom `sudo apt install ./lan-deck_0.1.0_amd64.deb`.
- **Inny Linux:** pobierz `lan-deck-0.1.0-linux-x86_64.tar.gz`, rozpakuj i uruchom `./install.sh`.

### Ze źródeł (Rust)
```bash
cargo run
```
Aplikacja utworzy domyślny `config.toml` i wyświetli kod QR w terminalu.

## Konfiguracja (`config.toml`)
```toml
[[pages.tiles]]
id = "discord-mute"
label = "Wycisz"
icon = "🎙️"
color = "#dc2626"
type = "hotkey"
keys = "Ctrl+Shift+M"
```
Dostępne typy: `hotkey`, `media` (`play_pause`, `next`, `prev`, `vol_up`, `vol_down`, `mute`), `command` (`program`, `args`), `open_url` (`url`), `text` (`content`), `widget` (`cpu_usage`, `ram_usage`, `clock`).

## Dla agentów AI i współtwórców
Zobacz [AGENTS.md](AGENTS.md) — pełna mapa architektury, protokołu WebSocket, konwencji kodu oraz lista proponowanych ulepszeń.
