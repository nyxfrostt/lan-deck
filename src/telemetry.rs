use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};
use tokio::sync::{RwLock, broadcast};
use tracing::{debug, error};

const TELEMETRY_INTERVAL: Duration = Duration::from_millis(1500);
const BYTES_PER_GIB: f64 = 1024.0 * 1024.0 * 1024.0;

#[derive(Debug, Clone, Serialize)]
pub struct TelemetrySnapshot {
    pub cpu_percent: f32,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub ram_percent: f32,
    pub timestamp_ms: u64,
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            cpu_percent: 0.0,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            ram_percent: 0.0,
            timestamp_ms: current_timestamp_ms(),
        }
    }
}

/// Spawns a background Tokio task that samples CPU & RAM every 1.5s via `sysinfo`
/// and broadcasts updates to all connected WebSocket clients.
pub fn spawn_telemetry_task(
    tx: broadcast::Sender<TelemetrySnapshot>,
    latest: Arc<RwLock<TelemetrySnapshot>>,
) {
    tokio::spawn(async move {
        let refresh = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing().with_usage())
            .with_memory(MemoryRefreshKind::nothing().with_ram());
        let mut sys = match System::new_with_specifics(refresh) {
            Ok(sys) => sys,
            Err(err) => {
                error!(error = %err, "Nie udało się zainicjalizować sysinfo — telemetria wyłączona");
                return;
            }
        };

        // Initial CPU reading requires a short warm-up before the first real delta.
        sys.refresh_cpu_usage();
        sys.refresh_memory();

        let mut ticker = tokio::time::interval(TELEMETRY_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            ticker.tick().await;
            sys.refresh_cpu_usage();
            sys.refresh_memory();

            let cpu_percent = (sys.global_cpu_usage() * 10.0).round() / 10.0;
            let total_bytes = sys.total_memory();
            let used_bytes = sys.used_memory();

            let ram_total_gb = ((total_bytes as f64 / BYTES_PER_GIB) * 10.0).round() / 10.0;
            let ram_used_gb = ((used_bytes as f64 / BYTES_PER_GIB) * 10.0).round() / 10.0;
            let ram_percent = if total_bytes > 0 {
                (((used_bytes as f64 / total_bytes as f64) * 1000.0).round() / 10.0) as f32
            } else {
                0.0
            };

            let snapshot = TelemetrySnapshot {
                cpu_percent,
                ram_used_gb,
                ram_total_gb,
                ram_percent,
                timestamp_ms: current_timestamp_ms(),
            };

            {
                let mut guard = latest.write().await;
                *guard = snapshot.clone();
            }

            if tx.receiver_count() > 0 {
                let _ = tx.send(snapshot);
            } else {
                debug!("Brak podłączonych klientów WS — pominięto rozgłaszanie telemetrii");
            }
        }
    });
}

fn current_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
