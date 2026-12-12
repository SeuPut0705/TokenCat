//! TokenCat for native hosts. See `include/tokencat.h` for the C contract.

use std::ffi::CString;
use std::sync::Mutex;

use tokencat_core::{HubConfig, SNAPSHOT_MIN_INTERVAL, SnapshotFeed};
use tokencat_daemon::{CentralRuntime, RuntimeHandle, RuntimeOptions};
use tokio::runtime::{Builder, Runtime};
use tokio::task::JoinHandle;

// All raw pointers, exports and the corresponding safety contracts live here.
#[allow(unsafe_code)]
mod ffi;
mod metrics;
mod updates;

#[cfg(test)]
#[allow(unsafe_code)]
mod tests;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn require_host_thread() -> Result<()> {
    // Never join a callback from itself or drop a runtime inside block_on.
    // Dropping the runtime during unwinding could otherwise panic a second time.
    if tokio::runtime::Handle::try_current().is_ok() {
        return Err("call TokenCat from a synchronous host thread".into());
    }
    Ok(())
}

fn runtime() -> Result<Runtime> {
    require_host_thread()?;
    Ok(Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("tokencat")
        .enable_all()
        .build()?)
}

fn json(value: &impl serde::Serialize) -> Result<CString> {
    Ok(CString::new(serde_json::to_vec(value)?)?)
}

/// Never passed by value. The only exclusive access is during shutdown,
/// after the last native call and the last in-flight callback have returned.
struct TokenCatHandle {
    daemon: RuntimeHandle,
    config: Mutex<HubConfig>,
    metrics: metrics::Sampler,
    subscription: Mutex<Option<JoinHandle<()>>>,
    runtime: Runtime,
}

impl TokenCatHandle {
    fn start(options: RuntimeOptions) -> Result<Self> {
        let runtime = runtime()?;
        let daemon = runtime.block_on(CentralRuntime::start(options))?;
        Ok(Self {
            config: Mutex::new(daemon.config()),
            daemon,
            metrics: metrics::Sampler::start()?,
            subscription: Mutex::new(None),
            runtime,
        })
    }

    fn save(&self, input: &str) -> Result<()> {
        // Serde also decodes positional arrays as structs. With defaults, an
        // empty array would silently reset every setting.
        if !input.trim_start().starts_with('{') {
            return Err("expected a HubConfig JSON object".into());
        }
        let config: HubConfig = serde_json::from_str(input)?;
        let path = self.daemon.config_path().ok_or("no config path")?;
        // save_config validates before its atomic rename. Serialize writers
        // across the rename and publication of the newly persisted settings.
        let mut saved = self.config.lock().unwrap_or_else(|e| e.into_inner());
        tokencat_daemon::save_config(path, &config)?;
        *saved = config;
        Ok(())
    }

    fn subscribe(&self, callback: Option<ffi::Callback>) {
        let mut slot = self.subscription.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(task) = slot.take() {
            // Cancellation alone does not wait for a running foreign call.
            // Joining is the lifetime barrier for its function and user_data.
            task.abort();
            let _ = self.runtime.block_on(task);
        }
        if let Some(callback) = callback {
            let hub = self.daemon.hub();
            *slot = Some(self.runtime.spawn(async move {
                let mut feed = SnapshotFeed::new(&hub, SNAPSHOT_MIN_INTERVAL);
                let mut next = Some(hub.snapshot());
                while let Some(snapshot) = next {
                    if let Ok(payload) = json(&snapshot) {
                        callback.deliver(&payload);
                        feed.mark_delivered();
                    }
                    next = feed.next().await;
                }
            }));
        }
    }

    fn shutdown(self) {
        self.metrics.stop();
        self.runtime.block_on(self.daemon.shutdown());
        // Runtime drop also joins outstanding blocking work before a host
        // can unload the DLL.
    }
}
