use std::collections::HashSet;
use std::fs;
use std::path::Path;

use rand::Rng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const DEFAULT_CONFIG_PATH: &str = "config.toml";

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("Nie udało się odczytać pliku konfiguracji '{path}': {source}")]
    IoRead {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("Nie udało się zapisać pliku konfiguracji '{path}': {source}")]
    IoWrite {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("Błąd parsowania TOML: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("Błąd serializacji TOML: {0}")]
    Serialize(#[from] toml::ser::Error),
    #[error("Błąd walidacji konfiguracji: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub grid: GridConfig,
    pub pages: Vec<Page>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServerConfig {
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub token: Option<String>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: default_host(),
            port: default_port(),
            token: None,
        }
    }
}

fn default_host() -> String {
    "0.0.0.0".to_string()
}

fn default_port() -> u16 {
    8420
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GridConfig {
    #[serde(default = "default_cols")]
    pub cols: usize,
    #[serde(default = "default_rows")]
    pub rows: usize,
}

impl Default for GridConfig {
    fn default() -> Self {
        Self {
            cols: default_cols(),
            rows: default_rows(),
        }
    }
}

fn default_cols() -> usize {
    4
}

fn default_rows() -> usize {
    3
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Page {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub cols: Option<usize>,
    #[serde(default)]
    pub rows: Option<usize>,
    pub tiles: Vec<Tile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Tile {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default = "default_tile_color")]
    pub color: String,
    #[serde(flatten)]
    pub action: Action,
}

fn default_tile_color() -> String {
    "#27272a".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Hotkey {
        keys: String,
    },
    Media {
        command: MediaCommand,
    },
    Command {
        program: String,
        #[serde(default)]
        args: Vec<String>,
    },
    OpenUrl {
        url: String,
    },
    Text {
        content: String,
    },
    Widget {
        metric: WidgetMetric,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MediaCommand {
    PlayPause,
    Next,
    Prev,
    VolUp,
    VolDown,
    Mute,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WidgetMetric {
    CpuUsage,
    RamUsage,
    Clock,
}

impl Config {
    /// Generates a 6-character uppercase alphanumeric pairing token (avoiding ambiguous chars like 0/O, 1/I).
    pub fn generate_token() -> String {
        const CHARSET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        let mut rng = rand::thread_rng();
        (0..6)
            .map(|_| {
                let idx = rng.gen_range(0..CHARSET.len());
                CHARSET[idx] as char
            })
            .collect()
    }

    /// Loads configuration from `path`. If the file does not exist, generates a default
    /// configuration, saves it to `path`, and returns it.
    pub fn load_or_create(path: &Path) -> Result<(Self, bool), ConfigError> {
        if path.exists() {
            let cfg = Self::load_from_file(path)?;
            Ok((cfg, false))
        } else {
            let cfg = Self::default_with_generated_token();
            cfg.save_to_file(path)?;
            Ok((cfg, true))
        }
    }

    /// Loads and validates configuration from a TOML file.
    pub fn load_from_file(path: &Path) -> Result<Self, ConfigError> {
        let raw = fs::read_to_string(path).map_err(|source| ConfigError::IoRead {
            path: path.display().to_string(),
            source,
        })?;
        Self::from_toml_str(&raw)
    }

    /// Parses and validates configuration from a TOML string.
    pub fn from_toml_str(raw: &str) -> Result<Self, ConfigError> {
        let config: Config = toml::from_str(raw)?;
        config.validate()?;
        Ok(config)
    }

    /// Serializes and writes the configuration to `path`.
    pub fn save_to_file(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|source| ConfigError::IoWrite {
                    path: path.display().to_string(),
                    source,
                })?;
            }
        }
        let toml_str = toml::to_string_pretty(self)?;
        let header = "# Konfiguracja LAN Deck (Telefon jako własny Stream Deck)\n\
                      # Po edycji kliknij ikonę przeładowania w aplikacji na telefonie.\n\n";
        fs::write(path, format!("{header}{toml_str}")).map_err(|source| ConfigError::IoWrite {
            path: path.display().to_string(),
            source,
        })
    }

    /// Resolves the effective pairing token: uses the configured token if present and non-empty,
    /// otherwise generates a fresh 6-character token.
    pub fn effective_token(&self) -> String {
        self.server
            .token
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(Self::generate_token)
    }

    /// Finds a tile by its unique ID across all pages.
    pub fn find_tile(&self, tile_id: &str) -> Option<&Tile> {
        self.pages
            .iter()
            .flat_map(|page| page.tiles.iter())
            .find(|tile| tile.id == tile_id)
    }

    /// Validates structural and semantic invariants of the configuration.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.server.port == 0 {
            return Err(ConfigError::Validation(
                "Port serwera musi być większy od 0".to_string(),
            ));
        }

        if !(1..=12).contains(&self.grid.cols) || !(1..=12).contains(&self.grid.rows) {
            return Err(ConfigError::Validation(
                "Rozmiar siatki (cols, rows) musi mieścić się w przedziale 1..=12".to_string(),
            ));
        }

        if self.pages.is_empty() {
            return Err(ConfigError::Validation(
                "Konfiguracja musi zawierać co najmniej jedną stronę ([[pages]])".to_string(),
            ));
        }

        let mut page_ids = HashSet::new();
        let mut tile_ids = HashSet::new();

        for page in &self.pages {
            if page.id.trim().is_empty() {
                return Err(ConfigError::Validation(
                    "Identyfikator strony (page.id) nie może być pusty".to_string(),
                ));
            }
            if !page_ids.insert(page.id.as_str()) {
                return Err(ConfigError::Validation(format!(
                    "Zduplikowane page.id: '{}'",
                    page.id
                )));
            }
            if let Some(cols) = page.cols {
                if !(1..=12).contains(&cols) {
                    return Err(ConfigError::Validation(format!(
                        "Strona '{}': cols musi mieścić się w 1..=12",
                        page.id
                    )));
                }
            }
            if let Some(rows) = page.rows {
                if !(1..=12).contains(&rows) {
                    return Err(ConfigError::Validation(format!(
                        "Strona '{}': rows musi mieścić się w 1..=12",
                        page.id
                    )));
                }
            }

            for tile in &page.tiles {
                if tile.id.trim().is_empty() {
                    return Err(ConfigError::Validation(format!(
                        "Strona '{}': tile.id nie może być pusty",
                        page.id
                    )));
                }
                if !tile_ids.insert(tile.id.as_str()) {
                    return Err(ConfigError::Validation(format!(
                        "Zduplikowane tile.id: '{}'",
                        tile.id
                    )));
                }
                match &tile.action {
                    Action::Hotkey { keys } if keys.trim().is_empty() => {
                        return Err(ConfigError::Validation(format!(
                            "Kafelek '{}': pole 'keys' dla hotkey nie może być puste",
                            tile.id
                        )));
                    }
                    Action::Command { program, .. } if program.trim().is_empty() => {
                        return Err(ConfigError::Validation(format!(
                            "Kafelek '{}': pole 'program' dla command nie może być puste",
                            tile.id
                        )));
                    }
                    Action::OpenUrl { url } => {
                        let trimmed = url.trim();
                        if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
                            return Err(ConfigError::Validation(format!(
                                "Kafelek '{}': URL musi zaczynać się od http:// lub https://",
                                tile.id
                            )));
                        }
                    }
                    Action::Text { content } if content.is_empty() => {
                        return Err(ConfigError::Validation(format!(
                            "Kafelek '{}': pole 'content' dla text nie może być puste",
                            tile.id
                        )));
                    }
                    _ => {}
                }
            }
        }

        Ok(())
    }

    /// Creates a sensible default configuration with 3 pages: Ogólne, Praca, Media.
    pub fn default_with_generated_token() -> Self {
        let mut cfg = Self::default_config();
        cfg.server.token = Some(Self::generate_token());
        cfg
    }

    /// Creates the default layout without a random token (deterministic for tests).
    pub fn default_config() -> Self {
        let terminal_program = if cfg!(target_os = "windows") {
            "cmd".to_string()
        } else {
            "x-terminal-emulator".to_string()
        };
        let terminal_args = if cfg!(target_os = "windows") {
            vec!["/C".to_string(), "start".to_string(), "cmd".to_string()]
        } else {
            vec![]
        };

        Self {
            server: ServerConfig::default(),
            grid: GridConfig { cols: 4, rows: 3 },
            pages: vec![
                Page {
                    id: "general".to_string(),
                    name: "Ogólne".to_string(),
                    icon: Some("🏠".to_string()),
                    cols: None,
                    rows: None,
                    tiles: vec![
                        Tile {
                            id: "widget-cpu".to_string(),
                            label: "CPU".to_string(),
                            icon: "svg:cpu".to_string(),
                            color: "#0f766e".to_string(),
                            action: Action::Widget {
                                metric: WidgetMetric::CpuUsage,
                            },
                        },
                        Tile {
                            id: "widget-ram".to_string(),
                            label: "RAM".to_string(),
                            icon: "svg:ram".to_string(),
                            color: "#1d4ed8".to_string(),
                            action: Action::Widget {
                                metric: WidgetMetric::RamUsage,
                            },
                        },
                        Tile {
                            id: "widget-clock".to_string(),
                            label: "Zegar".to_string(),
                            icon: "svg:clock".to_string(),
                            color: "#3f3f46".to_string(),
                            action: Action::Widget {
                                metric: WidgetMetric::Clock,
                            },
                        },
                        Tile {
                            id: "show-desktop".to_string(),
                            label: "Pulpit".to_string(),
                            icon: "🖥️".to_string(),
                            color: "#2563eb".to_string(),
                            action: Action::Hotkey {
                                keys: "Win+D".to_string(),
                            },
                        },
                        Tile {
                            id: "alt-tab".to_string(),
                            label: "Przełącz okno".to_string(),
                            icon: "🔀".to_string(),
                            color: "#4f46e5".to_string(),
                            action: Action::Hotkey {
                                keys: "Alt+Tab".to_string(),
                            },
                        },
                        Tile {
                            id: "open-terminal".to_string(),
                            label: "Terminal".to_string(),
                            icon: "svg:terminal".to_string(),
                            color: "#18181b".to_string(),
                            action: Action::Command {
                                program: terminal_program,
                                args: terminal_args,
                            },
                        },
                        Tile {
                            id: "open-github".to_string(),
                            label: "GitHub".to_string(),
                            icon: "svg:globe".to_string(),
                            color: "#334155".to_string(),
                            action: Action::OpenUrl {
                                url: "https://github.com".to_string(),
                            },
                        },
                        Tile {
                            id: "lock-screen".to_string(),
                            label: "Zablokuj PC".to_string(),
                            icon: "🔒".to_string(),
                            color: "#b91c1c".to_string(),
                            action: Action::Hotkey {
                                keys: "Win+L".to_string(),
                            },
                        },
                    ],
                },
                Page {
                    id: "work".to_string(),
                    name: "Praca".to_string(),
                    icon: Some("💼".to_string()),
                    cols: None,
                    rows: None,
                    tiles: vec![
                        Tile {
                            id: "copy".to_string(),
                            label: "Kopiuj".to_string(),
                            icon: "📋".to_string(),
                            color: "#0284c7".to_string(),
                            action: Action::Hotkey {
                                keys: "Ctrl+C".to_string(),
                            },
                        },
                        Tile {
                            id: "paste".to_string(),
                            label: "Wklej".to_string(),
                            icon: "📌".to_string(),
                            color: "#0369a1".to_string(),
                            action: Action::Hotkey {
                                keys: "Ctrl+V".to_string(),
                            },
                        },
                        Tile {
                            id: "undo".to_string(),
                            label: "Cofnij".to_string(),
                            icon: "↩️".to_string(),
                            color: "#ca8a04".to_string(),
                            action: Action::Hotkey {
                                keys: "Ctrl+Z".to_string(),
                            },
                        },
                        Tile {
                            id: "mic-mute-shortcut".to_string(),
                            label: "Mikrofon".to_string(),
                            icon: "🎙️".to_string(),
                            color: "#dc2626".to_string(),
                            action: Action::Hotkey {
                                keys: "Ctrl+Shift+M".to_string(),
                            },
                        },
                        Tile {
                            id: "snippet-thanks".to_string(),
                            label: "Podpis".to_string(),
                            icon: "✍️".to_string(),
                            color: "#7c3aed".to_string(),
                            action: Action::Text {
                                content: "Pozdrawiam serdecznie!".to_string(),
                            },
                        },
                        Tile {
                            id: "snippet-lgtm".to_string(),
                            label: "LGTM".to_string(),
                            icon: "✅".to_string(),
                            color: "#15803d".to_string(),
                            action: Action::Text {
                                content: "LGTM, świetna robota!".to_string(),
                            },
                        },
                        Tile {
                            id: "open-docs".to_string(),
                            label: "Rust Docs".to_string(),
                            icon: "🦀".to_string(),
                            color: "#c2410c".to_string(),
                            action: Action::OpenUrl {
                                url: "https://doc.rust-lang.org/std/".to_string(),
                            },
                        },
                        Tile {
                            id: "save-all".to_string(),
                            label: "Zapisz".to_string(),
                            icon: "💾".to_string(),
                            color: "#059669".to_string(),
                            action: Action::Hotkey {
                                keys: "Ctrl+S".to_string(),
                            },
                        },
                    ],
                },
                Page {
                    id: "media".to_string(),
                    name: "Media".to_string(),
                    icon: Some("🎵".to_string()),
                    cols: None,
                    rows: None,
                    tiles: vec![
                        Tile {
                            id: "media-prev".to_string(),
                            label: "Poprzedni".to_string(),
                            icon: "svg:prev".to_string(),
                            color: "#4338ca".to_string(),
                            action: Action::Media {
                                command: MediaCommand::Prev,
                            },
                        },
                        Tile {
                            id: "media-play-pause".to_string(),
                            label: "Play / Pauza".to_string(),
                            icon: "svg:play".to_string(),
                            color: "#16a34a".to_string(),
                            action: Action::Media {
                                command: MediaCommand::PlayPause,
                            },
                        },
                        Tile {
                            id: "media-next".to_string(),
                            label: "Następny".to_string(),
                            icon: "svg:next".to_string(),
                            color: "#4338ca".to_string(),
                            action: Action::Media {
                                command: MediaCommand::Next,
                            },
                        },
                        Tile {
                            id: "media-mute".to_string(),
                            label: "Wycisz".to_string(),
                            icon: "svg:mute".to_string(),
                            color: "#dc2626".to_string(),
                            action: Action::Media {
                                command: MediaCommand::Mute,
                            },
                        },
                        Tile {
                            id: "media-vol-down".to_string(),
                            label: "Ciszej".to_string(),
                            icon: "svg:vol_down".to_string(),
                            color: "#0891b2".to_string(),
                            action: Action::Media {
                                command: MediaCommand::VolDown,
                            },
                        },
                        Tile {
                            id: "media-vol-up".to_string(),
                            label: "Głośniej".to_string(),
                            icon: "svg:vol_up".to_string(),
                            color: "#0284c7".to_string(),
                            action: Action::Media {
                                command: MediaCommand::VolUp,
                            },
                        },
                        Tile {
                            id: "open-youtube".to_string(),
                            label: "YouTube".to_string(),
                            icon: "▶️".to_string(),
                            color: "#b91c1c".to_string(),
                            action: Action::OpenUrl {
                                url: "https://www.youtube.com".to_string(),
                            },
                        },
                        Tile {
                            id: "open-spotify".to_string(),
                            label: "Spotify Web".to_string(),
                            icon: "🎧".to_string(),
                            color: "#15803d".to_string(),
                            action: Action::OpenUrl {
                                url: "https://open.spotify.com".to_string(),
                            },
                        },
                    ],
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_valid_and_roundtrips_toml() {
        let cfg = Config::default_config();
        assert!(cfg.validate().is_ok());

        let serialized = toml::to_string_pretty(&cfg).expect("serialize default config");
        let parsed = Config::from_toml_str(&serialized).expect("parse default config");
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn parses_all_tile_action_types() {
        let raw = r##"
[server]
host = "0.0.0.0"
port = 9000
token = "ABC123"

[grid]
cols = 4
rows = 3

[[pages]]
id = "main"
name = "Główna"

[[pages.tiles]]
id = "t-hotkey"
label = "Mute Mic"
icon = "🎙️"
color = "#ff0000"
type = "hotkey"
keys = "Ctrl+Shift+M"

[[pages.tiles]]
id = "t-media"
label = "Play"
icon = "svg:play"
color = "#00ff00"
type = "media"
command = "play_pause"

[[pages.tiles]]
id = "t-cmd"
label = "Echo"
icon = "svg:terminal"
color = "#111111"
type = "command"
program = "echo"
args = ["hello", "world"]

[[pages.tiles]]
id = "t-url"
label = "Rust"
icon = "🦀"
color = "#cc5500"
type = "open_url"
url = "https://www.rust-lang.org"

[[pages.tiles]]
id = "t-text"
label = "Snippet"
icon = "✍️"
color = "#5500cc"
type = "text"
content = "Hello from LAN Deck!"

[[pages.tiles]]
id = "t-widget"
label = "CPU"
icon = "svg:cpu"
color = "#008888"
type = "widget"
metric = "cpu_usage"
"##;

        let cfg = Config::from_toml_str(raw).expect("should parse valid config");
        assert_eq!(cfg.server.port, 9000);
        assert_eq!(cfg.effective_token(), "ABC123");
        assert_eq!(cfg.pages.len(), 1);
        assert_eq!(cfg.pages[0].tiles.len(), 6);
        assert!(cfg.find_tile("t-hotkey").is_some());
        assert!(cfg.find_tile("nonexistent").is_none());
    }

    #[test]
    fn rejects_duplicate_tile_ids() {
        let raw = r#"
[[pages]]
id = "p1"
name = "P1"

[[pages.tiles]]
id = "dup"
label = "A"
type = "hotkey"
keys = "Ctrl+C"

[[pages.tiles]]
id = "dup"
label = "B"
type = "hotkey"
keys = "Ctrl+V"
"#;
        let err = Config::from_toml_str(raw).expect_err("duplicate tile id must fail");
        assert!(err.to_string().contains("Zduplikowane tile.id"));
    }

    #[test]
    fn rejects_invalid_url_and_empty_grid() {
        let bad_url = r#"
[[pages]]
id = "p1"
name = "P1"

[[pages.tiles]]
id = "u1"
label = "Bad"
type = "open_url"
url = "javascript:alert(1)"
"#;
        assert!(Config::from_toml_str(bad_url).is_err());

        let bad_grid = r#"
[grid]
cols = 0
rows = 3

[[pages]]
id = "p1"
name = "P1"
tiles = []
"#;
        assert!(Config::from_toml_str(bad_grid).is_err());
    }

    #[test]
    fn load_or_create_creates_file_when_missing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("config.toml");

        let (cfg, created) = Config::load_or_create(&path).expect("create default config");
        assert!(created);
        assert!(path.exists());
        assert_eq!(cfg.effective_token().len(), 6);

        let (reloaded, created_again) = Config::load_or_create(&path).expect("reload config");
        assert!(!created_again);
        assert_eq!(cfg, reloaded);
    }
}
