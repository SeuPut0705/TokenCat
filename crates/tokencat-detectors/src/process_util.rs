//! Running short-lived helper commands (`wsl.exe`, `lsof`) with a hard timeout.

use std::io::{self, Read};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Output of a helper command that finished within its timeout.
#[derive(Debug)]
pub(crate) struct CommandOutput {
    pub success: bool,
    pub stdout: Vec<u8>,
}

/// Runs `cmd` with stdin/stderr closed and returns its stdout, killing it once `timeout` elapses.
///
/// Never blocks longer than `timeout` (plus the time the OS needs to reap a killed child).
pub(crate) fn run_with_timeout(mut cmd: Command, timeout: Duration) -> io::Result<CommandOutput> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// Keeps console helpers from flashing a window when TokenCat runs as a tray app.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn()?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("child stdout was not captured"))?;
    // Drain stdout on a thread so a chatty child can never deadlock on a full pipe.
    let reader = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            // The pipe closes with the child, so the reader thread finishes on its own.
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "helper command timed out",
            ));
        }
        thread::sleep(Duration::from_millis(15));
    };
    let stdout = reader.join().unwrap_or_default();
    Ok(CommandOutput {
        success: status.success(),
        stdout,
    })
}
