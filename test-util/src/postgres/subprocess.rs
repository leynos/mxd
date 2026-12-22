//! Capture diagnostic subprocesses with a deadline and bounded output.

use std::{
    io::{Read, Seek, SeekFrom},
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};

use anyhow::Context;
use wait_timeout::ChildExt;

const OUTPUT_LIMIT: u64 = 1024 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(25);

/// Run a diagnostic child, preserving its exit status and captured output.
///
/// Output is spooled to temporary files so inherited pipes cannot delay return.
/// A child exceeding the deadline or one MiB per stream is killed and reaped.
/// Unix descendants in the child's process group are killed on failure as well.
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
    let result = wait_for_output(&mut child, (&stdout, &stderr), started, timeout);
    match result {
        Ok(status) => Ok(Output {
            status,
            stdout: read_capture(&mut stdout)?,
            stderr: read_capture(&mut stderr)?,
        }),
        Err(error) => {
            terminate(&mut child)?;
            Err(error.context(format!(
                "stdout: {}\nstderr: {}",
                diagnostic(&mut stdout),
                diagnostic(&mut stderr),
            )))
        }
    }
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
    started: Instant,
    timeout: Duration,
) -> anyhow::Result<std::process::ExitStatus> {
    loop {
        anyhow::ensure!(
            stdout.metadata()?.len() <= OUTPUT_LIMIT && stderr.metadata()?.len() <= OUTPUT_LIMIT,
            "diagnostic output exceeded one MiB per stream"
        );
        let remaining = timeout
            .checked_sub(started.elapsed())
            .ok_or_else(|| anyhow::anyhow!("deadline expired after {timeout:?}"))?;
        if let Some(status) = child.wait_timeout(remaining.min(POLL_INTERVAL))? {
            return Ok(status);
        }
    }
}

fn read_capture(file: &mut cap_std::fs::File) -> anyhow::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(0))?;
    let mut bytes = Vec::new();
    file.take(OUTPUT_LIMIT + 1).read_to_end(&mut bytes)?;
    anyhow::ensure!(
        bytes.len() as u64 <= OUTPUT_LIMIT,
        "diagnostic output exceeded one MiB"
    );
    Ok(bytes)
}

fn terminate(child: &mut Child) -> anyhow::Result<()> {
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
mod tests {
    //! Exercise completed output and cleanup of a stalled child.

    use std::{process::Command, time::Duration};

    use super::output_with_timeout;

    #[test]
    fn captures_both_streams_and_status() -> anyhow::Result<()> {
        let output = output_with_timeout(
            Command::new("sh").args(["-c", "printf out; printf err >&2; exit 7"]),
            Duration::from_secs(5),
            "capture",
        )?;
        anyhow::ensure!(
            output.status.code() == Some(7) && output.stdout == b"out" && output.stderr == b"err",
            "unexpected capture: {output:?}"
        );
        Ok(())
    }

    #[test]
    fn excess_output_is_rejected() -> anyhow::Result<()> {
        let error = output_with_timeout(
            Command::new("sh").args(["-c", "head -c 1048577 /dev/zero"]),
            Duration::from_secs(5),
            "noisy child",
        )
        .expect_err("oversized output must fail");
        anyhow::ensure!(
            format!("{error:#}").contains("one MiB"),
            "wrong output-limit diagnostic: {error:#}"
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn deadline_kills_and_reaps_the_child() -> anyhow::Result<()> {
        let temporary = tempfile::tempdir()?;
        let pid_file = temporary.path().join("pid");
        let result = output_with_timeout(
            Command::new("sh")
                .args([
                    "-c",
                    "echo $$ > \"$1\"; echo before-out; echo before-err >&2; exec sleep 30",
                    "sh",
                ])
                .arg(&pid_file),
            Duration::from_secs(2),
            "stalled shutdown probe",
        );
        let error = result.expect_err("a stalled child must exceed the deadline");
        anyhow::ensure!(
            format!("{error:#}").contains("stalled shutdown probe")
                && format!("{error:#}").contains("deadline")
                && format!("{error:#}").contains("stdout: before-out")
                && format!("{error:#}").contains("stderr: before-err"),
            "wrong timeout diagnostic: {error:#}"
        );
        let pid = crate::fixture_fs::read_to_string(&pid_file)?
            .trim()
            .parse::<i32>()?;
        let alive = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None);
        anyhow::ensure!(
            alive == Err(nix::errno::Errno::ESRCH),
            "timed-out child {pid} remained alive: {alive:?}"
        );
        Ok(())
    }
}
