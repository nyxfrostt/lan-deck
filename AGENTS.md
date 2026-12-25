# AGENTS.md — Guide for AI Coding Agents

This file documents the architecture, conventions, build/release workflow, and roadmap of **LAN Deck** so any AI coding agent can safely understand, maintain, and extend the project.

---

## 1. Project Overview
**LAN Deck** is a lightweight, single-binary Rust server ("Phone as a Stream Deck" / LAN Macro Pad & PC Controller) that serves an embedded vanilla HTML/CSS/JS Progressive Web App (PWA) over the local Wi-Fi network.
- **Zero frontend build step:** all web assets in `assets/` are compiled into the binary via `rust-embed`.
- **Single-command run:** `cargo run` generates a default `config.toml`, prints a terminal QR code with the LAN IP + pairing token, and starts the HTTP/WebSocket server.
- **Cross-platform:** targets Windows (`x86_64-pc-windows-gnu` / MSVC) and Linux (`x86_64-unknown-linux-gnu`).

---

## 2. Repository Structure
```text
lan-deck/
├── Cargo.toml                         # Rust 2024 edition dependencies
├── .cargo/config.toml                 # MinGW-w64 cross-compilation config for Windows
├── src/
│   ├── main.rs                        # CLI/env config resolution, LAN IP, QR code banner, Axum startup, graceful shutdown
│   ├── config.rs                      # Config/Page/Tile/Action TOML models, validation, defaults, unit tests
│   ├── actions.rs                     # Async action execution (enigo hotkeys/media/text, commands, open_url) + tests
│   ├── telemetry.rs                   # 1.5s background sysinfo CPU/RAM collector -> tokio::sync::broadcast
│   └── server.rs                      # Axum router, constant-time token auth, WebSocket handler, hot-reload, rust-embed + tests
├── assets/                            # Embedded into binary via #[derive(RustEmbed)] #[folder = "assets/"]
│   ├── index.html                     # PWA shell, header controls, tile grid, page tabs, pairing modal
│   ├── style.css                      # Dark Stream Deck theme, responsive portrait/landscape grid, animations
│   ├── app.js                         # Vanilla JS client: WS auto-reconnect, Wake Lock, haptics, widgets, SVG icons
│   ├── manifest.json                  # PWA standalone manifest
│   └── icon.svg                       # App icon / favicon
└── packaging/
    ├── build-installers.sh            # Builds Linux .deb, Linux .tar.gz, Windows NSIS setup.exe, Windows .zip into dist/
    ├── linux/lan-deck.desktop         # Freedesktop desktop entry
    ├── linux/install.sh               # User-local Linux install script (~/.local/bin)
    └── windows/installer.nsi          # NSIS Windows installer (shortcuts, firewall rule TCP 8420, uninstaller)
```

---

## 3. Architecture & Contracts

### 3.1 Configuration (`src/config.rs`)
- Loaded via `Config::load_or_create(&path)`.
- Path resolution order (`src/main.rs::resolve_config_path`):
  1. `--config <path>` / `-c <path>` CLI argument
  2. `LAN_DECK_CONFIG` environment variable
  3. `./config.toml` if it already exists in CWD
  4. User config dir (`%APPDATA%\lan-deck\config.toml` on Windows, `~/.config/lan-deck/config.toml` on Linux) when the executable is installed in a system directory (`/usr/`, `/opt/`, `Program Files`)
  5. Fallback: `./config.toml`
- Every `Tile` has a globally unique `id` across all `pages` (enforced by `Config::validate()`).
- `Action` uses `#[serde(tag = "type", rename_all = "snake_case")]` flattened into `Tile`:
  - `hotkey { keys: String }`
  - `media { command: play_pause | next | prev | vol_up | vol_down | mute }`
  - `command { program: String, args: Vec<String> }`
  - `open_url { url: String }` (must start with `http://` or `https://`)
  - `text { content: String }`
  - `widget { metric: cpu_usage | ram_usage | clock }`

### 3.2 Authentication & HTTP/WS Protocol (`src/server.rs`)
- Token accepted via `?token=<TOKEN>`, `X-Deck-Token: <TOKEN>`, or `Authorization: Bearer <TOKEN>`.
- Verified in constant time by `verify_token()`. Unauthorized requests return `401 Unauthorized`.
- **Routes:**
  - `GET /`, `GET /{*path}` — embedded static files from `assets/` (note Axum 0.8 wildcard syntax `{*path}`).
  - `GET /ws?token=...` — WebSocket endpoint.
  - `GET /api/config` — returns `{ grid, pages }` (authorized).
  - `POST /api/reload` — reloads `config.toml` from disk and broadcasts updated config to all WS clients (authorized).
- **WebSocket JSON Messages:**
  - Client -> Server:
    - `{"type":"trigger_tile","tile_id":"...","request_id":"..."}`
    - `{"type":"reload_config","request_id":"..."}`
    - `{"type":"ping"}`
  - Server -> Client:
    - `{"type":"config","grid":{...},"pages":[...]}`
    - `{"type":"telemetry","data":{"cpu_percent":...,"ram_used_gb":...,"ram_total_gb":...,"ram_percent":...,"timestamp_ms":...}}`
    - `{"type":"action_result","tile_id":"...","request_id":"...","status":"ok"|"error","message":"..."}`
    - `{"type":"reload_result","request_id":"...","status":"ok"|"error","message":"..."}`
    - `{"type":"pong"}`

### 3.3 Action Execution (`src/actions.rs`)
- All `enigo` and `open::that_detached` calls MUST run inside `tokio::task::spawn_blocking` so they never block the async runtime and avoid `!Send` issues on X11/Win32.
- `command` actions spawn via `tokio::process::Command` with stdio set to `Stdio::null()` and reap child exit in a detached Tokio task.
- Modifier keys in `send_key_combo` are always released in reverse order even if clicking the main key fails.

---

## 4. Coding Conventions & Quality Rules
1. **No `unwrap()` / `expect()`** in runtime network, config, telemetry, or action paths (only allowed in `#[cfg(test)]`). Use `thiserror` for module errors and `anyhow` in `main.rs`.
2. **Zero compiler warnings:** always verify with `cargo check --all-targets` and `cargo test`.
3. **Keep frontend build-free:** do not introduce mandatory `npm`/bundler build steps unless explicitly requested. Vanilla ES/CSS in `assets/` is embedded directly by `rust-embed`.
4. **Update tests when changing config/auth/actions:** add unit tests in `src/config.rs`, `src/actions.rs`, or `src/server.rs`.
5. **Cross-platform compatibility:** `sysinfo` 0.40+ returns `Result<System, Error>` from `System::new_with_specifics`; `enigo` 0.6 defaults to pure-Rust `x11rb` on Linux and Win32 on Windows. Test both Linux and Windows cross-compilation (`cargo check --target x86_64-pc-windows-gnu`) when touching OS-specific code.

---

## 5. Common Commands
```bash
# Run locally in dev mode
cargo run

# Run all unit tests
cargo test

# Verify zero warnings across bin & tests
cargo check --all-targets

# Cross-check Windows build
cargo check --target x86_64-pc-windows-gnu

# Build all installers (.deb, .tar.gz, Windows NSIS setup.exe, Windows .zip) into dist/
./packaging/build-installers.sh
```

---

## 6. High-Value Improvement Roadmap (Ideas for Future Agents)
When asked to extend or polish LAN Deck, prioritize these high-impact features:

1. **In-App Visual Tile Editor (Web UI + `PUT /api/config`):**
   - Allow adding, editing, reordering (drag-and-drop), and deleting tiles/pages directly from the browser/phone and saving back to `config.toml` via `Config::save_to_file()`.
2. **Automatic Config File Watcher (`notify` crate):**
   - Watch `config.toml` for external edits and automatically call `reload_config_from_disk()` without requiring the user to press the Reload button.
3. **System Tray Icon (`tray-icon` + `muda`):**
   - Run the PC server minimized in the Windows/Linux system tray with quick menu actions: *Show QR Code*, *Open config.toml*, *Reload Config*, *Autostart on Login*, *Quit*.
4. **Macro Sequences & Delays (`type = "macro"`):**
   - Support chaining multiple actions in one tile with configurable delays (e.g., open app -> wait 500ms -> press hotkey -> type text).
5. **More Live Widgets & Bidirectional State:**
   - Add `gpu_usage`, `net_speed` (download/upload KB/s), `disk_usage`, `battery`, and `active_window` / `now_playing` (media title via SMTC on Windows / MPRIS on Linux).
6. **OBS Studio / Home Assistant / Webhook Action (`type = "http_request"`):**
   - Send HTTP GET/POST requests (e.g., toggle smart lights, trigger webhooks, or integrate OBS WebSocket v5 for scene switching & recording status).
7. **Self-Signed LAN HTTPS (Optional TLS Mode):**
   - Generate a local self-signed certificate (e.g. `rcgen` + `axum-server` with `rustls`) so mobile browsers allow `navigator.wakeLock` and full PWA installability over non-localhost LAN IPs.
8. **Custom Icons & Tile Spans:**
   - Support `col_span` / `row_span` (e.g., 2x1 wide widgets), custom PNG/SVG icon uploads stored alongside `config.toml`, and per-tile confirmation prompts (`confirm = true`) for destructive actions like Shutdown/Sleep.
9. **Wayland Native Input Support:**
   - Add an optional Cargo feature enabling `enigo/libei_tokio` or `enigo/wayland` for pure Wayland Linux desktops without XWayland.
