//! Safe extraction of a verified release zip and in-place replacement of the running app.
//!
//! The install layout is the v0.x contract, so a v2 app updates the same folders a v0.x updater does and a v0.x
//! app can update to v2:
//!
//! - **Windows.** Staging folder `TokenCat.update\` next to `TokenCat.exe` (one volume, so moves are renames).
//!   A detached PowerShell swap script waits for the running pid to exit, moves `TokenCat.exe` to
//!   `TokenCat.exe.old`, moves the new exe in (moving the old one back if that fails), starts
//!   `TokenCat.exe --updated-from <old version>` and deletes itself. v0.x apps instead rename the running exe
//!   themselves and start the new one with `--after-update <pid>`; [`UpdateLaunch::parse`] accepts both, and
//!   [`cleanup_after_update`] removes `TokenCat.exe.old` and `TokenCat.update\` either way.
//! - **macOS.** The bundle is swapped in-process (a running bundle may be renamed): `TokenCat.app` moves to the
//!   staging folder `.TokenCat.update/TokenCat.app.old`, the new bundle moves in, and a failure moves the old one
//!   back. A detached `sh` waits for the pid to exit and runs `open -n TokenCat.app --args --updated-from <old>`.
//!
//! [`ApplyMode::StageOnly`] does everything up to (not including) touching the installed app or spawning a process,
//! so the plan, the extracted payload and the swap script can be inspected safely.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tokencat_core::UpdateError;

use crate::release::{MACOS_BUNDLE, MACOS_BUNDLE_ID, Platform, WINDOWS_EXE};
use crate::version::Version;

/// Staging folder next to `TokenCat.exe`; the v0.x Windows updater uses and cleans the same name.
pub const WINDOWS_STAGING_DIR: &str = "TokenCat.update";
/// Staging folder next to `TokenCat.app` (hidden, so `/Applications` shows nothing extra).
pub const MACOS_STAGING_DIR: &str = ".TokenCat.update";
/// Suffix of the replaced exe or bundle until the new version cleans it up.
pub const BACKUP_SUFFIX: &str = ".old";
/// Argument the v2 swap passes to the new app: `--updated-from <old version>`.
pub const ARG_UPDATED_FROM: &str = "--updated-from";
/// Argument v0.x Windows updaters pass to the new app: `--after-update <old pid>`.
pub const ARG_AFTER_UPDATE: &str = "--after-update";
/// How long the swap waits for the old process before giving up without touching anything.
pub const WAIT_FOR_EXIT: Duration = Duration::from_secs(60);
/// Name of the Windows swap script inside the staging folder.
pub const WINDOWS_SWAP_SCRIPT: &str = "tokencat-swap.ps1";

/// Upper bound of what one archive may unpack to.
const MAX_UNPACKED_BYTES: u64 = 1 << 30;

fn invalid(reason: impl Into<String>) -> UpdateError {
    UpdateError::InvalidRelease(reason.into())
}

// ---------------------------------------------------------------------------------------------------------
// Extraction
// ---------------------------------------------------------------------------------------------------------

/// What [`extract_release_zip`] unpacked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedPayload {
    pub platform: Platform,
    /// The folder everything was unpacked into.
    pub root: PathBuf,
    /// `root/TokenCat.exe` or `root/TokenCat.app`.
    pub item: PathBuf,
}

/// Turns a zip entry name into a relative path that cannot leave the extraction folder: no absolute paths, drive
/// or UNC prefixes, backslashes, `..`/`.` components or NUL. `None` means the archive is rejected.
pub fn safe_entry_path(name: &str) -> Option<PathBuf> {
    let trimmed = name.strip_suffix('/').unwrap_or(name);
    if trimmed.is_empty() || trimmed.contains(['\\', '\0', ':']) || trimmed.starts_with('/') {
        return None;
    }
    let mut path = PathBuf::new();
    for part in trimmed.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return None;
        }
        path.push(part);
    }
    path.components()
        .all(|c| matches!(c, Component::Normal(_)))
        .then_some(path)
}

/// At this point the only files in the fresh destination reserve symlink names. Check each path component
/// on the destination filesystem, including components followed by `..` and aliases on case-insensitive disks.
fn validate_link_target(dest: &Path, entry: &Path, target: &str) -> Result<(), UpdateError> {
    let outside = || {
        invalid(format!(
            "symlink {} points outside TokenCat.app",
            entry.display()
        ))
    };
    if target.is_empty() || target.starts_with('/') || target.contains(['\\', '\0', ':']) {
        return Err(outside());
    }
    let mut resolved = entry.parent().ok_or_else(outside)?.to_owned();
    let bundle = Path::new(MACOS_BUNDLE);
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if !resolved.pop() || !resolved.starts_with(bundle) {
                    return Err(outside());
                }
            }
            other => {
                resolved.push(other);
                match fs::symlink_metadata(dest.join(&resolved)) {
                    Ok(meta) if !meta.is_dir() => {
                        return Err(invalid("symlink target traverses another symlink"));
                    }
                    Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err.into()),
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

struct Entry {
    index: usize,
    path: PathBuf,
    is_dir: bool,
    symlink: bool,
    mode: Option<u32>,
}

/// Unpacks a verified release zip into `dest` (which is replaced) after checking every entry name for path
/// traversal and the layout for `platform`:
///
/// - Windows: exactly `TokenCat.exe`, optionally with `LICENSE`, as flat entries (the v0.x rule).
/// - macOS: one `TokenCat.app` at the root with `Contents/Info.plist` and `Contents/MacOS/TokenCat`; `__MACOSX/`
///   and hidden root entries are skipped. Symlinks must stay inside the bundle and are only created on Unix.
pub fn extract_release_zip(
    archive: &Path,
    dest: &Path,
    platform: Platform,
) -> Result<ExtractedPayload, UpdateError> {
    let mut zip = zip::ZipArchive::new(File::open(archive)?)
        .map_err(|e| invalid(format!("unreadable zip: {e}")))?;

    // Pass 1: validate every name before anything is written.
    let mut entries = Vec::new();
    for index in 0..zip.len() {
        let file = zip
            .by_index_raw(index)
            .map_err(|e| invalid(format!("unreadable zip entry: {e}")))?;
        let name = file.name().to_owned();
        let path = safe_entry_path(&name)
            .filter(|_| file.enclosed_name().is_some())
            .ok_or_else(|| invalid(format!("unsafe path in archive: {name:?}")))?;
        let mode = file.unix_mode();
        entries.push(Entry {
            index,
            is_dir: file.is_dir(),
            symlink: mode.is_some_and(|m| m & 0o170000 == 0o120000),
            mode,
            path,
        });
    }
    let bundle = Path::new(MACOS_BUNDLE);
    match platform {
        Platform::Windows => {
            let mut names: Vec<_> = entries
                .iter()
                .map(|e| (e.path.to_string_lossy().into_owned(), e.is_dir || e.symlink))
                .collect();
            names.sort();
            let flat = |list: &[&str]| {
                names.len() == list.len()
                    && names
                        .iter()
                        .zip(list)
                        .all(|((n, special), l)| n == l && !special)
            };
            if !(flat(&[WINDOWS_EXE]) || flat(&["LICENSE", WINDOWS_EXE])) {
                return Err(invalid(
                    "the archive must hold only TokenCat.exe and LICENSE as flat entries",
                ));
            }
        }
        Platform::MacOs => {
            entries.retain(|e| {
                let first = e.path.iter().next().and_then(|s| s.to_str()).unwrap_or("");
                first != "__MACOSX" && !first.starts_with('.')
            });
            if entries.is_empty() || !entries.iter().all(|e| e.path.starts_with(bundle)) {
                return Err(invalid("the archive must hold only TokenCat.app"));
            }
            for required in ["Contents/Info.plist", "Contents/MacOS/TokenCat"] {
                let wanted = bundle.join(required);
                if !entries
                    .iter()
                    .any(|e| e.path == wanted && !e.is_dir && !e.symlink)
                {
                    return Err(invalid(format!("TokenCat.app has no {required}")));
                }
            }
        }
    }

    match fs::symlink_metadata(dest) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(invalid("extraction root is a symlink"));
        }
        Ok(_) => fs::remove_dir_all(dest)?,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    fs::create_dir_all(dest)?;
    // Reserve link sites with ordinary files. mkdir/create_new then reject any entry beneath or on
    // a link, regardless of archive order or the filesystem's spelling of its name.
    let mut links = Vec::new();
    for entry in entries.iter().filter(|entry| entry.symlink) {
        let out = dest.join(&entry.path);
        fs::create_dir_all(out.parent().expect("entry has a parent"))?;
        File::create_new(&out)?;
        links.push((entry, String::new()));
    }
    let mut budget = MAX_UNPACKED_BYTES;
    for (entry, target) in &mut links {
        let file = zip
            .by_index(entry.index)
            .map_err(|e| invalid(format!("unreadable zip entry: {e}")))?;
        file.take(4097)
            .read_to_string(target)
            .map_err(|e| invalid(format!("unreadable symlink: {e}")))?;
        if target.len() > 4096 {
            return Err(invalid("symlink target exceeds 4096 bytes"));
        }
        budget = budget
            .checked_sub(target.len() as u64)
            .ok_or_else(|| invalid("the archive unpacks to more than 1 GiB"))?;
        validate_link_target(dest, &entry.path, target)?;
    }

    for entry in entries.iter().filter(|entry| !entry.symlink) {
        let out = dest.join(&entry.path);
        if entry.is_dir {
            fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = zip
            .by_index(entry.index)
            .map_err(|e| invalid(format!("unreadable zip entry: {e}")))?;
        let mut writer = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&out)?;
        let written = io::copy(&mut file.by_ref().take(budget + 1), &mut writer)
            .map_err(|e| invalid(format!("corrupt zip entry {}: {e}", entry.path.display())))?;
        if written > budget {
            return Err(invalid("the archive unpacks to more than 1 GiB"));
        }
        budget -= written;
        set_mode(&out, entry.mode)?;
    }
    // All regular writes have finished. Each reserved site and its target are independent of every link.
    for (entry, target) in links {
        let out = dest.join(&entry.path);
        fs::remove_file(&out)?;
        create_symlink(&target, &out)?;
    }
    let item = dest.join(platform.install_item());
    Ok(ExtractedPayload {
        platform,
        root: dest.to_owned(),
        item,
    })
}

#[cfg(unix)]
fn create_symlink(target: &str, link: &Path) -> Result<(), UpdateError> {
    std::os::unix::fs::symlink(target, link)?;
    Ok(())
}

#[cfg(not(unix))]
fn create_symlink(_target: &str, link: &Path) -> Result<(), UpdateError> {
    Err(invalid(format!(
        "symlink {} can only be unpacked on macOS",
        link.display()
    )))
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: Option<u32>) -> Result<(), UpdateError> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(mode) = mode {
        fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o755))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: Option<u32>) -> Result<(), UpdateError> {
    Ok(())
}

/// Checks the unpacked app before it may replace the installed one:
///
/// - Windows: `TokenCat.exe` is a PE image (`MZ`). The v0.x apps additionally compare its ProductVersion.
/// - macOS: `Info.plist` has `CFBundleIdentifier` `dev.seuput.TokenCat` and, when `expected_version` is given, a
///   `CFBundleShortVersionString` equal to it (the same checks a v0.x mac updater makes before swapping).
pub fn validate_payload(
    payload: &ExtractedPayload,
    expected_version: Option<&str>,
) -> Result<(), UpdateError> {
    match payload.platform {
        Platform::Windows => {
            let mut magic = [0u8; 2];
            File::open(&payload.item)?
                .read_exact(&mut magic)
                .map_err(|_| invalid("TokenCat.exe is empty"))?;
            if &magic != b"MZ" {
                return Err(invalid("TokenCat.exe is not a Windows executable"));
            }
        }
        Platform::MacOs => {
            let plist = plist::Value::from_file(payload.item.join("Contents/Info.plist"))
                .map_err(|e| invalid(format!("unreadable Info.plist: {e}")))?;
            let dict = plist
                .as_dictionary()
                .ok_or_else(|| invalid("Info.plist is not a dictionary"))?;
            let text = |key: &str| dict.get(key).and_then(plist::Value::as_string);
            if text("CFBundleIdentifier") != Some(MACOS_BUNDLE_ID) {
                return Err(invalid("the bundle ID doesn't match"));
            }
            if let Some(expected) = expected_version {
                let shipped = text("CFBundleShortVersionString").and_then(Version::parse);
                if shipped.is_none() || shipped != Version::parse(expected) {
                    return Err(invalid("the app version doesn't match the release"));
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------
// Plan and apply
// ---------------------------------------------------------------------------------------------------------

/// Whether [`apply_update`] only prepares the swap or carries it out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyMode {
    /// Extract, validate and write the swap script; the installed app and running processes are untouched.
    StageOnly,
    /// Also swap (macOS) or start the swap script (Windows) and the relaunch. The caller should exit right after.
    Execute,
}

/// Input of [`apply_update`].
#[derive(Debug, Clone)]
pub struct ApplyRequest {
    pub platform: Platform,
    /// The downloaded, SHA-256-verified release zip.
    pub archive: PathBuf,
    /// The installed `TokenCat.exe` or `TokenCat.app` to replace.
    pub target: PathBuf,
    /// Version being replaced; passed to the new app as `--updated-from`.
    pub current_version: String,
    /// Version of the release; checked against the macOS bundle.
    pub new_version: String,
    /// Process the swap waits for (normally [`std::process::id`]).
    pub pid: u32,
    /// Defaults to [`default_staging_dir`].
    pub staging_dir: Option<PathBuf>,
}

/// A process to start: program plus arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

/// Everything [`apply_update`] prepared, and what [`execute_plan`] will do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyPlan {
    pub platform: Platform,
    pub target: PathBuf,
    pub staging_dir: PathBuf,
    /// The validated new exe or bundle inside the staging folder.
    pub staged_item: PathBuf,
    /// Where the installed item goes during the swap.
    pub backup: PathBuf,
    /// The Windows swap script (`None` on macOS, whose swap runs in-process).
    pub script: Option<PathBuf>,
    /// The detached helper: the swap script (Windows) or the wait-and-`open -n` shell (macOS).
    pub helper: Launch,
    /// Arguments the new app is started with.
    pub relaunch_args: Vec<String>,
}

/// `TokenCat.update` next to the exe, `.TokenCat.update` next to the bundle.
pub fn default_staging_dir(target: &Path, platform: Platform) -> PathBuf {
    let parent = target.parent().unwrap_or(Path::new("."));
    parent.join(match platform {
        Platform::Windows => WINDOWS_STAGING_DIR,
        Platform::MacOs => MACOS_STAGING_DIR,
    })
}

/// Where the replaced item waits for cleanup: `TokenCat.exe.old` next to the exe (the v0.x name), the bundle
/// inside the staging folder.
pub fn backup_path(target: &Path, platform: Platform, staging_dir: &Path) -> PathBuf {
    let mut name = target.file_name().map(OsString::from).unwrap_or_default();
    name.push(BACKUP_SUFFIX);
    match platform {
        Platform::Windows => target.with_file_name(name),
        Platform::MacOs => staging_dir.join(name),
    }
}

/// Why this copy cannot replace itself; checked before anything is downloaded (the v0.x `Blocker` rules): the
/// target must be `TokenCat.exe` / a `.app` bundle, not run from a temporary or translocated location, and its
/// folder must be writable.
pub fn check_installable(target: &Path, platform: Platform) -> Result<(), UpdateError> {
    let refuse = |kind, msg: &str| Err(UpdateError::Io(io::Error::new(kind, msg.to_owned())));
    let name = target.file_name().and_then(|n| n.to_str()).unwrap_or("");
    match platform {
        Platform::Windows => {
            if !name.eq_ignore_ascii_case(WINDOWS_EXE) {
                return refuse(io::ErrorKind::Unsupported, "not running as TokenCat.exe");
            }
            let temp = std::env::temp_dir();
            if !temp.as_os_str().is_empty() && target.starts_with(&temp) {
                return refuse(
                    io::ErrorKind::Unsupported,
                    "running from the temporary folder",
                );
            }
        }
        Platform::MacOs => {
            if target.extension().and_then(|e| e.to_str()) != Some("app") {
                return refuse(
                    io::ErrorKind::Unsupported,
                    "not running as an app bundle (.app)",
                );
            }
            if target.to_string_lossy().contains("/AppTranslocation/") {
                return refuse(
                    io::ErrorKind::Unsupported,
                    "macOS runs TokenCat from a temporary location",
                );
            }
        }
    }
    let folder = target.parent().unwrap_or(Path::new("."));
    let probe = folder.join(format!(".tokencat-write-probe-{}", std::process::id()));
    match File::create(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            Ok(())
        }
        Err(_) => refuse(
            io::ErrorKind::PermissionDenied,
            "TokenCat's folder is not writable",
        ),
    }
}

/// Extracts and validates the update and writes the swap script; with [`ApplyMode::Execute`] it then runs
/// [`execute_plan`]. Any error before the swap leaves the installed app as it was.
pub fn apply_update(request: &ApplyRequest, mode: ApplyMode) -> Result<ApplyPlan, UpdateError> {
    let plan = stage_update(request)?;
    if mode == ApplyMode::Execute {
        execute_plan(&plan)?;
    }
    Ok(plan)
}

/// The staging half of [`apply_update`].
pub fn stage_update(request: &ApplyRequest) -> Result<ApplyPlan, UpdateError> {
    let platform = request.platform;
    let staging_dir = request
        .staging_dir
        .clone()
        .unwrap_or_else(|| default_staging_dir(&request.target, platform));
    let payload = extract_release_zip(&request.archive, &staging_dir.join("extracted"), platform)?;
    validate_payload(&payload, Some(&request.new_version))?;
    let backup = backup_path(&request.target, platform, &staging_dir);
    let relaunch_args = vec![ARG_UPDATED_FROM.to_owned(), request.current_version.clone()];
    let (script, helper) = match platform {
        Platform::Windows => {
            let script = staging_dir.join(WINDOWS_SWAP_SCRIPT);
            fs::write(&script, WINDOWS_SWAP_PS1)?;
            let helper = windows_helper(
                &script,
                request.pid,
                &request.target,
                &payload.item,
                &backup,
                &request.current_version,
            );
            (Some(script), helper)
        }
        Platform::MacOs => (
            None,
            macos_helper(request.pid, &request.target, &request.current_version),
        ),
    };
    Ok(ApplyPlan {
        platform,
        target: request.target.clone(),
        staging_dir,
        staged_item: payload.item,
        backup,
        script,
        helper,
        relaunch_args,
    })
}

/// Carries a staged plan out. Windows: starts the detached swap script (the caller must then exit so the script
/// can move the exe). macOS: swaps the bundle now, then starts the detached relaunch helper.
pub fn execute_plan(plan: &ApplyPlan) -> Result<(), UpdateError> {
    if plan.platform == Platform::MacOs {
        swap_in_place(&plan.target, &plan.staged_item, &plan.backup)?;
    }
    spawn_detached(&plan.helper)
}

/// Moves `target` to `backup` and `staged` to `target`; if the second move fails the first is undone. A stale
/// `backup` is removed first.
pub fn swap_in_place(target: &Path, staged: &Path, backup: &Path) -> Result<(), UpdateError> {
    if fs::symlink_metadata(backup).is_ok() {
        remove_any(backup)?;
    }
    if let Some(parent) = backup.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(target, backup)?;
    if let Err(error) = fs::rename(staged, target) {
        // Roll back: the installed app must stay usable.
        fs::rename(backup, target)?;
        return Err(error.into());
    }
    Ok(())
}

fn remove_any(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// The Windows swap script. All paths arrive as `-File` parameters, so nothing in them is ever parsed as code.
/// Exit codes: 0 swapped and relaunched, 2 the old process did not exit (nothing touched), 3 the new exe could
/// not be moved in (old exe restored), 4 swapped but the relaunch failed, 1 anything else.
pub const WINDOWS_SWAP_PS1: &str = r#"# TokenCat update swap: generated by tokencat-updater, deletes itself when done.
param(
    [int]$WaitPid,
    [string]$Target,
    [string]$Staged,
    [string]$Backup,
    [string]$OldVersion,
    [int]$TimeoutSeconds = 60,
    [switch]$NoRelaunch
)
$ErrorActionPreference = 'Stop'
function Invoke-Retry([scriptblock]$Action) {
    for ($attempt = 1; ; $attempt++) {
        try { & $Action; return }
        catch { if ($attempt -ge 10) { throw }; Start-Sleep -Milliseconds 300 }
    }
}
$code = 0
try {
    if ($WaitPid -gt 0) {
        $old = Get-Process -Id $WaitPid -ErrorAction SilentlyContinue
        if ($old -and -not $old.WaitForExit($TimeoutSeconds * 1000)) { $code = 2; return }
    }
    if (Test-Path -LiteralPath $Backup) { Invoke-Retry { Remove-Item -LiteralPath $Backup -Force } }
    Invoke-Retry { Move-Item -LiteralPath $Target -Destination $Backup }
    try { Invoke-Retry { Move-Item -LiteralPath $Staged -Destination $Target } }
    catch {
        Move-Item -LiteralPath $Backup -Destination $Target -Force
        $code = 3; return
    }
    if (-not $NoRelaunch) {
        try {
            Start-Process -FilePath $Target -ArgumentList @('--updated-from', $OldVersion) -WorkingDirectory (Split-Path -Parent $Target)
        } catch { $code = 4 }
    }
} catch {
    $code = 1
} finally {
    Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
    exit $code
}
"#;

fn windows_powershell() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| OsString::from(r"C:\Windows"));
    PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
}

fn windows_helper(
    script: &Path,
    pid: u32,
    target: &Path,
    staged: &Path,
    backup: &Path,
    old_version: &str,
) -> Launch {
    let mut args: Vec<OsString> = [
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-WindowStyle",
        "Hidden",
        "-File",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    args.push(script.into());
    let mut param = |name: &str, value: OsString| {
        args.push(OsString::from(name));
        args.push(value);
    };
    param("-WaitPid", pid.to_string().into());
    param("-Target", target.into());
    param("-Staged", staged.into());
    param("-Backup", backup.into());
    param("-OldVersion", old_version.into());
    param(
        "-TimeoutSeconds",
        WAIT_FOR_EXIT.as_secs().to_string().into(),
    );
    Launch {
        program: windows_powershell(),
        args,
    }
}

/// The macOS relaunch helper (the v0.x script plus `--updated-from`): waits up to 60 s for the pid, then opens a
/// new instance of the bundle. Paths are positional parameters, never part of the script text.
pub const MACOS_RELAUNCH_SH: &str = r#"i=0; while kill -0 "$1" 2>/dev/null; do i=$((i+1)); [ $i -ge 600 ] && exit 1; sleep 0.1; done; sleep 0.5; exec /usr/bin/open -n "$2" --args --updated-from "$3""#;

fn macos_helper(pid: u32, target: &Path, old_version: &str) -> Launch {
    Launch {
        program: PathBuf::from("/bin/sh"),
        args: vec![
            "-c".into(),
            MACOS_RELAUNCH_SH.into(),
            "sh".into(),
            pid.to_string().into(),
            target.into(),
            old_version.into(),
        ],
    }
}

/// Starts `launch` with no inherited stdio, detached from this process so it outlives it.
pub fn spawn_detached(launch: &Launch) -> Result<(), UpdateError> {
    let mut command = Command::new(&launch.program);
    command
        .args(&launch.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command.spawn()?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------
// After the update
// ---------------------------------------------------------------------------------------------------------

/// How the app was started by an updater, from its command line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateLaunch {
    /// `--after-update <pid>` (v0.x Windows updaters): the old process may still be exiting.
    pub after_update_pid: Option<u32>,
    /// `--updated-from <version>` (v2 swap).
    pub updated_from: Option<String>,
}

impl UpdateLaunch {
    /// A v0.x updater starts the replacement while it still owns the hub port. Both entry points
    /// must finish this wait before starting the single-instance GUI or binding the listener.
    pub fn wait_for_previous_process(&self) -> io::Result<()> {
        if let Some(pid) = self.after_update_pid {
            if pid == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "invalid previous process ID",
                ));
            }
            wait_for_pid(pid, Duration::from_secs(15))?;
        }
        Ok(())
    }

    /// Reads both conventions from `args` (without the program name or with it; unknown arguments are ignored).
    /// `None` when neither is present.
    pub fn parse<I, S>(args: I) -> Option<UpdateLaunch>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let args: Vec<S> = args.into_iter().collect();
        let value = |flag: &str| {
            args.iter()
                .position(|a| a.as_ref() == flag)
                .and_then(|i| args.get(i + 1))
                .map(|v| v.as_ref().to_owned())
        };
        let launch = UpdateLaunch {
            after_update_pid: value(ARG_AFTER_UPDATE).and_then(|v| v.parse().ok()),
            updated_from: value(ARG_UPDATED_FROM).filter(|v| Version::parse(v).is_some()),
        };
        (launch != UpdateLaunch::default()).then_some(launch)
    }
}

#[cfg(windows)]
fn wait_for_pid(pid: u32, timeout: Duration) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    // Wait on one process handle. The old process may already have exited before we open it.
    let millis = timeout.as_millis().min(i32::MAX as u128);
    let script = format!(
        r#"
$ErrorActionPreference = 'Stop'
try {{ $old = [System.Diagnostics.Process]::GetProcessById({pid}) }}
catch [System.ArgumentException] {{ exit 0 }}
if ($old.WaitForExit({millis})) {{ exit 0 }}
exit 2"#
    );
    let status = Command::new(windows_powershell())
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .stdin(Stdio::null())
        .status()?;
    match status.code() {
        Some(0) => Ok(()),
        Some(2) => Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("process {pid} is still running"),
        )),
        _ => Err(io::Error::other(format!(
            "cannot wait for process {pid}: {status}"
        ))),
    }
}

#[cfg(unix)]
fn wait_for_pid(pid: u32, timeout: Duration) -> io::Result<()> {
    let deadline = Instant::now() + timeout;
    let pid = pid.to_string();
    loop {
        let status = Command::new("/bin/ps")
            .args(["-p", &pid, "-o", "stat="])
            .output()?;
        if status.status.code() == Some(1) && status.stderr.is_empty() {
            return Ok(());
        }
        if !status.status.success() {
            return Err(io::Error::other(format!(
                "cannot query process {pid}: {}",
                status.status
            )));
        }
        if status.stdout.trim_ascii_start().starts_with(b"Z") {
            return Ok(());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("process {pid} is still running"),
            ));
        }
        std::thread::sleep(remaining.min(Duration::from_millis(100)));
    }
}

/// What [`cleanup_after_update`] removed or left.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CleanupReport {
    pub removed: Vec<PathBuf>,
    /// Still present when the timeout ran out (retried at the next launch).
    pub remaining: Vec<PathBuf>,
}

/// Removes the replaced copy and the staging folder of an earlier update: `TokenCat.exe.old` and
/// `TokenCat.update\` (Windows, both v0.x and v2), `.TokenCat.update/` (macOS). Safe to call at every launch.
///
/// While the old process is still exiting its image cannot be deleted on Windows, so removal is retried until
/// `timeout`. Blocking: run it off the async runtime.
pub fn cleanup_after_update(target: &Path, platform: Platform, timeout: Duration) -> CleanupReport {
    let staging = default_staging_dir(target, platform);
    let mut pending = vec![staging.clone()];
    if platform == Platform::Windows {
        pending.insert(0, backup_path(target, platform, &staging));
    }
    let deadline = Instant::now() + timeout;
    let mut report = CleanupReport::default();
    loop {
        pending.retain(|path| {
            if fs::symlink_metadata(path).is_err() {
                return false;
            }
            match remove_any(path) {
                Ok(()) => {
                    report.removed.push(path.clone());
                    false
                }
                Err(_) => true,
            }
        });
        if pending.is_empty() || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    report.remaining = pending;
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("tokencat-apply-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Builds a zip at `path`; entries ending in `/` are directories.
    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, data) in entries {
            if name.ends_with('/') {
                zip.add_directory(*name, SimpleFileOptions::default())
                    .unwrap();
            } else {
                zip.start_file(*name, SimpleFileOptions::default().unix_permissions(0o755))
                    .unwrap();
                zip.write_all(data).unwrap();
            }
        }
        zip.finish().unwrap();
    }

    fn make_zip_with_links(path: &Path, files: &[(&str, &[u8])], links: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, data) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        for &(name, target) in links {
            zip.add_symlink(name, target, SimpleFileOptions::default())
                .unwrap();
        }
        zip.finish().unwrap();
    }

    const EXE: &[u8] = b"MZ\x90\x00fake pe image";

    fn info_plist(id: &str, version: &str) -> Vec<u8> {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{id}</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
</dict></plist>"#
        )
        .into_bytes()
    }

    #[test]
    fn previous_process_waits_for_exit_and_reports_timeout() {
        #[cfg(windows)]
        let mut command = {
            let mut command = Command::new("cmd.exe");
            command.args(["/d", "/c", "more"]);
            command
        };
        #[cfg(unix)]
        let mut command = Command::new("/bin/cat");
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let stdin = child.stdin.take().unwrap();
        let timeout = wait_for_pid(pid, Duration::from_millis(10));
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(stdin);
        });
        let launch = UpdateLaunch {
            after_update_pid: Some(pid),
            updated_from: None,
        };
        let waited = launch.wait_for_previous_process();
        let exited = child.try_wait().unwrap().is_some();
        releaser.join().unwrap();
        child.wait().unwrap();
        assert_eq!(timeout.unwrap_err().kind(), io::ErrorKind::TimedOut);
        waited.unwrap();
        assert!(exited);
        launch.wait_for_previous_process().unwrap();
    }

    #[test]
    fn safe_entry_paths() {
        assert_eq!(
            safe_entry_path("TokenCat.exe"),
            Some(PathBuf::from("TokenCat.exe"))
        );
        assert_eq!(
            safe_entry_path("TokenCat.app/Contents/"),
            Some(PathBuf::from("TokenCat.app").join("Contents"))
        );
        for bad in [
            "../evil.exe",
            "a/../../evil",
            "/etc/passwd",
            "C:/Windows/evil.exe",
            "C:evil",
            "..\\evil.exe",
            "\\\\server\\share\\x",
            "a/./b",
            "a//b",
            "",
            "nul\0byte",
        ] {
            assert_eq!(safe_entry_path(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn zip_slip_is_rejected_before_anything_is_written() {
        let dir = temp_dir("slip");
        let archive = dir.join("evil.zip");
        make_zip(
            &archive,
            &[("TokenCat.exe", EXE), ("../escaped.txt", b"pwned")],
        );
        let out = dir.join("out");
        let err = extract_release_zip(&archive, &out, Platform::Windows).unwrap_err();
        assert!(
            matches!(err, UpdateError::InvalidRelease(ref m) if m.contains("unsafe path")),
            "{err}"
        );
        assert!(!dir.join("escaped.txt").exists());
        assert!(!out.exists(), "nothing extracted");

        // The same on the macOS layout, nested inside the bundle.
        make_zip(
            &archive,
            &[
                ("TokenCat.app/Contents/Info.plist", b"x"),
                ("TokenCat.app/Contents/MacOS/TokenCat", b"x"),
                ("TokenCat.app/../../escaped.txt", b"pwned"),
            ],
        );
        assert!(extract_release_zip(&archive, &out, Platform::MacOs).is_err());
        assert!(!dir.join("escaped.txt").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn symlinks_must_stay_inside_the_bundle() {
        let dir = temp_dir("symlink");
        let archive = dir.join("mac.zip");
        let files: &[(&str, &[u8])] = &[
            ("TokenCat.app/Contents/Info.plist", b"x"),
            ("TokenCat.app/Contents/MacOS/TokenCat", b"x"),
        ];
        make_zip_with_links(
            &archive,
            files,
            &[("TokenCat.app/Contents/Escape", "../../../../etc")],
        );
        let err = extract_release_zip(&archive, &dir.join("out"), Platform::MacOs).unwrap_err();
        assert!(err.to_string().contains("outside TokenCat.app"), "{err}");
        assert!(
            validate_link_target(
                &dir.join("out"),
                Path::new("TokenCat.app/Contents/Frameworks/Current"),
                "A",
            )
            .is_ok()
        );
        assert!(
            validate_link_target(&dir.join("out"), Path::new("TokenCat.app/x"), "/usr/bin",)
                .is_err()
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn chained_bundle_links_are_rejected_in_either_archive_order() {
        let dir = temp_dir("link-order");
        let archive = dir.join("mac.zip");
        let out = dir.join("out");
        let files: &[(&str, &[u8])] = &[
            ("TokenCat.app/Contents/Info.plist", b"plist"),
            ("TokenCat.app/Contents/MacOS/TokenCat", b"exe"),
        ];
        let binary = ("TokenCat.app/Contents/Binary", "MacOS/TokenCat");
        for via in ["Binary", "Binary/../Info.plist"] {
            let alias = ("TokenCat.app/Contents/Alias", via);
            for links in [[binary, alias], [alias, binary]] {
                make_zip_with_links(&archive, files, &links);
                let err = extract_release_zip(&archive, &out, Platform::MacOs).unwrap_err();
                assert!(
                    err.to_string().contains("traverses another symlink"),
                    "{err}"
                );
            }
        }
        // A regular file below a reserved link site cannot be extracted through it.
        make_zip_with_links(
            &archive,
            files,
            &[("TokenCat.app/Contents/MacOS", "Resources")],
        );
        assert!(extract_release_zip(&archive, &out, Platform::MacOs).is_err());
        assert!(
            !out.join("TokenCat.app/Contents/Resources/TokenCat")
                .exists()
        );
        #[cfg(unix)]
        {
            make_zip_with_links(&archive, files, &[binary]);
            extract_release_zip(&archive, &out, Platform::MacOs).unwrap();
            assert_eq!(fs::read(out.join(binary.0)).unwrap(), b"exe");
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn windows_zip_extracts_with_the_v0_layout() {
        let dir = temp_dir("win");
        let archive = dir.join("TokenCat-Windows.zip");
        make_zip(&archive, &[("TokenCat.exe", EXE), ("LICENSE", b"MIT")]);
        let payload = extract_release_zip(&archive, &dir.join("out"), Platform::Windows).unwrap();
        assert_eq!(payload.item, dir.join("out").join("TokenCat.exe"));
        assert_eq!(fs::read(&payload.item).unwrap(), EXE);
        assert_eq!(fs::read(dir.join("out/LICENSE")).unwrap(), b"MIT");
        validate_payload(&payload, Some("2.0.0")).unwrap();

        make_zip(&archive, &[("TokenCat.exe", EXE)]);
        assert!(
            extract_release_zip(&archive, &dir.join("out"), Platform::Windows).is_ok(),
            "LICENSE optional"
        );

        for bad in [
            vec![("TokenCat.exe", EXE), ("extra.dll", b"x" as &[u8])],
            vec![("publish/TokenCat.exe", EXE)],
            vec![("LICENSE", b"MIT" as &[u8])],
        ] {
            make_zip(&archive, &bad);
            assert!(
                extract_release_zip(&archive, &dir.join("out"), Platform::Windows).is_err(),
                "{bad:?}"
            );
        }

        make_zip(&archive, &[("TokenCat.exe", b"not a pe")]);
        let payload = extract_release_zip(&archive, &dir.join("out"), Platform::Windows).unwrap();
        assert!(validate_payload(&payload, None).is_err());

        fs::write(&archive, b"not a zip").unwrap();
        assert!(matches!(
            extract_release_zip(&archive, &dir.join("out"), Platform::Windows),
            Err(UpdateError::InvalidRelease(_))
        ));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn macos_zip_extracts_the_bundle_and_checks_info_plist() {
        let dir = temp_dir("mac");
        let archive = dir.join("TokenCat-macOS.zip");
        let plist = info_plist(MACOS_BUNDLE_ID, "2.0.0");
        make_zip(
            &archive,
            &[
                ("TokenCat.app/", b""),
                ("TokenCat.app/Contents/", b""),
                ("TokenCat.app/Contents/Info.plist", &plist),
                ("TokenCat.app/Contents/MacOS/TokenCat", b"\xcf\xfa\xed\xfe"),
                ("TokenCat.app/Contents/Resources/AppIcon.icns", b"icon"),
                ("__MACOSX/TokenCat.app/._Info.plist", b"rsrc"),
                (".DS_Store", b"x"),
            ],
        );
        let out = dir.join("out");
        let payload = extract_release_zip(&archive, &out, Platform::MacOs).unwrap();
        assert_eq!(payload.item, out.join("TokenCat.app"));
        assert!(
            out.join("TokenCat.app/Contents/Resources/AppIcon.icns")
                .is_file()
        );
        assert!(!out.join("__MACOSX").exists() && !out.join(".DS_Store").exists());
        validate_payload(&payload, Some("v2.0.0")).unwrap();
        assert!(
            validate_payload(&payload, Some("2.0.1")).is_err(),
            "version must match the release"
        );

        make_zip(
            &archive,
            &[
                (
                    "TokenCat.app/Contents/Info.plist",
                    &info_plist("com.example.Other", "2.0.0"),
                ),
                ("TokenCat.app/Contents/MacOS/TokenCat", b"x"),
            ],
        );
        let payload = extract_release_zip(&archive, &out, Platform::MacOs).unwrap();
        assert!(
            validate_payload(&payload, None).is_err(),
            "bundle id must match"
        );

        for bad in [
            vec![
                ("Other.app/Contents/Info.plist", &plist[..]),
                ("Other.app/Contents/MacOS/TokenCat", b"x"),
            ],
            vec![("TokenCat.app/Contents/Info.plist", &plist[..])],
            vec![
                ("TokenCat.app/Contents/Info.plist", &plist[..]),
                ("TokenCat.app/Contents/MacOS/TokenCat", b"x"),
                ("README.txt", b"x"),
            ],
        ] {
            make_zip(&archive, &bad);
            assert!(extract_release_zip(&archive, &out, Platform::MacOs).is_err());
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    fn windows_request(dir: &Path) -> ApplyRequest {
        let app = dir.join("app");
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join("TokenCat.exe"), b"MZ old").unwrap();
        let archive = dir.join("TokenCat-Windows.zip");
        make_zip(&archive, &[("TokenCat.exe", EXE), ("LICENSE", b"MIT")]);
        ApplyRequest {
            platform: Platform::Windows,
            archive,
            target: app.join("TokenCat.exe"),
            current_version: "0.26.0".to_owned(),
            new_version: "2.0.0".to_owned(),
            pid: 4242,
            staging_dir: None,
        }
    }

    #[test]
    fn windows_stage_only_plan() {
        let dir = temp_dir("plan-win");
        let request = windows_request(&dir);
        let plan = apply_update(&request, ApplyMode::StageOnly).unwrap();
        let app = dir.join("app");
        assert_eq!(
            plan.staging_dir,
            app.join("TokenCat.update"),
            "the v0.x staging folder"
        );
        assert_eq!(
            plan.backup,
            app.join("TokenCat.exe.old"),
            "the v0.x backup name"
        );
        assert_eq!(
            plan.staged_item,
            app.join("TokenCat.update/extracted/TokenCat.exe")
        );
        assert_eq!(fs::read(&plan.staged_item).unwrap(), EXE);
        assert_eq!(
            fs::read(app.join("TokenCat.exe")).unwrap(),
            b"MZ old",
            "installed exe untouched"
        );
        let script = plan.script.as_ref().unwrap();
        assert_eq!(fs::read_to_string(script).unwrap(), WINDOWS_SWAP_PS1);
        assert_eq!(plan.relaunch_args, ["--updated-from", "0.26.0"]);
        assert!(
            plan.helper
                .program
                .to_string_lossy()
                .ends_with("powershell.exe")
        );
        let args: Vec<_> = plan
            .helper
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let after = |flag: &str| args[args.iter().position(|a| a == flag).unwrap() + 1].clone();
        assert_eq!(after("-File"), script.to_string_lossy());
        assert_eq!(after("-WaitPid"), "4242");
        assert_eq!(after("-Target"), request.target.to_string_lossy());
        assert_eq!(after("-Staged"), plan.staged_item.to_string_lossy());
        assert_eq!(after("-Backup"), plan.backup.to_string_lossy());
        assert_eq!(after("-OldVersion"), "0.26.0");
        for line in [
            "Move-Item -LiteralPath $Target -Destination $Backup",
            "'--updated-from', $OldVersion",
            "Remove-Item -LiteralPath $PSCommandPath",
        ] {
            assert!(WINDOWS_SWAP_PS1.contains(line), "{line}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn macos_stage_only_plan_and_swap() {
        let dir = temp_dir("plan-mac");
        let apps = dir.join("Applications");
        let target = apps.join("TokenCat.app");
        fs::create_dir_all(target.join("Contents/MacOS")).unwrap();
        fs::write(target.join("Contents/MacOS/TokenCat"), b"old").unwrap();
        let archive = dir.join("TokenCat-macOS.zip");
        make_zip(
            &archive,
            &[
                (
                    "TokenCat.app/Contents/Info.plist",
                    &info_plist(MACOS_BUNDLE_ID, "2.0.0"),
                ),
                ("TokenCat.app/Contents/MacOS/TokenCat", b"new"),
            ],
        );
        let request = ApplyRequest {
            platform: Platform::MacOs,
            archive,
            target: target.clone(),
            current_version: "0.26.0".to_owned(),
            new_version: "2.0.0".to_owned(),
            pid: 77,
            staging_dir: None,
        };
        let plan = apply_update(&request, ApplyMode::StageOnly).unwrap();
        assert_eq!(plan.staging_dir, apps.join(".TokenCat.update"));
        assert_eq!(plan.backup, apps.join(".TokenCat.update/TokenCat.app.old"));
        assert!(plan.script.is_none());
        assert_eq!(plan.helper.program, PathBuf::from("/bin/sh"));
        let args: Vec<_> = plan
            .helper
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args[1], MACOS_RELAUNCH_SH);
        assert_eq!(&args[3..], ["77", &*target.to_string_lossy(), "0.26.0"]);
        assert!(MACOS_RELAUNCH_SH.contains(r#"/usr/bin/open -n "$2" --args --updated-from "$3""#));
        assert_eq!(
            fs::read(target.join("Contents/MacOS/TokenCat")).unwrap(),
            b"old",
            "untouched"
        );

        // The swap itself (renames only, so it runs on any OS).
        swap_in_place(&plan.target, &plan.staged_item, &plan.backup).unwrap();
        assert_eq!(
            fs::read(target.join("Contents/MacOS/TokenCat")).unwrap(),
            b"new"
        );
        assert_eq!(
            fs::read(plan.backup.join("Contents/MacOS/TokenCat")).unwrap(),
            b"old"
        );

        let report = cleanup_after_update(&target, Platform::MacOs, Duration::ZERO);
        assert_eq!(report.removed, std::slice::from_ref(&plan.staging_dir));
        assert!(target.is_dir() && !plan.staging_dir.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn swap_rolls_back_when_the_new_item_cannot_move_in() {
        let dir = temp_dir("rollback");
        let target = dir.join("TokenCat.exe");
        fs::write(&target, b"old").unwrap();
        let backup = dir.join("TokenCat.exe.old");
        fs::write(&backup, b"stale").unwrap();
        let missing = dir.join("does-not-exist.exe");
        assert!(swap_in_place(&target, &missing, &backup).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"old", "old exe restored");
        assert!(!backup.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn launch_args_accept_v0_and_v2_conventions() {
        assert_eq!(
            UpdateLaunch::parse(["TokenCat.exe", "--after-update", "1234"]),
            Some(UpdateLaunch {
                after_update_pid: Some(1234),
                updated_from: None
            })
        );
        assert_eq!(
            UpdateLaunch::parse(["--updated-from", "0.26.0"]),
            Some(UpdateLaunch {
                after_update_pid: None,
                updated_from: Some("0.26.0".to_owned())
            })
        );
        assert_eq!(UpdateLaunch::parse(["--language", "en"]), None);
        assert_eq!(UpdateLaunch::parse(["--after-update"]), None);
        assert_eq!(
            UpdateLaunch::parse(["--updated-from", "not-a-version"]),
            None
        );
    }

    #[test]
    fn cleanup_removes_v0_leftovers() {
        let dir = temp_dir("cleanup");
        let exe = dir.join("TokenCat.exe");
        fs::write(&exe, b"new").unwrap();
        fs::write(dir.join("TokenCat.exe.old"), b"old").unwrap();
        fs::create_dir_all(dir.join("TokenCat.update/extracted")).unwrap();
        fs::write(dir.join("TokenCat.update/marker"), b"").unwrap();
        let report = cleanup_after_update(&exe, Platform::Windows, Duration::from_secs(5));
        assert_eq!(report.removed.len(), 2);
        assert!(report.remaining.is_empty());
        assert!(
            exe.exists()
                && !dir.join("TokenCat.exe.old").exists()
                && !dir.join("TokenCat.update").exists()
        );
        assert_eq!(
            cleanup_after_update(&exe, Platform::Windows, Duration::ZERO),
            CleanupReport::default()
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn installability_rules() {
        let dir = temp_dir("installable");
        assert!(check_installable(&dir.join("Other.exe"), Platform::Windows).is_err());
        assert!(
            check_installable(&dir.join("TokenCat.exe"), Platform::Windows).is_err(),
            "under %TEMP%"
        );
        assert!(
            check_installable(
                Path::new("/private/var/folders/x/AppTranslocation/y/d/TokenCat.app"),
                Platform::MacOs
            )
            .is_err()
        );
        assert!(check_installable(Path::new("/usr/local/bin/tokencat"), Platform::MacOs).is_err());
        let here = std::env::current_dir().unwrap();
        assert!(check_installable(&here.join("TokenCat.app"), Platform::MacOs).is_ok());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Runs the real swap script with Windows PowerShell against a dummy install: waits for a real process to
    /// exit, swaps, keeps the backup, and deletes itself. `-NoRelaunch` keeps the dummy exe from being started.
    #[cfg(windows)]
    #[test]
    fn windows_swap_script_runs_end_to_end() {
        let dir = temp_dir("swap-e2e");
        let plan = apply_update(&windows_request(&dir), ApplyMode::StageOnly).unwrap();
        let mut sleeper = Command::new("cmd")
            .args(["/c", "ping -n 2 127.0.0.1 >nul"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let mut args = plan.helper.args.clone();
        let pid = args.iter().position(|a| a == "-WaitPid").unwrap() + 1;
        args[pid] = sleeper.id().to_string().into();
        args.push("-NoRelaunch".into());
        let started = Instant::now();
        let status = Command::new(&plan.helper.program)
            .args(&args)
            .status()
            .unwrap();
        sleeper.wait().unwrap();
        assert_eq!(status.code(), Some(0));
        assert!(
            started.elapsed() >= Duration::from_millis(500),
            "waited for the pid"
        );
        assert_eq!(fs::read(&plan.target).unwrap(), EXE, "new exe in place");
        assert_eq!(
            fs::read(&plan.backup).unwrap(),
            b"MZ old",
            "old exe kept as .old"
        );
        assert!(
            !plan.script.as_ref().unwrap().exists(),
            "script deleted itself"
        );

        // A missing staged exe: the old one is moved back (exit 3).
        fs::write(plan.script.as_ref().unwrap(), WINDOWS_SWAP_PS1).unwrap();
        let mut args = plan.helper.args.clone();
        let pid = args.iter().position(|a| a == "-WaitPid").unwrap() + 1;
        args[pid] = "0".into();
        args.push("-NoRelaunch".into());
        let status = Command::new(&plan.helper.program)
            .args(&args)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(3));
        assert_eq!(
            fs::read(&plan.target).unwrap(),
            EXE,
            "installed exe restored after the failed move"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
