//! System-wide counters only. No process scans or disk enumeration on the UI thread.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use sysinfo::{DiskRefreshKind, Disks, System};

#[derive(Clone, Copy, Default, Serialize)]
pub(crate) struct Metrics {
    cpu_percent: u8,
    ram_percent: u8,
    disk_percent: u8,
}

pub(crate) struct Sampler {
    latest: Arc<Mutex<Metrics>>,
    stop: mpsc::Sender<()>,
    worker: thread::JoinHandle<()>,
}

impl Sampler {
    pub(crate) fn start() -> std::io::Result<Self> {
        let latest = Arc::new(Mutex::new(Metrics::default()));
        let output = latest.clone();
        let (stop, rx) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("tokencat-metrics".into())
            .spawn(move || {
                let mut system = System::new().ok();
                let storage = DiskRefreshKind::nothing().with_storage();
                let volume = system_volume();
                let mut disks = Disks::new_with_refreshed_list_specifics(storage).ok();
                let mut disk = disks
                    .as_mut()
                    .and_then(|disks| disks.iter_mut().find(|d| d.mount_point() == volume));
                loop {
                    // CPU usage is a delta. The first refresh establishes the baseline.
                    let mut sample = Metrics::default();
                    if let Some(system) = &mut system {
                        system.refresh_cpu_usage();
                        system.refresh_memory();
                        sample.cpu_percent =
                            system.global_cpu_usage().clamp(0., 100.).round() as u8;
                        sample.ram_percent = percent(system.used_memory(), system.total_memory());
                    }
                    if let Some(d) = &mut disk {
                        let _ = d.refresh_specifics(storage);
                        sample.disk_percent = percent(
                            d.total_space().saturating_sub(d.available_space()),
                            d.total_space(),
                        );
                    }
                    *output.lock().unwrap_or_else(|e| e.into_inner()) = sample;
                    if !matches!(
                        rx.recv_timeout(Duration::from_secs(1)),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
            })?;
        Ok(Self {
            latest,
            stop,
            worker,
        })
    }

    pub(crate) fn read(&self) -> Metrics {
        *self.latest.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn stop(self) {
        let _ = self.stop.send(());
        let _ = self.worker.join();
    }
}

fn percent(used: u64, total: u64) -> u8 {
    if total == 0 {
        return 0;
    }
    (100.0 * used.min(total) as f64 / total as f64).round() as u8
}

fn system_volume() -> PathBuf {
    if cfg!(windows) {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        PathBuf::from(format!(r"{drive}\"))
    } else {
        PathBuf::from("/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_are_rounded_and_bounded() {
        assert_eq!(percent(1, 0), 0);
        assert_eq!(percent(2, 3), 67);
        assert_eq!(percent(u64::MAX, 1), 100);
        assert_eq!(percent(u64::MAX / 2, u64::MAX), 50);
    }
}
