mod actions;
mod config;
mod server;
mod telemetry;

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use qrcode::QrCode;
use qrcode::render::unicode;
use tokio::net::TcpListener;
use tokio::sync::{RwLock, broadcast};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

use crate::config::{Config, DEFAULT_CONFIG_PATH};
use crate::server::{AppState, build_router};
use crate::telemetry::{TelemetrySnapshot, spawn_telemetry_task};

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();

    let config_path = resolve_config_path();
    let (cfg, created) = Config::load_or_create(&config_path)
        .with_context(|| format!("Błąd ładowania konfiguracji z '{}'", config_path.display()))?;

    if created {
        info!(
            path = %config_path.display(),
            "Wygenerowano domyślny plik konfiguracji"
        );
    } else {
        info!(
            path = %config_path.display(),
            pages = cfg.pages.len(),
            "Wczytano konfigurację"
        );
    }

    let token = cfg.effective_token();
    let bind_addr = format!("{}:{}", cfg.server.host, cfg.server.port);
    let port = cfg.server.port;

    let (telemetry_tx, _) = broadcast::channel::<TelemetrySnapshot>(32);
    let (config_tx, _) = broadcast::channel(16);
    let latest_telemetry = Arc::new(RwLock::new(TelemetrySnapshot::default()));

    spawn_telemetry_task(telemetry_tx.clone(), latest_telemetry.clone());

    let state = AppState {
        config_path: config_path.clone(),
        config: Arc::new(RwLock::new(cfg)),
        token: Arc::new(RwLock::new(token.clone())),
        telemetry_tx,
        latest_telemetry,
        config_tx,
    };

    let router = build_router(state);
    let listener = TcpListener::bind(&bind_addr)
        .await
        .with_context(|| format!("Nie udało się uruchomić serwera na adresie {bind_addr}"))?;

    let display_ip = detect_lan_ip();
    let pair_url = format!("http://{display_ip}:{port}/?token={token}");
    print_startup_banner(&pair_url, &token, &bind_addr, &config_path);

    info!(addr = %bind_addr, "Serwer LAN Deck nasłuchuje");

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("Błąd podczas działania serwera HTTP")?;

    info!("Serwer LAN Deck zatrzymany poprawnie");
    Ok(())
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("lan_deck=info,warn"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .compact()
        .init();
}

fn resolve_config_path() -> PathBuf {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--config" || arg == "-c" {
            if let Some(path) = args.next() {
                return PathBuf::from(path);
            }
        }
    }
    if let Ok(env_path) = std::env::var("LAN_DECK_CONFIG") {
        if !env_path.trim().is_empty() {
            return PathBuf::from(env_path);
        }
    }

    let local_path = PathBuf::from(DEFAULT_CONFIG_PATH);
    if local_path.exists() {
        return local_path;
    }

    if is_system_installed_exe() {
        if let Some(user_cfg) = user_config_file_path() {
            return user_cfg;
        }
    }

    local_path
}

fn is_system_installed_exe() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let s = exe.to_string_lossy().to_ascii_lowercase();
    s.starts_with("/usr/")
        || s.starts_with("/opt/")
        || s.contains("\\program files\\")
        || s.contains("\\program files (x86)\\")
}

fn user_config_file_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("lan-deck").join("config.toml"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return Some(PathBuf::from(xdg).join("lan-deck").join("config.toml"));
            }
        }
        std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join(".config").join("lan-deck").join("config.toml"))
    }
}

fn detect_lan_ip() -> IpAddr {
    match local_ip_address::local_ip() {
        Ok(ip) => ip,
        Err(err) => {
            warn!(error = %err, "Nie udało się wykryć lokalnego IP LAN — używam 127.0.0.1");
            IpAddr::from([127, 0, 0, 1])
        }
    }
}

fn print_startup_banner(pair_url: &str, token: &str, bind_addr: &str, config_path: &std::path::Path) {
    println!();
    println!("========================================================");
    println!("  LAN Deck — Telefon jako własny Stream Deck");
    println!("========================================================");
    println!("  Nasłuchiwanie : http://{bind_addr}");
    println!("  URL parowania : {pair_url}");
    println!("  Token (PIN)   : {token}");
    println!("  Konfiguracja  : {}", config_path.display());
    println!("--------------------------------------------------------");
    println!("  Zeskanuj kod QR aparatem w telefonie (w tej samej sieci Wi-Fi):");
    println!();

    match QrCode::new(pair_url.as_bytes()) {
        Ok(code) => {
            let qr = code
                .render::<unicode::Dense1x2>()
                .dark_color(unicode::Dense1x2::Light)
                .light_color(unicode::Dense1x2::Dark)
                .quiet_zone(true)
                .build();
            println!("{qr}");
        }
        Err(err) => {
            warn!(error = %err, "Nie udało się wygenerować kodu QR");
        }
    }

    println!("========================================================");
    println!();
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(err) = tokio::signal::ctrl_c().await {
            warn!(error = %err, "Błąd nasłuchiwania sygnału Ctrl+C");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(err) => {
                warn!(error = %err, "Błąd rejestracji sygnału SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
