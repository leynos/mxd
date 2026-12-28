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

#[cfg(any(
    target_os = "android",
    target_os = "freebsd",
    target_os = "haiku",
    target_vendor = "apple",
    all(target_os = "linux", not(target_env = "uclibc"))
))]
fn confirm_listener_stopped(port: u16, stderr_limit: bool) -> anyhow::Result<()> {
    use std::{
        net::{Ipv4Addr, TcpStream},
        time::Instant,
    };
    let stopping = Instant::now();
    let stopped = loop {
        let result = TcpStream::connect_timeout(
            &(Ipv4Addr::LOCALHOST, port).into(),
            Duration::from_millis(100),
        );
        if matches!(result, Err(ref e) if e.kind() == std::io::ErrorKind::ConnectionRefused)
            || stopping.elapsed() > Duration::from_secs(2)
        {
            break result;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    anyhow::ensure!(
        matches!(stopped, Err(ref e) if e.kind() == std::io::ErrorKind::ConnectionRefused),
        "descendant survived oversized stderr={stderr_limit}: {stopped:?}"
    );
    Ok(())
}

#[cfg(any(
    target_os = "android",
    target_os = "freebsd",
    target_os = "haiku",
    target_vendor = "apple",
    all(target_os = "linux", not(target_env = "uclibc"))
))]
fn wait_for_leader(child: &mut std::process::Child, reaped: &mut bool) -> anyhow::Result<()> {
    let started = std::time::Instant::now();
    while !super::observe_exit(child, Duration::from_millis(10), reaped)? {
        anyhow::ensure!(
            started.elapsed() < Duration::from_secs(5),
            "descendant fixture did not become ready"
        );
    }
    Ok(())
}

#[cfg(any(
    target_os = "android",
    target_os = "freebsd",
    target_os = "haiku",
    target_vendor = "apple",
    all(target_os = "linux", not(target_env = "uclibc"))
))]
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "distinguish the isolated child invocation from its parent test"
)]
fn oversized_output_after_exit_cleans_descendant() -> anyhow::Result<()> {
    use std::{
        net::{Ipv4Addr, TcpListener},
        os::unix::process::CommandExt,
        process::Stdio,
    };
    const PORT_FILE: &str = "MXD_CAPTURE_DESCENDANT_PORT";
    if let Some(file) = std::env::var_os(PORT_FILE) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        crate::fixture_fs::write_file(
            std::path::Path::new(&file),
            listener.local_addr()?.port().to_string().as_bytes(),
        )?;
        std::thread::sleep(Duration::from_secs(20));
        anyhow::bail!("descendant was not stopped by its parent");
    }
    for stderr_limit in [false, true] {
        let temporary = tempfile::tempdir()?;
        let port_file = temporary.path().join("port");
        let mut stdout = cap_std::fs::File::from_std(tempfile::tempfile()?);
        let mut stderr = cap_std::fs::File::from_std(tempfile::tempfile()?);
        let script = concat!(
            "\"$1\" --exact ",
            "subprocess::tests::oversized_output_after_exit_cleans_descendant & ",
            "while [ ! -s \"$2\" ]; do sleep 0.01; done; ",
            "if [ \"$3\" = true ]; then head -c 1048577 /dev/zero >&2; ",
            "else head -c 1048577 /dev/zero; fi"
        );
        let mut child = Command::new("sh")
            .args(["-c", script, "sh"])
            .arg(std::env::current_exe()?)
            .arg(&port_file)
            .arg(stderr_limit.to_string())
            .env(PORT_FILE, &port_file)
            .process_group(0)
            .stdout(Stdio::from(stdout.try_clone()?.into_std()))
            .stderr(Stdio::from(stderr.try_clone()?.into_std()))
            .spawn()?;
        // Deliberately observe exit first, reproducing a size increase after
        // the polling check but before either capture read.
        let mut reaped = false;
        let result = wait_for_leader(&mut child, &mut reaped)
            .and_then(|()| super::collect_output(&mut child, &mut stdout, &mut stderr));
        let output = super::finish_capture(&mut child, (&mut stdout, &mut stderr), result, reaped);
        let error = output.expect_err("oversized capture must fail after the leader exits");
        anyhow::ensure!(
            format!("{error:#}").contains("one MiB"),
            "wrong capture error: {error:#}"
        );
        let port = crate::fixture_fs::read_to_string(&port_file)?.parse::<u16>()?;
        confirm_listener_stopped(port, stderr_limit)?;
    }
    Ok(())
}
