//! System load for the mini widget: CPU, memory and primary-drive usage, sampled in the background.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use sysinfo::{Disk, Disks, System};
use tauri::{AppHandle, Emitter, Manager};

/// Frontend event carrying every new [`SystemMetrics`] sample.
pub const EVENT_METRICS: &str = "tokencat://metrics";
/// How often the system is sampled.
pub const INTERVAL: Duration = Duration::from_secs(2);

/// Whole-system load, each in percent (0–100).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct SystemMetrics {
    pub cpu_percent: u8,
    pub ram_percent: u8,
    /// Used share of the drive the operating system lives on.
    pub disk_percent: u8,
}

/// The latest sample, as managed app state.
#[derive(Default)]
pub struct Latest(Mutex<SystemMetrics>);

impl Latest {
    pub fn get(&self) -> SystemMetrics {
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn set(&self, metrics: SystemMetrics) {
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = metrics;
    }
}

/// `used / total` as a rounded percentage; `0` when the total is unknown.
pub fn percent(used: u64, total: u64) -> u8 {
    if total == 0 {
        return 0;
    }
    let ratio = used.min(total) as f64 / total as f64;
    (ratio * 100.0).round() as u8
}

/// Where the operating system lives: the system drive on Windows, `/` elsewhere.
fn primary_mount() -> PathBuf {
    if cfg!(windows) {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_owned());
        PathBuf::from(format!("{drive}\\"))
    } else {
        PathBuf::from("/")
    }
}

/// The disk mounted at `mount`, else the largest one.
fn primary_disk<'a>(disks: &'a [Disk], mount: &Path) -> Option<&'a Disk> {
    disks
        .iter()
        .find(|disk| disk.mount_point() == mount)
        .or_else(|| disks.iter().max_by_key(|disk| disk.total_space()))
}

/// Reads the system's load. CPU usage is measured between two calls, so the first sample reports `0`. A part
/// the platform refuses to report stays at `0`.
pub struct Sampler {
    system: Option<System>,
    disks: Option<Disks>,
    mount: PathBuf,
}

impl Sampler {
    pub fn new() -> Self {
        let mut system = System::new()
            .inspect_err(|err| tracing::warn!(%err, "CPU and memory usage are unavailable"))
            .ok();
        if let Some(system) = &mut system {
            system.refresh_cpu_usage();
        }
        let disks = Disks::new_with_refreshed_list()
            .inspect_err(|err| tracing::warn!(%err, "disk usage is unavailable"))
            .ok();
        Self {
            system,
            disks,
            mount: primary_mount(),
        }
    }

    pub fn sample(&mut self) -> SystemMetrics {
        let mut metrics = SystemMetrics::default();
        if let Some(system) = &mut self.system {
            system.refresh_cpu_usage();
            system.refresh_memory();
            metrics.cpu_percent = system.global_cpu_usage().clamp(0.0, 100.0).round() as u8;
            metrics.ram_percent = percent(system.used_memory(), system.total_memory());
        }
        if let Some(disks) = &mut self.disks {
            disks.refresh(false);
            if let Some(disk) = primary_disk(disks, &self.mount) {
                let total = disk.total_space();
                metrics.disk_percent = percent(total.saturating_sub(disk.available_space()), total);
            }
        }
        metrics
    }
}

/// Samples the system every [`INTERVAL`] on its own thread for as long as the app runs, keeping the latest
/// sample in [`Latest`] and sending each to the frontend.
pub fn spawn(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("tokencat-metrics".to_owned())
        .spawn(move || {
            let mut sampler = Sampler::new();
            // The first CPU reading needs a short baseline.
            std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
            loop {
                let metrics = sampler.sample();
                app.state::<Latest>().set(metrics);
                let _ = app.emit(EVENT_METRICS, metrics);
                std::thread::sleep(INTERVAL);
            }
        });
    if let Err(err) = spawned {
        tracing::warn!(%err, "cannot start the system metrics sampler");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_rounds_and_stays_in_range() {
        assert_eq!(percent(0, 0), 0);
        assert_eq!(percent(1, 3), 33);
        assert_eq!(percent(2, 3), 67);
        assert_eq!(percent(910, 1000), 91);
        assert_eq!(percent(5, 4), 100);
    }

    #[test]
    fn a_sample_reads_real_memory_and_disk() {
        let metrics = Sampler::new().sample();
        assert!(metrics.cpu_percent <= 100);
        assert!((1..=100).contains(&metrics.ram_percent));
        assert!(metrics.disk_percent <= 100);
    }
}
