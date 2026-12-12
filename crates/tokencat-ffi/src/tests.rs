//! Call the ABI like a synchronous native host. No real config or release servers.

use std::ffi::{CStr, CString, c_char, c_void};
use std::fs;
use std::net::TcpListener;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use tokencat_core::{
    APP_VERSION, HubConfig, HubSnapshot, IngestEvent, Language, ProviderKind,
    SNAPSHOT_MIN_INTERVAL, SNAPSHOT_SCHEMA_VERSION, SessionUpsert, SourceKind, UpdateInfo,
};
use tokencat_daemon::{CollectorSet, ConfigSource, RuntimeOptions, UpdateSource};
use tokencat_updater::{ClientConfig, GithubUpdateClient, Platform};

use crate::TokenCatHandle;
use crate::ffi::*;

const TIMEOUT: Duration = Duration::from_secs(5);

struct Service(*mut TokenCatHandle);

impl Service {
    fn isolated(source: ConfigSource, update_source: UpdateSource) -> Self {
        let service = TokenCatHandle::start(RuntimeOptions {
            config: source,
            legacy_settings_paths: Some(Vec::new()),
            collectors: CollectorSet::NONE,
            update_source,
            probe_wsl: false,
            ..RuntimeOptions::default()
        })
        .unwrap();
        Self(Box::into_raw(Box::new(service)))
    }

    fn offline() -> Self {
        Self::isolated(
            ConfigSource::InMemory(HubConfig::default()),
            UpdateSource::Disabled,
        )
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        // SAFETY: Service owns exactly one handle, drained even on test failure.
        unsafe { tokencat_shutdown(self.0) }
    }
}

unsafe fn take(ptr: *mut c_char) -> String {
    assert!(!ptr.is_null());
    // SAFETY: All callers transfer one freshly returned library allocation.
    unsafe {
        let bytes = CStr::from_ptr(ptr).to_bytes().to_owned();
        tokencat_string_free(ptr);
        String::from_utf8(bytes).unwrap()
    }
}

#[test]
fn null_pointers_and_static_version() {
    // SAFETY: Each pointer is null, static or a valid local output slot.
    unsafe {
        tokencat_string_free(null_mut());
        tokencat_shutdown(null_mut());
        tokencat_set_snapshot_callback(null_mut(), None, null_mut());
        assert!(tokencat_snapshot_json(null()).is_null());
        assert!(tokencat_config_json(null()).is_null());
        assert!(tokencat_metrics_json(null()).is_null());
        assert!(tokencat_check_update_json(null(), null_mut()).is_null());
        assert_ne!(tokencat_save_config_json(null_mut(), null(), null_mut()), 0);
        let mut err = null_mut();
        assert_ne!(tokencat_apply_update(null(), null(), null(), &mut err), 0);
        assert!(take(err).contains("handle"));
        tokencat_handle_startup_args(1, null(), null());
        tokencat_handle_startup_args(-1, null(), null());
        tokencat_handle_startup_args(1, [null()].as_ptr(), null());
        let version = tokencat_version();
        assert_eq!(version, tokencat_version());
        assert_eq!(CStr::from_ptr(version).to_str().unwrap(), APP_VERSION);
    }
}

#[test]
fn standard_start_stop_and_start_error() {
    // Redirect only the child process's standard directories, never the
    // environment of parallel tests. Use the real exported start both times.
    const CHILD: &str = "TOKENCAT_FFI_TEST_ROOT";
    let Some(root) = std::env::var_os(CHILD) else {
        let home = tempfile::tempdir().unwrap();
        let mut command = Command::new(std::env::current_exe().unwrap());
        for key in [
            CHILD,
            "HOME",
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "XDG_CONFIG_HOME",
        ] {
            command.env(key, home.path());
        }
        let output = command
            .args([
                "--exact",
                "tests::standard_start_stop_and_start_error",
                "--nocapture",
            ])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
        return;
    };
    let path = tokencat_daemon::default_config_path().unwrap();
    assert!(path.starts_with(root));
    let config = HubConfig {
        bind_addr: "127.0.0.1:0".into(),
        auto_check_updates: false,
        enable_momo: false,
        enable_os_detector: false,
        ..HubConfig::default()
    };
    tokencat_daemon::save_config(&path, &config).unwrap();
    // SAFETY: The service owns the handle until all payloads have been copied.
    unsafe {
        let mut err = null_mut();
        let service = Service(tokencat_start(&mut err));
        assert!(err.is_null(), "{}", take(err));
        assert!(!service.0.is_null());
        let addr = (*service.0).daemon.ingest_addr().unwrap();
        let snapshot: HubSnapshot =
            serde_json::from_str(&take(tokencat_snapshot_json(service.0))).unwrap();
        assert_eq!(snapshot.app_version, APP_VERSION);
        assert_eq!(snapshot.schema_version, SNAPSHOT_SCHEMA_VERSION);
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let metrics: serde_json::Value =
                serde_json::from_str(&take(tokencat_metrics_json(service.0))).unwrap();
            assert_eq!(metrics.as_object().unwrap().len(), 3);
            for key in ["cpu_percent", "ram_percent", "disk_percent"] {
                assert!(metrics[key].as_u64().unwrap() <= 100);
            }
            if metrics["ram_percent"] != 0 {
                break;
            }
            assert!(Instant::now() < deadline, "no metrics sample: {metrics}");
            thread::sleep(Duration::from_millis(20));
        }
        drop(service);
        let _port = TcpListener::bind(addr).expect("ingest port released");
        fs::write(&path, b"invalid").unwrap();
        assert!(tokencat_start(&mut err).is_null());
        assert!(!take(err).is_empty());
        assert_eq!(fs::read(&path).unwrap(), b"invalid");
    }
}

#[test]
fn save_validates_persists_and_keeps_the_last_good_config() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let service = Service::isolated(ConfigSource::File(path.clone()), UpdateSource::Disabled);
    // SAFETY: All borrowed C strings and the output slot outlive each call.
    unsafe {
        let mut config: HubConfig =
            serde_json::from_str(&take(tokencat_config_json(service.0))).unwrap();
        config.language = Language::En;
        config
            .env_overrides
            .insert("CODEX_HOME".into(), "테스트 경로".into());
        let valid = crate::json(&config).unwrap();
        let mut err = std::ptr::dangling_mut();
        assert_eq!(
            tokencat_save_config_json(service.0, valid.as_ptr(), &mut err),
            0
        );
        assert!(err.is_null());
        let bad_utf8 = [0xff_u8, 0];
        for bad in [
            null(),
            c"oops".as_ptr(),
            c"[]".as_ptr(),
            c"{\"bind_addr\":\"0.0.0.0:42\"}".as_ptr(),
            c"{\"idle_timeout_secs\":0}".as_ptr(),
            bad_utf8.as_ptr().cast(),
        ] {
            assert_ne!(tokencat_save_config_json(service.0, bad, &mut err), 0);
            assert!(!take(err).is_empty());
        }
        let saved = take(tokencat_config_json(service.0));
        assert_eq!(serde_json::from_str::<HubConfig>(&saved).unwrap(), config);
        assert_eq!(
            tokencat_daemon::load_or_init_config(&path, &[])
                .unwrap()
                .config,
            config
        );
    }
}

type Event = (Instant, Vec<u8>);

unsafe extern "C" fn receive(payload: *const c_char, data: *mut c_void) {
    // SAFETY: The test keeps the sender alive until deregistration returns.
    // Copy during the callback. Never unwind or assert across the C ABI.
    unsafe {
        let sender = &*data.cast::<mpsc::Sender<Event>>();
        let _ = sender.send((
            Instant::now(),
            CStr::from_ptr(payload).to_bytes().to_owned(),
        ));
    }
}

#[test]
fn callbacks_coalesce_changes_and_stop_at_unregistration() {
    let (tx, rx) = mpsc::channel::<Event>();
    let service = Service::offline();
    // SAFETY: tx is stationary and outlives service, including during unwinding.
    unsafe {
        tokencat_set_snapshot_callback(
            service.0,
            Some(receive),
            std::ptr::from_ref(&tx).cast_mut().cast(),
        );
        let (initial, bytes) = rx.recv_timeout(TIMEOUT).unwrap();
        let first: HubSnapshot = serde_json::from_slice(&bytes).unwrap();
        let hub = (*service.0).daemon.hub();
        let emit = |id: &str| {
            hub.ingest(IngestEvent::SessionUpsert(SessionUpsert::new(
                SourceKind::Otlp,
                id,
                ProviderKind::Codex,
                first.generated_at,
            )));
        };
        emit("one");
        emit("two");
        let (after, bytes) = rx.recv_timeout(TIMEOUT).unwrap();
        let latest: HubSnapshot = serde_json::from_slice(&bytes).unwrap();
        assert!(after.duration_since(initial) >= SNAPSHOT_MIN_INTERVAL);
        assert_eq!(latest.sessions.len(), 2);
        assert_eq!(latest.sessions, hub.snapshot().sessions);
        tokencat_set_snapshot_callback(service.0, None, null_mut());
        emit("three");
        assert!(rx.recv_timeout(SNAPSHOT_MIN_INTERVAL * 2).is_err());
    }
}

unsafe extern "C" fn slow_callback(_: *const c_char, data: *mut c_void) {
    // SAFETY: The sender stays alive until shutdown returns.
    let tx = unsafe { &*data.cast::<mpsc::Sender<bool>>() };
    let _ = tx.send(false);
    thread::sleep(Duration::from_millis(100));
    let _ = tx.send(true);
}

#[test]
fn replacement_and_shutdown_wait_for_in_flight_callbacks() {
    let (tx, rx) = mpsc::channel::<bool>();
    let service = Service::offline();
    let context = std::ptr::from_ref(&tx).cast_mut().cast();
    // SAFETY: tx outlives both registrations and the shutdown barrier.
    unsafe {
        tokencat_set_snapshot_callback(service.0, Some(slow_callback), context);
        assert!(!rx.recv_timeout(TIMEOUT).unwrap());
        tokencat_set_snapshot_callback(service.0, Some(slow_callback), context);
        assert!(rx.try_recv().unwrap());
        assert!(!rx.recv_timeout(TIMEOUT).unwrap());
        drop(service);
        assert!(rx.try_recv().unwrap());
    }
}

fn local_release(asset: Option<(String, Vec<u8>)>) -> (GithubUpdateClient, thread::JoinHandle<()>) {
    use std::io::{BufRead, BufReader, Write};
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut config = ClientConfig::new(Platform::Windows);
    config.api_base = format!("http://{}", server.local_addr().unwrap());
    let assets: Vec<_> = asset
        .iter()
        .map(|(sha, bytes)| {
            serde_json::json!({
                "name": "TokenCat-Windows.zip",
                "size": bytes.len(),
                "digest": format!("sha256:{sha}"),
                "browser_download_url": format!("{}/download", config.api_base),
            })
        })
        .collect();
    let release = serde_json::json!({
        "tag_name": "v99.1.0", "html_url": "https://example.org", "assets": assets,
    });
    let client = GithubUpdateClient::new(config, APP_VERSION);
    let worker = thread::spawn(move || {
        let send = |body: &[u8]| {
            let (mut stream, _) = server.accept().unwrap();
            stream.set_read_timeout(Some(TIMEOUT)).unwrap();
            for line in BufReader::new(&stream).lines() {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(body).unwrap();
        };
        send(&serde_json::to_vec(&release).unwrap());
        if let Some((_, bytes)) = asset {
            send(&bytes);
        }
    });
    (client, worker)
}

#[test]
fn update_check_publishes_the_local_release_and_rejects_invalid_apply() {
    let (client, worker) = local_release(None);
    let service = Service::isolated(
        ConfigSource::InMemory(HubConfig::default()),
        UpdateSource::Custom(Arc::new(client)),
    );
    // SAFETY: All data lives for the call. Neither invalid input can start a download.
    unsafe {
        let mut err = null_mut();
        let raw = tokencat_check_update_json(service.0, &mut err);
        assert!(err.is_null(), "{}", take(err));
        let info: UpdateInfo = serde_json::from_str(&take(raw)).unwrap();
        assert_eq!(info.latest_version.as_deref(), Some("99.1.0"));
        let snap: HubSnapshot =
            serde_json::from_str(&take(tokencat_snapshot_json(service.0))).unwrap();
        assert_eq!(snap.update, Some(info));
        for (target, version) in [
            (null(), tokencat_version()),
            (c"bad".as_ptr(), c"invalid".as_ptr()),
        ] {
            assert_ne!(
                tokencat_apply_update(service.0, target, version, &mut err),
                0
            );
            assert!(!take(err).is_empty());
        }
    }
    worker.join().unwrap();
}

#[test]
fn download_verifies_sha256_before_staging_and_leaves_the_target_intact() {
    use std::io::Write;
    use tokencat_core::UpdateError;
    use tokencat_updater::{ApplyMode, sha256_file};
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("TokenCat.exe");
    fs::write(&target, b"old").unwrap();
    let file = dir.path().join("release.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&file).unwrap());
    zip.start_file("TokenCat.exe", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"MZ test fixture").unwrap();
    drop(zip.finish().unwrap());
    let stage = |sha| {
        let (client, worker) = local_release(Some((sha, fs::read(&file).unwrap())));
        let result =
            crate::updates::install(&client, &target, APP_VERSION.into(), ApplyMode::StageOnly);
        (result, worker)
    };
    // Verify the download was reached before joining a two-request server.
    let (bad, worker) = stage("0".repeat(64));
    let err = bad.unwrap_err();
    assert!(matches!(
        err.downcast_ref::<UpdateError>(),
        Some(UpdateError::ChecksumMismatch { .. })
    ));
    worker.join().unwrap();
    assert!(!dir.path().join("TokenCat.update/extracted").exists());
    let (good, worker) = stage(sha256_file(&file).unwrap());
    let plan = good.unwrap();
    worker.join().unwrap();
    assert_eq!(fs::read(plan.staged_item).unwrap(), b"MZ test fixture");
    assert!(plan.script.unwrap().is_file());
    assert_eq!(fs::read(target).unwrap(), b"old");
}

#[test]
fn startup_waits_for_the_previous_process() {
    const CHILD: &str = "TOKENCAT_FFI_PREVIOUS_INSTANCE";
    if std::env::var_os(CHILD).is_some() {
        thread::sleep(Duration::from_millis(400));
        return;
    }
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "tests::startup_waits_for_the_previous_process"])
        .env(CHILD, "1")
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = CString::new(child.id().to_string()).unwrap();
    let args = [c"--after-update".as_ptr(), pid.as_ptr()];
    // SAFETY: The PID string and argv live until this synchronous wait ends.
    unsafe { tokencat_handle_startup_args(2, args.as_ptr(), null()) };
    let status = child.try_wait().unwrap();
    assert!(child.wait().unwrap().success());
    assert!(
        status.is_some(),
        "returned before the previous process exited"
    );
}

#[test]
fn startup_cleanup_only_on_an_update_launch() {
    let Some(platform) = Platform::current() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join(platform.install_item());
    if platform == Platform::Windows {
        fs::write(&target, "current").unwrap();
    } else {
        fs::create_dir(&target).unwrap();
    }
    let staging = tokencat_updater::apply::default_staging_dir(&target, platform);
    fs::create_dir(&staging).unwrap();
    let path = CString::new(target.to_str().unwrap()).unwrap();
    let args = [
        c"app".as_ptr(),
        c"--updated-from".as_ptr(),
        c"1.0.0".as_ptr(),
    ];
    // SAFETY: The argv array and target are valid throughout both calls.
    unsafe {
        tokencat_handle_startup_args(1, args.as_ptr(), path.as_ptr());
        assert!(staging.exists());
        tokencat_handle_startup_args(3, args.as_ptr(), path.as_ptr());
    }
    assert!(!staging.exists());
    assert!(target.exists());
}

#[test]
fn self_test_returns_a_freeable_report() {
    let mut report = null_mut();
    // SAFETY: report is a writable output, consumed once.
    unsafe {
        let status = tokencat_run_self_test(&mut report);
        let text = take(report);
        assert_eq!(status, 0, "{text}");
        assert!(text.contains("PASS") && text.contains("FFI snapshot"));
    }
}
