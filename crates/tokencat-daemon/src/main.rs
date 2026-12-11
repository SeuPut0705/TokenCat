//! `tokencatd`: the TokenCat v2 central hub as a standalone process.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use tokencat_core::{APP_VERSION, HubConfig};
use tokencat_daemon::{
    CentralRuntime, ConfigSource, DaemonError, RuntimeOptions, default_config_path,
    load_or_init_config, run_self_test,
};
use tokencat_updater::apply::WAIT_FOR_EXIT;
use tokencat_updater::{Platform, UpdateLaunch, cleanup_after_update};

const USAGE: &str = "\
Usage: tokencatd <MODE> [--config <path>]

Modes:
  --daemon         Run the central hub (ingest server + collectors) until Ctrl+C / SIGTERM
  --snapshot       Print the current hub snapshot as JSON and exit
                   (from the running hub, else from a short in-process run)
  --self-test      Run the isolated end-to-end self-test and exit (0 = PASS)
  --version        Print the version and exit
  --help           Print this help

Options:
  --config <path>  Use this v2 config file instead of the standard location
  --settle-ms <n>  --snapshot without a running hub: collect for n ms first (default 3000)

Logging goes to stderr; set TOKENCAT_LOG=error|warn|info|debug|trace.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Daemon,
    Snapshot,
    SelfTest,
    Version,
    Help,
}

#[derive(Debug)]
struct Cli {
    mode: Option<Mode>,
    config: Option<PathBuf>,
    settle: Duration,
}

fn parse_cli(args: &[String]) -> Result<Cli, String> {
    let mut cli = Cli {
        mode: None,
        config: None,
        settle: Duration::from_millis(3000),
    };
    let set_mode = |cli: &mut Cli, mode| match cli.mode {
        Some(previous) if previous != mode => Err("only one mode may be given".to_owned()),
        _ => {
            cli.mode = Some(mode);
            Ok(())
        }
    };
    let mut iter = args.iter().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--daemon" => set_mode(&mut cli, Mode::Daemon)?,
            "--snapshot" => set_mode(&mut cli, Mode::Snapshot)?,
            "--self-test" => set_mode(&mut cli, Mode::SelfTest)?,
            "--version" | "-V" => set_mode(&mut cli, Mode::Version)?,
            "--help" | "-h" => set_mode(&mut cli, Mode::Help)?,
            "--config" => {
                let path = iter.next().ok_or("--config needs a path")?;
                cli.config = Some(PathBuf::from(path));
            }
            "--settle-ms" => {
                let ms = iter
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or("--settle-ms needs a number")?;
                cli.settle = Duration::from_millis(ms);
            }
            // Written by updaters on relaunch; handled by `UpdateLaunch::parse`.
            "--after-update" | "--updated-from" => {
                iter.next();
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    Ok(cli)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let cli = match parse_cli(&args) {
        Ok(cli) => cli,
        Err(err) => {
            eprintln!("tokencatd: {err}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let launch = UpdateLaunch::parse(&args);
    // A relaunch after an update starts the hub even without an explicit mode.
    let mode = match (cli.mode, &launch) {
        (Some(mode), _) => mode,
        (None, Some(_)) => Mode::Daemon,
        (None, None) => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match mode {
        Mode::Version => {
            println!("tokencat-daemon {APP_VERSION}");
            return ExitCode::SUCCESS;
        }
        Mode::Help => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    init_logging(if mode == Mode::Daemon {
        tracing::Level::INFO
    } else {
        tracing::Level::WARN
    });
    if let Some(launch) = launch {
        if let Err(err) = launch.wait_for_previous_process() {
            eprintln!("tokencatd: update relaunch failed: {err}");
            return ExitCode::FAILURE;
        }
        spawn_update_cleanup(launch);
    }

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("tokencatd")
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            eprintln!("tokencatd: cannot start the async runtime: {err}");
            return ExitCode::FAILURE;
        }
    };
    let result = runtime.block_on(async {
        match mode {
            Mode::Daemon => daemon(&cli).await,
            Mode::Snapshot => snapshot(&cli).await,
            Mode::SelfTest => self_test().await,
            Mode::Version | Mode::Help => Ok(()),
        }
    });
    // Do not let a stuck blocking task (DNS, wsl.exe) hold the process open.
    runtime.shutdown_timeout(Duration::from_secs(2));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("tokencatd: {err}");
            ExitCode::FAILURE
        }
    }
}

fn init_logging(default: tracing::Level) {
    let level = std::env::var("TOKENCAT_LOG")
        .ok()
        .and_then(|v| v.trim().parse::<tracing::Level>().ok())
        .unwrap_or(default);
    let _ = tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(std::io::stderr)
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stderr()))
        .with_target(false)
        .try_init();
}

/// Removes leftovers of the update that started us (`TokenCat.exe.old`, staging folder) in the background.
fn spawn_update_cleanup(launch: UpdateLaunch) {
    tracing::info!(?launch, "started by an updater");
    let Some(platform) = Platform::current() else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    // The install item is the `.app` bundle on macOS, the executable elsewhere.
    let target = match platform {
        Platform::MacOs => exe
            .ancestors()
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .map(PathBuf::from)
            .unwrap_or(exe),
        Platform::Windows => exe,
    };
    let _ = std::thread::Builder::new()
        .name("update-cleanup".into())
        .spawn(move || {
            let report = cleanup_after_update(&target, platform, WAIT_FOR_EXIT);
            tracing::info!(removed = ?report.removed, remaining = ?report.remaining, "update cleanup");
        });
}

fn config_source(cli: &Cli) -> ConfigSource {
    cli.config
        .clone()
        .map_or(ConfigSource::Standard, ConfigSource::File)
}

async fn daemon(cli: &Cli) -> Result<(), DaemonError> {
    let handle = CentralRuntime::start(RuntimeOptions {
        config: config_source(cli),
        ..RuntimeOptions::default()
    })
    .await?;
    eprintln!(
        "tokencat-daemon {APP_VERSION}: hub on http://{} (config {}), collectors: {}. Ctrl+C to stop.",
        handle
            .ingest_addr()
            .map_or_else(|| "-".to_owned(), |a| a.to_string()),
        handle
            .config_path()
            .map_or_else(|| "-".to_owned(), |p| p.display().to_string()),
        handle.collector_names().join(", ")
    );
    wait_for_stop_signal().await;
    eprintln!("tokencat-daemon: stopping…");
    let report = handle.shutdown().await;
    if !report.is_clean() {
        eprintln!("tokencat-daemon: unclean shutdown: {report:?}");
    }
    Ok(())
}

async fn wait_for_stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_close, ctrl_shutdown};
        match (ctrl_close(), ctrl_shutdown()) {
            (Ok(mut close), Ok(mut shutdown)) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = close.recv() => {}
                    _ = shutdown.recv() => {}
                }
            }
            _ => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// Prints the running hub's snapshot; without one, runs the collectors for `--settle-ms` and prints theirs.
async fn snapshot(cli: &Cli) -> Result<(), DaemonError> {
    let config = match &cli.config {
        Some(path) => load_or_init_config(path, &tokencat_updater::legacy_settings_paths())?.config,
        None => match default_config_path() {
            Some(path) => {
                load_or_init_config(&path, &tokencat_updater::legacy_settings_paths())?.config
            }
            None => HubConfig::default(),
        },
    };
    if let Some(json) = tokencat_daemon::fetch_live_snapshot(&config).await {
        println!("{json}");
        return Ok(());
    }
    tracing::info!("no running hub; collecting in-process");
    let handle = CentralRuntime::start(RuntimeOptions {
        config: ConfigSource::InMemory(config),
        ..RuntimeOptions::default()
    })
    .await?;
    tokio::time::sleep(cli.settle).await;
    let snapshot = handle.snapshot();
    handle.shutdown().await;
    let json = serde_json::to_string_pretty(&snapshot).map_err(std::io::Error::other)?;
    println!("{json}");
    Ok(())
}

async fn self_test() -> Result<(), DaemonError> {
    println!("tokencat-daemon {APP_VERSION} self-test");
    let report = run_self_test().await?;
    for check in &report.checks {
        println!("  PASS  {check}");
    }
    println!(
        "PASS: {} checks in {:.2}s (ingest was {})",
        report.checks.len(),
        report.elapsed.as_secs_f64(),
        report.ingest_addr
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        std::iter::once("tokencatd")
            .chain(list.iter().copied())
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn parses_modes_options_and_updater_arguments() {
        let cli = parse_cli(&args(&["--daemon", "--config", "c.json"])).unwrap();
        assert_eq!(cli.mode, Some(Mode::Daemon));
        assert_eq!(cli.config, Some(PathBuf::from("c.json")));
        let cli = parse_cli(&args(&["--updated-from", "0.25.0"])).unwrap();
        assert_eq!(cli.mode, None);
        assert!(UpdateLaunch::parse(args(&["--updated-from", "0.25.0"])).is_some());
        let cli = parse_cli(&args(&["--snapshot", "--settle-ms", "10"])).unwrap();
        assert_eq!(cli.settle, Duration::from_millis(10));
        assert!(parse_cli(&args(&["--daemon", "--self-test"])).is_err());
        assert!(parse_cli(&args(&["--bogus"])).is_err());
        assert!(parse_cli(&args(&["--config"])).is_err());
    }
}
