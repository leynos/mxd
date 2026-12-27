//! `SynHX` discovery and PTY helpers for validator runs.
//!
//! The validator harness must reject the unrelated Helix editor binary when it
//! is installed as `hx`, while still allowing local developer runs to skip
//! cleanly when `SynHX` is absent.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use expectrl::{Expect, Regex, session::OsSession as Session};
use test_util::subprocess::{CaptureFailure, probe_output};
use thiserror::Error;
use which::which;

/// Environment variable that overrides the `hx` binary used by the validator.
pub const VALIDATOR_HX_BINARY_ENV_VAR: &str = "MXD_VALIDATOR_HX_BINARY";

/// Bound the probe that distinguishes the supported terminal client.
const HELIX_DETECTION_TIMEOUT: Duration = Duration::from_millis(500);

/// Error raised while resolving or launching the `hx` client.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum HxClientError {
    /// The `hx` binary could not be found.
    #[error("hx binary not found; install SynHX or set MXD_VALIDATOR_HX_BINARY")]
    MissingBinary,
    /// The explicitly requested `hx` binary path does not exist.
    #[error("hx binary from {env_var} does not exist: {path}")]
    MissingExplicitBinary {
        /// Environment variable that provided the path.
        env_var: &'static str,
        /// Requested path.
        path: PathBuf,
    },
    /// The discovered `hx` binary appears to be the Helix editor.
    #[error("hx appears to be the Helix editor, not SynHX")]
    HelixBinary,
    /// Inspecting the `hx` binary failed before a session could be started.
    #[error("failed to inspect hx from {path}: {source}")]
    Probe {
        /// Binary path used for inspection.
        path: PathBuf,
        /// Underlying spawn error.
        source: std::io::Error,
    },
    /// Spawning the `hx` client failed.
    #[error("failed to spawn hx from {path}: {source}")]
    Spawn {
        /// Binary path used for spawning.
        path: PathBuf,
        /// Underlying spawn error.
        source: expectrl::Error,
    },
    /// The expected `SynHX` prompt did not appear.
    #[error("hx did not present the Hotline prompt: {0}")]
    Prompt(expectrl::Error),
    /// Best-effort cleanup failed.
    #[error("hx cleanup failed: {0}")]
    Cleanup(String),
}

/// Resolve the `SynHX` `hx` binary path and reject Helix if it is installed
/// under the same name.
///
/// # Errors
///
/// Returns an error if no `hx` binary can be found or if the resolved binary
/// is the Helix editor.
pub fn resolve_hx_binary() -> Result<PathBuf, HxClientError> {
    resolve_hx_binary_with_env(
        std::env::var_os(VALIDATOR_HX_BINARY_ENV_VAR).as_deref(),
        which("hx").ok(),
    )
}

/// Select an explicit executable before the discovered `hx` binary.
fn resolve_hx_binary_with_env(
    override_path: Option<&OsStr>,
    discovered_path: Option<PathBuf>,
) -> Result<PathBuf, HxClientError> {
    let path = match override_path {
        Some(path) => explicit_hx_binary(PathBuf::from(path))?,
        None => discovered_path.ok_or(HxClientError::MissingBinary)?,
    };

    if hx_is_helix(&path)? {
        return Err(HxClientError::HelixBinary);
    }

    Ok(path)
}

/// Reject an explicit override unless it names a file.
fn explicit_hx_binary(path: PathBuf) -> Result<PathBuf, HxClientError> {
    if path.is_file() {
        Ok(path)
    } else {
        Err(HxClientError::MissingExplicitBinary {
            env_var: VALIDATOR_HX_BINARY_ENV_VAR,
            path,
        })
    }
}

/// Spawn a `SynHX` session with the provided expect timeout.
///
/// # Errors
///
/// Returns an error if the `hx` binary cannot be resolved or if the PTY
/// session cannot be started.
pub fn spawn_hx_session(expect_timeout: Duration) -> Result<Session, HxClientError> {
    let path = resolve_hx_binary()?;
    let command = Command::new(&path);
    let mut session =
        Session::spawn(command).map_err(|source| HxClientError::Spawn { path, source })?;
    session.set_expect_timeout(Some(expect_timeout));
    Ok(session)
}

/// Wait for the standard `SynHX` prompt.
///
/// # Errors
///
/// Returns an error if the prompt does not appear before the configured expect
/// timeout elapses.
pub fn expect_hotline_prompt(session: &mut Session) -> Result<(), HxClientError> {
    session
        .expect(Regex("HX"))
        .map(|_| ())
        .map_err(HxClientError::Prompt)
}

/// Close a `SynHX` session, ignoring whether the process already exited.
///
/// # Errors
///
/// Returns an error if the PTY process could not be terminated cleanly.
pub fn terminate_hx(session: &mut Session) -> Result<(), HxClientError> {
    session
        .get_process_mut()
        .exit(true)
        .map(|_| ())
        .map_err(|error| HxClientError::Cleanup(error.to_string()))
}

/// Inspect version output while enforcing a short probe deadline.
fn hx_is_helix(path: &Path) -> Result<bool, HxClientError> {
    let result = probe_output(Command::new(path).arg("--version"), HELIX_DETECTION_TIMEOUT);
    classify_probe(path, result)
}

/// Keep fallback policy independent of the host's executable locking rules.
fn classify_probe(
    path: &Path,
    result: Result<std::process::Output, CaptureFailure>,
) -> Result<bool, HxClientError> {
    match result {
        Ok(output) => Ok([output.stdout, output.stderr]
            .iter()
            .any(|bytes| output_looks_like_helix(&String::from_utf8_lossy(bytes)))),
        Err(CaptureFailure::Deadline(_)) => Ok(false),
        Err(CaptureFailure::Io(source))
            if source.kind() == std::io::ErrorKind::ExecutableFileBusy =>
        {
            Ok(false)
        }
        Err(CaptureFailure::Io(source)) => Err(HxClientError::Probe {
            path: path.to_path_buf(),
            source,
        }),
        Err(failure) => Err(HxClientError::Probe {
            path: path.to_path_buf(),
            source: std::io::Error::other(failure),
        }),
    }
}

/// Recognize Helix from either case of its version output.
fn output_looks_like_helix(output: &str) -> bool { output.to_lowercase().contains("helix") }

#[cfg(test)]
mod tests {
    //! Unit tests for Helix probe heuristics and binary-resolution edge cases.
    //!
    //! These tests cover the lightweight output classifier plus resolver behaviour
    //! around missing overrides and accepted executable paths.

    use rstest::rstest;
    use tempfile::TempDir;
    use test_util::fixture_fs::write_executable;

    use super::*;

    #[rstest]
    #[case("Helix 24.03", true)]
    #[case("helix terminal editor", true)]
    #[case("hx version 0.1.48.1", false)]
    #[case("load: p: No such file or directory", false)]
    fn helix_output_detection(#[case] output: &str, #[case] expected: bool) {
        assert_eq!(
            output_looks_like_helix(output),
            expected,
            "helix output detection: output_looks_like_helix(output)"
        );
    }

    #[test]
    fn explicit_override_must_exist() {
        let temp_dir = TempDir::new().expect("create temp dir");
        let missing = temp_dir.path().join("missing-hx");

        let error = resolve_hx_binary_with_env(Some(missing.as_os_str()), None)
            .expect_err("missing explicit hx binary must fail");

        assert!(
            matches!(
                error,
                HxClientError::MissingExplicitBinary {
                    env_var: VALIDATOR_HX_BINARY_ENV_VAR,
                    path,
                } if path == missing
            ),
            "explicit override must exist"
        );
    }

    #[test]
    fn explicit_override_wins_when_present() {
        let explicit = std::env::current_exe().expect("resolve current test binary");
        let temp_dir = TempDir::new().expect("create temp dir");
        let discovered = temp_dir.path().join("discovered-hx");
        std::os::unix::fs::symlink(&explicit, &discovered).expect("create discovered hx symlink");

        let resolved =
            resolve_hx_binary_with_env(Some(explicit.as_os_str()), Some(discovered.clone()))
                .expect("resolve explicit hx binary");

        assert_ne!(
            explicit, discovered,
            "explicit override wins when present: explicit"
        );
        assert_eq!(
            resolved, explicit,
            "explicit override wins when present: resolved"
        );
    }

    #[test]
    fn timeout_probe_is_treated_as_non_helix() {
        let temp_dir = TempDir::new().expect("create temp dir");
        let hx_script = temp_dir.path().join("hx");
        write_executable(&hx_script, b"#!/usr/bin/env sh\nsleep 2\n")
            .expect("write executable timeout script");

        let resolved = resolve_hx_binary_with_env(None, Some(hx_script.clone()))
            .expect("timeout probe should still accept non-Helix hx");

        assert_eq!(
            resolved, hx_script,
            "timeout probe is treated as non helix: resolved"
        );
    }

    #[rstest]
    #[case("printf HeLiX", true)]
    #[case("printf HELIX >&2; exit 7", true)]
    #[case("head -c 131072 /dev/zero; printf Helix", true)]
    #[case("head -c 1048576 /dev/zero", false)]
    #[case("sleep 1 & printf Helix", true)]
    fn probe_classifies_complete_streams(#[case] script: &str, #[case] helix: bool) {
        let dir = TempDir::new().expect("probe directory");
        let path = dir.path().join("hx");
        write_executable(&path, format!("#!/bin/sh\n{script}\n").as_bytes())
            .expect("write fixture");
        let result = resolve_hx_binary_with_env(None, Some(path.clone()));
        if helix {
            assert!(
                matches!(result, Err(HxClientError::HelixBinary)),
                "expected Helix: {result:?}"
            );
        } else {
            assert_eq!(
                result.expect("non-Helix probe succeeds"),
                path,
                "retain selected path"
            );
        }
    }

    #[rstest]
    #[case("head -c 1048577 /dev/zero")]
    #[case("head -c 1048577 /dev/zero >&2")]
    fn oversized_probe_is_not_a_timeout(#[case] script: &str) {
        let dir = TempDir::new().expect("probe directory");
        let path = dir.path().join("hx");
        write_executable(&path, format!("#!/bin/sh\n{script}\n").as_bytes())
            .expect("write fixture");
        let result = resolve_hx_binary_with_env(None, Some(path.clone()));
        assert!(
            matches!(result, Err(HxClientError::Probe {path: selected, source})
            if selected == path && matches!(source.get_ref().and_then(|e| e.downcast_ref::<CaptureFailure>()),
                Some(CaptureFailure::OutputLimit))),
            "preserve the typed output limit"
        );
    }

    #[test]
    fn busy_executable_permits_fallback() {
        let busy = std::io::Error::from(std::io::ErrorKind::ExecutableFileBusy);
        let result = classify_probe(Path::new("hx"), Err(CaptureFailure::Io(busy)));
        assert!(
            matches!(result, Ok(false)),
            "busy executable must allow fallback: {result:?}"
        );
    }
}
