//! Native paths and process lifetime belong here. Release selection, digest
//! verification, staging, rollback and relaunch belong to tokencat-updater.

use std::path::Path;
use std::sync::Mutex;

use tokencat_updater::apply::{WAIT_FOR_EXIT, default_staging_dir};
use tokencat_updater::release::WINDOWS_EXE;
use tokencat_updater::{
    ApplyMode, ApplyPlan, ApplyRequest, GithubUpdateClient, Platform, UpdateLaunch, Version,
};

use crate::Result;

// A second swap or cleanup could remove the first helper's staged files.
// After successful execution the host must exit, so keep the reservation.
static UPDATE_LAUNCHED: Mutex<bool> = Mutex::new(false);

fn install_item(path: &Path, platform: Platform) -> Result<&Path> {
    if !path.is_absolute() {
        return Err("expected an absolute installation path".into());
    }
    match platform {
        Platform::MacOs => path
            .ancestors()
            .find(|p| p.extension().is_some_and(|s| s == "app"))
            .ok_or_else(|| "expected a .app bundle or its executable".into()),
        Platform::Windows => {
            if !path
                .file_name()
                .is_some_and(|s| s.eq_ignore_ascii_case(WINDOWS_EXE))
            {
                return Err("expected TokenCat.exe".into());
            }
            Ok(path)
        }
    }
}

pub(crate) fn apply(path: &str, version: &str) -> Result<()> {
    let current = Version::parse(version)
        .ok_or("invalid current version")?
        .to_string();
    let client =
        GithubUpdateClient::for_current_platform(&current).ok_or("unsupported platform")?;
    let platform = client.config().platform;
    let target = install_item(Path::new(path), platform)?;
    if !target.exists() {
        return Err("installation not found".into());
    }
    let mut launched = UPDATE_LAUNCHED
        .try_lock()
        .map_err(|_| "update in progress")?;
    if *launched {
        return Err("update already launched".into());
    }
    tokencat_updater::check_installable(target, platform)?;
    install(&client, target, current, ApplyMode::Execute)?;
    *launched = true;
    Ok(())
}

pub(super) fn install(
    client: &GithubUpdateClient,
    target: &Path,
    current: String,
    mode: ApplyMode,
) -> Result<ApplyPlan> {
    let platform = client.config().platform;
    // Only use release metadata freshly obtained by the updater. Never trust
    // a URL or digest from the UI or the ingestable hub snapshot.
    let info = client.check_blocking(&current)?;
    if !info.update_available {
        return Err("no newer release for this platform".into());
    }
    let new_version = info
        .latest_version
        .clone()
        .ok_or("missing release version")?;
    // Production GithubUpdateClient rejects missing or mismatched SHA-256
    // before publishing the archive, including for legacy macOS assets.
    let archive = client.download_blocking(&info, &default_staging_dir(target, platform))?;
    let request = ApplyRequest {
        platform,
        archive,
        target: target.to_owned(),
        current_version: current,
        new_version,
        pid: std::process::id(),
        staging_dir: None,
    };
    Ok(tokencat_updater::apply_update(&request, mode)?)
}

pub(crate) fn startup(args: &[&str], path: Option<&str>) -> Result<()> {
    let Some(launch) = UpdateLaunch::parse(args) else {
        return Ok(());
    };
    // The old process can still own the listener, even without a usable target path.
    launch.wait_for_previous_process()?;
    if let (Some(platform), Some(path)) = (Platform::current(), path) {
        let target = install_item(Path::new(path), platform)?;
        let launched = UPDATE_LAUNCHED.lock().unwrap_or_else(|e| e.into_inner());
        if !*launched && target.exists() {
            tokencat_updater::cleanup_after_update(target, platform, WAIT_FOR_EXIT);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_native_bundle_and_executable_paths() {
        let base = std::env::current_dir().unwrap();
        let app = base.join("TokenCat.app");
        assert_eq!(install_item(&app, Platform::MacOs).unwrap(), app);
        assert_eq!(
            install_item(&app.join("Contents/MacOS/TokenCat"), Platform::MacOs).unwrap(),
            app
        );
        let exe = base.join("TokenCat.exe");
        assert_eq!(install_item(&exe, Platform::Windows).unwrap(), exe);
        assert!(install_item(&app, Platform::Windows).is_err());
        assert!(install_item(&exe, Platform::MacOs).is_err());
        assert!(install_item(Path::new("TokenCat.exe"), Platform::Windows).is_err());
    }
}
