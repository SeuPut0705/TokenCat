use tokencat_core::{APP_VERSION, HubConfig};

fn main() {
    let config = HubConfig::default();
    let hub = tokencat_daemon::build_hub(config.clone());
    let snapshot = hub.snapshot();
    println!(
        "tokencat-daemon {APP_VERSION} (stub) bind={} sessions={}",
        config.bind_addr,
        snapshot.sessions.len()
    );
}
