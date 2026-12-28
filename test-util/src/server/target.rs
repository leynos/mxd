//! In `mod.rs`, `start_with_binary_and_setup` reads `SERVER_BINARY_ENV`
//! only without an explicit path. `ServerTarget` resolves the binary
//! before database setup so `launch.rs` can reuse it across launch attempts.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use anyhow::Context;

use crate::AnyError;

#[cfg(feature = "postgres")]
const BUILD: &str = "make validator-postgres-server";
#[cfg(not(feature = "postgres"))]
const BUILD: &str = "make validator-sqlite-server";

/// Identify the selected file without exposing private directory names.
pub(super) fn guidance(path: Option<&Path>) -> String {
    let name = path
        .and_then(Path::file_name)
        .map_or_else(|| "server".into(), |name| name.to_string_lossy());
    format!(
        "cannot launch {name}. Run `{BUILD}` and pass the resulting executable explicitly or omit \
         the path and set {}",
        super::env::SERVER_BINARY_ENV
    )
}

/// An absolute path prevents a bare executable name from triggering PATH lookup.
#[derive(Debug)]
pub(super) struct ServerTarget(PathBuf);

impl ServerTarget {
    /// Resolve the environment only when the caller supplied no explicit path.
    pub(super) fn new(
        binary: Option<&Path>,
        lookup: impl FnOnce() -> Option<OsString>,
    ) -> Result<Self, AnyError> {
        let path = binary
            .map(Path::to_path_buf)
            .or_else(|| lookup().map(PathBuf::from))
            .with_context(|| guidance(None))?;
        Self::from_path(&path).with_context(|| guidance(Some(&path)))
    }

    fn from_path(path: &Path) -> Result<Self, AnyError> {
        let absolute = std::path::absolute(path)?;
        let metadata =
            crate::fixture_fs::metadata(&absolute).context("cannot inspect prebuilt server")?;
        anyhow::ensure!(metadata.is_file(), "prebuilt server is not a regular file");
        Ok(Self(absolute))
    }

    pub(super) fn binary(&self) -> &Path { &self.0 }
}

#[cfg(test)]
mod tests {
    //! The named binary is the one launched; a path that is not a file is not.

    use std::{
        net::{Ipv4Addr, SocketAddr},
        path::Path,
    };

    use rstest::rstest;
    use tempfile::TempDir;

    use super::ServerTarget;
    use crate::server::{DbUrl, build_server_command};

    fn target(binary: Option<&Path>) -> ServerTarget {
        ServerTarget::new(binary, || None).expect("fixture server exists")
    }

    fn launch_command(target: &ServerTarget) -> std::process::Command {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 4321));
        build_server_command(target, addr, &DbUrl::from("test.db"))
    }

    #[rstest]
    fn a_named_file_is_the_program_that_launches() {
        let dir = TempDir::new().expect("temporary directory");
        let binary = dir.path().join("distinguishable-server");
        crate::fixture_fs::write_file(&binary, b"").expect("write the stand-in binary");

        let command = launch_command(&target(Some(&binary)));

        assert_eq!(
            command.get_program(),
            binary.as_os_str(),
            "launch the named file"
        );
        let arguments: Vec<_> = command.get_args().collect();
        assert_eq!(
            arguments,
            ["--bind", "127.0.0.1:4321", "--database", "test.db"],
            "pass the bind and database arguments"
        );
    }

    #[rstest]
    fn environment_supplies_an_omitted_binary() {
        let exe = std::env::current_exe().expect("test executable");
        let target = ServerTarget::new(None, || Some(exe.clone().into_os_string()))
            .expect("environment binary");
        assert_eq!(target.binary(), exe, "use the environment file");
    }

    #[rstest]
    fn a_named_relative_file_is_returned_by_absolute_path() {
        let dir = TempDir::new_in(".").expect("temporary directory in the working directory");
        let absolute = dir.path().join("relative-server");
        crate::fixture_fs::write_file(&absolute, b"").expect("write the stand-in binary");
        let working_directory = std::env::current_dir().expect("working directory");
        let binary = absolute
            .strip_prefix(working_directory)
            .expect("the temporary directory is inside the working directory");
        assert!(
            binary.is_relative(),
            "{binary:?} should be relative to the working directory"
        );

        let selected = target(Some(binary));
        let found = selected.binary();

        assert!(
            found.is_absolute() && found.ends_with("relative-server"),
            "{found:?} should be the file, by absolute path"
        );
    }

    #[cfg(unix)]
    #[rstest]
    fn a_relative_symbolic_link_stays_a_link_and_becomes_absolute() {
        let dir = TempDir::new_in(".").expect("temporary directory in the working directory");
        let file = dir.path().join("real-server");
        let link = dir.path().join("linked-server");
        crate::fixture_fs::write_file(&file, b"").expect("write the stand-in binary");
        std::os::unix::fs::symlink(&file, &link).expect("create the link");
        let working_directory = std::env::current_dir().expect("working directory");
        let relative = link
            .strip_prefix(working_directory)
            .expect("the temporary directory is inside the working directory");

        let selected = target(Some(relative));

        assert_eq!(selected.binary(), link, "preserve the symbolic link");
    }
}

#[cfg(all(test, unix))]
mod startup {
    //! Exercise the public launch path with child-only environment changes.

    use std::{path::Path, process::Command};

    use crate::{AnyError, TestServer, fixture_fs, server::env::SERVER_BINARY_ENV};

    fn check_rejection(path: &Path) -> Result<(), AnyError> {
        let should_configure = path == Path::new("unlaunchable");
        if should_configure {
            for name in ["unlaunchable", "./unlaunchable"] {
                let selected = super::ServerTarget::new(Some(Path::new(name)), || None)?;
                anyhow::ensure!(
                    selected.binary().is_absolute(),
                    "avoid PATH search for {name}"
                );
            }
        }
        let mut configured = false;
        let result = TestServer::start_with_binary_and_setup(
            "./Cargo.toml",
            (path != Path::new("absent")).then_some(path),
            |_| {
                configured = true;
                Ok(())
            },
        );
        let error = result
            .err()
            .ok_or_else(|| anyhow::anyhow!("unexpected launch"))?;
        anyhow::ensure!(
            configured == should_configure,
            "unexpected setup for {}",
            path.display()
        );
        let command = if cfg!(feature = "postgres") {
            "make validator-postgres-server"
        } else {
            "make validator-sqlite-server"
        };
        anyhow::ensure!(
            error.to_string().contains(command),
            "{}: {error:#}",
            path.display()
        );
        let diagnostic = error.to_string();
        anyhow::ensure!(
            diagnostic.contains(SERVER_BINARY_ENV) && diagnostic.contains("pass"),
            "missing recovery instructions: {diagnostic}"
        );
        if path == Path::new("missing") {
            anyhow::ensure!(
                diagnostic.contains("missing"),
                "identify the explicit file: {diagnostic}"
            );
        }
        Ok(())
    }

    #[test]
    fn prebuilt_only() -> Result<(), AnyError> {
        if let Some(case) = std::env::var_os("MXD_LAUNCH_CASE") {
            return check_rejection(Path::new(&case));
        }
        let dir = tempfile::tempdir()?;
        let sentinel = dir.path().join("sentinel");
        fixture_fs::write_executable(&sentinel, b"#!/bin/sh\necho invoked > invoked\nexit 1\n")?;
        fixture_fs::write_file(&dir.path().join("unlaunchable"), b"")?;
        // The spawn failure case needs a working database after selection.
        #[cfg(feature = "postgres")]
        let cases = ["absent", "missing", "."];
        #[cfg(not(feature = "postgres"))]
        let cases = ["absent", "missing", ".", "unlaunchable"];
        for case in cases {
            let mut child = Command::new(std::env::current_exe()?);
            child
                .current_dir(dir.path())
                .args([
                    "--exact",
                    "server::target::startup::prebuilt_only",
                    "--nocapture",
                ])
                .env("MXD_LAUNCH_CASE", case)
                .env("CARGO", &sentinel)
                .env_remove(SERVER_BINARY_ENV);
            if case != "absent" {
                child.env(SERVER_BINARY_ENV, &sentinel);
            }
            let output = child.output()?;
            anyhow::ensure!(
                !dir.path().join("invoked").try_exists()?,
                "fallback ran for {case}"
            );
            anyhow::ensure!(
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
                "probe failed for {case}: {output:?}"
            );
        }
        Ok(())
    }
}
