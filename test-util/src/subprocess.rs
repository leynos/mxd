//! Capture diagnostic subprocesses with a deadline and bounded output.

use std::{
    io::{Read, Seek, SeekFrom},
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};

use anyhow::Context;
#[cfg(not(any(
    target_os = "android",
    target_os = "freebsd",
    target_os = "haiku",
    target_vendor = "apple",
    all(target_os = "linux", not(target_env = "uclibc")),
)))]
use wait_timeout::ChildExt;

const OUTPUT_LIMIT: u64 = 1024 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(25);

/// Machine-readable outcome for callers that apply their own fallback policy.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CaptureFailure {
    /// The child exceeded its deadline and cleanup succeeded.
    #[error("deadline expired after {0:?}")]
    Deadline(Duration),
    /// Either stream exceeded its individual byte allowance.
    #[error("diagnostic output exceeded one MiB per stream")]
    OutputLimit,
    /// The process group or child could not be cleaned up.
    #[error("cleanup failed: {0:#}")]
    Cleanup(anyhow::Error),
    /// The operating system rejected a file or process operation.
    #[error(transparent)]
    Io(std::io::Error),
    /// A platform-specific operation failed.
    #[error("subprocess capture failed")]
    Other(#[source] anyhow::Error),
}

/// Capture a child with the same limits as [`output_with_timeout`].
///
/// # Errors
/// Returns a typed failure without exposing the captured diagnostics.
///
/// # Examples
/// ```no_run
/// use std::{process::Command, time::Duration};
/// let output = test_util::subprocess::probe_output(
///     Command::new("hx").arg("--version"),
///     Duration::from_millis(500),
/// )?;
/// # Ok::<(), test_util::subprocess::CaptureFailure>(())
/// ```
pub fn probe_output(command: &mut Command, timeout: Duration) -> Result<Output, CaptureFailure> {
    capture(command, timeout).map_err(|error| match error.downcast::<CaptureFailure>() {
        Ok(failure) => failure,
        Err(other) => match other.downcast::<std::io::Error>() {
            Ok(io) => CaptureFailure::Io(io),
            Err(unknown) => CaptureFailure::Other(unknown),
        },
    })
}

/// Run a diagnostic child, preserving its exit status and captured output.
///
/// Output is spooled to temporary files so inherited pipes cannot delay return.
/// A child exceeding the deadline or one MiB per stream is killed and reaped.
/// Unix descendants in the child's process group are killed on failure as well.
/// Platforms without waitid can reap the leader before capture completes, so
/// post-exit capture errors there cannot safely signal its former process group.
///
/// # Errors
///
/// Returns an error naming `check` on spawn, capture, timeout or cleanup failure.
///
/// # Examples
///
/// ```no_run
/// use std::{process::Command, time::Duration};
/// let output = test_util::subprocess::output_with_timeout(
///     Command::new("pgtestkit").arg("--version"),
///     Duration::from_secs(10),
///     "setup version probe",
/// )?;
/// # Ok::<(), anyhow::Error>(())
/// ```
pub fn output_with_timeout(
    command: &mut Command,
    timeout: Duration,
    check: &str,
) -> anyhow::Result<Output> {
    capture(command, timeout).with_context(|| format!("{check} subprocess failed"))
}

fn capture(command: &mut Command, timeout: Duration) -> anyhow::Result<Output> {
    let mut stdout = cap_std::fs::File::from_std(tempfile::tempfile()?);
    let mut stderr = cap_std::fs::File::from_std(tempfile::tempfile()?);
    command
        .stdout(Stdio::from(stdout.try_clone()?.into_std()))
        .stderr(Stdio::from(stderr.try_clone()?.into_std()));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let started = Instant::now();
    let mut child = command.spawn()?;
    let mut reaped = false;
    let result = wait_for_output(
        &mut child,
        (&stdout, &stderr),
        (started, timeout),
        &mut reaped,
    )
    .and_then(|()| collect_output(&mut child, &mut stdout, &mut stderr));
    finish_capture(&mut child, (&mut stdout, &mut stderr), result, reaped)
}

/// Retain the process identity until both reads have succeeded.
fn collect_output(
    child: &mut Child,
    stdout_file: &mut cap_std::fs::File,
    stderr_file: &mut cap_std::fs::File,
) -> anyhow::Result<Output> {
    let stdout = read_capture(stdout_file)?;
    let stderr = read_capture(stderr_file)?;
    let status = child.wait()?;
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

fn finish_capture(
    child: &mut Child,
    (stdout, stderr): (&mut cap_std::fs::File, &mut cap_std::fs::File),
    result: anyhow::Result<Output>,
    reaped: bool,
) -> anyhow::Result<Output> {
    result.map_err(|error| {
        let diagnostics = format!(
            "stdout: {}\nstderr: {}",
            diagnostic(stdout),
            diagnostic(stderr)
        );
        match terminate(child, reaped) {
            Ok(()) => error.context(diagnostics),
            Err(cleanup) => error
                .context(diagnostics)
                .context(CaptureFailure::Cleanup(cleanup)),
        }
    })
}

/// Keep the original timeout visible even when reading a stream fails.
fn diagnostic(file: &mut cap_std::fs::File) -> String {
    match read_capture(file) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) => format!("<capture unavailable: {error}>"),
    }
}

fn wait_for_output(
    child: &mut Child,
    (stdout, stderr): (&cap_std::fs::File, &cap_std::fs::File),
    (started, timeout): (Instant, Duration),
    reaped: &mut bool,
) -> anyhow::Result<()> {
    loop {
        anyhow::ensure!(
            stdout.metadata()?.len() <= OUTPUT_LIMIT && stderr.metadata()?.len() <= OUTPUT_LIMIT,
            CaptureFailure::OutputLimit
        );
        let remaining = timeout
            .checked_sub(started.elapsed())
            .ok_or(CaptureFailure::Deadline(timeout))?;
        if observe_exit(child, remaining.min(POLL_INTERVAL), reaped)? {
            return Ok(());
        }
    }
}

/// Observe exit without reaping so a failed read can still clean up the group.
#[cfg(any(
    target_os = "android",
    target_os = "freebsd",
    target_os = "haiku",
    target_vendor = "apple",
    all(target_os = "linux", not(target_env = "uclibc")),
))]
fn observe_exit(child: &mut Child, interval: Duration, _reaped: &mut bool) -> anyhow::Result<bool> {
    if child_has_exited(child.id())? {
        Ok(true)
    } else {
        std::thread::sleep(interval);
        Ok(false)
    }
}

#[cfg(any(
    target_os = "android",
    target_os = "freebsd",
    target_os = "haiku",
    all(target_os = "linux", not(target_env = "uclibc")),
))]
fn child_has_exited(id: u32) -> anyhow::Result<bool> {
    use nix::{
        sys::wait::{Id, WaitPidFlag, WaitStatus, waitid},
        unistd::Pid,
    };
    let pid = Pid::from_raw(i32::try_from(id)?);
    let status = waitid(
        Id::Pid(pid),
        WaitPidFlag::WEXITED | WaitPidFlag::WNOHANG | WaitPidFlag::WNOWAIT,
    )?;
    Ok(!matches!(status, WaitStatus::StillAlive))
}

// nix does not expose waitid on Apple targets, although libc provides it.
#[cfg(target_vendor = "apple")]
fn child_has_exited(id: u32) -> anyhow::Result<bool> {
    use nix::libc;
    // SAFETY: An all-zero siginfo_t is valid storage for waitid to initialize.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    // SAFETY: info points to writable initialized storage. P_PID restricts this
    // observation to our own child. WNOWAIT leaves its identity reserved until
    // capture finishes, while WNOHANG prevents this call from blocking.
    let result = unsafe {
        libc::waitid(
            libc::P_PID,
            id,
            &mut info,
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        )
    };
    if result == -1 {
        return Err(std::io::Error::last_os_error().into());
    }
    // SAFETY: waitid succeeded and initializes si_pid, or leaves it zero when
    // there is no exit notification because WNOHANG was requested.
    Ok(unsafe { info.si_pid() } != 0)
}

#[cfg(not(any(
    target_os = "android",
    target_os = "freebsd",
    target_os = "haiku",
    target_vendor = "apple",
    all(target_os = "linux", not(target_env = "uclibc")),
)))]
fn observe_exit(child: &mut Child, interval: Duration, reaped: &mut bool) -> anyhow::Result<bool> {
    *reaped = child.wait_timeout(interval)?.is_some();
    Ok(*reaped)
}

fn read_capture(file: &mut cap_std::fs::File) -> anyhow::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(0))?;
    let mut bytes = Vec::new();
    file.take(OUTPUT_LIMIT + 1).read_to_end(&mut bytes)?;
    anyhow::ensure!(
        bytes.len() as u64 <= OUTPUT_LIMIT,
        CaptureFailure::OutputLimit
    );
    Ok(bytes)
}

fn terminate(child: &mut Child, reaped: bool) -> anyhow::Result<()> {
    // The fallback wait_timeout implementation reaps a completed child. Its
    // numeric identity can then be reused, so it must never be signalled.
    if reaped {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use nix::{
            sys::signal::{Signal, killpg},
            unistd::Pid,
        };
        let group = Pid::from_raw(i32::try_from(child.id())?);
        match killpg(group, Signal::SIGKILL) {
            Ok(()) | Err(nix::errno::Errno::ESRCH) => {}
            Err(error) => return Err(error.into()),
        }
    }
    #[cfg(not(unix))]
    child.kill()?;
    child.wait()?;
    Ok(())
}

#[cfg(test)]
#[path = "subprocess_tests.rs"]
mod tests;
