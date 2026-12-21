//! Verifies that the selected `pg_worker` matches the pinned pgtestkit release.
//!
//! `pg_worker` has no version query, so the harness checks its SHA-256 digest
//! against the digests of the official release archives for the host target.
//! Each cluster lifecycle checks the selected file afresh. A missing
//! binary, unsupported target or checksum mismatch fails before a cluster
//! starts. This covers raw Cargo invocations and explicit `PG_EMBEDDED_WORKER`
//! selections that bypass the Makefile preflight.

use std::{
    collections::BTreeMap,
    env,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::fixture_fs;

const WORKER_BINARY_NAME: &str = if cfg!(windows) {
    "pg_worker.exe"
} else {
    "pg_worker"
};
const PINNED_CHECKSUMS: &str = include_str!("pgtestkit-release-checksums.txt");
const ENV_WORKER: &str = "PG_EMBEDDED_WORKER";
const ENV_PATH: &str = "PATH";
const WORKER_ACCESS_MODE: u32 = 0o111;

/// A failure to establish that the selected worker is the pinned release.
#[derive(Debug, Error)]
pub(super) enum WorkerVerificationError {
    /// The pinned checksum manifest compiled into the crate is malformed.
    #[error("generated pgtestkit release checksum manifest is invalid: {0}")]
    Manifest(String),
    /// The build target has no official pgtestkit release archive.
    #[error(
        "no pinned pgtestkit release archive covers host {os}/{arch}; install an official release \
         binary for a supported target"
    )]
    UnsupportedHost {
        /// Operating system reported by the Rust target.
        os: &'static str,
        /// Architecture reported by the Rust target.
        arch: &'static str,
    },
    /// The manifest does not list the host target.
    #[error("pinned pgtestkit {version} release checksums have no entry for target {target}")]
    TargetMissing {
        /// Version recorded by the manifest.
        version: String,
        /// Host target triple looked up in the manifest.
        target: String,
    },
    /// `PG_EMBEDDED_WORKER` was present but empty.
    #[error("PG_EMBEDDED_WORKER is set but empty; point it at a verified pg_worker or unset it")]
    EmptyWorkerOverride,
    /// No worker was found on `PATH` and no override was set.
    #[error("pg_worker not found on PATH; run: cargo binstall pgtestkit@0.9.0")]
    WorkerNotFound,
    /// The worker's file metadata could not be read.
    #[error("cannot access pg_worker at {path}: {source}")]
    Access {
        /// Worker path that could not be inspected.
        path: PathBuf,
        /// Underlying filesystem error.
        #[source]
        source: std::io::Error,
    },
    /// The selected worker path was not a regular file.
    #[error("pg_worker at {path} is not a regular file")]
    NotRegularFile {
        /// Selected worker path.
        path: PathBuf,
    },
    /// The selected worker was not executable.
    #[error("pg_worker at {path} is not executable")]
    NotExecutable {
        /// Selected worker path.
        path: PathBuf,
    },
    /// The worker contents could not be read for hashing.
    #[error("reading pg_worker at {path} failed: {source}")]
    Read {
        /// Worker path that could not be read.
        path: PathBuf,
        /// Underlying filesystem error.
        #[source]
        source: std::io::Error,
    },
    /// The worker digest does not match the pinned release digest.
    #[error(
        "pg_worker at {path} does not match the pinned pgtestkit {version} release for {target} \
         (expected sha256 {expected}, found {actual}); run: cargo binstall pgtestkit@{version}"
    )]
    ChecksumMismatch {
        /// Selected worker path.
        path: PathBuf,
        /// Pinned release version.
        version: String,
        /// Host target triple.
        target: String,
        /// Digest recorded in the manifest.
        expected: String,
        /// Digest computed from the worker file.
        actual: String,
    },
}

/// The worker digest expected for each release target.
#[derive(Debug, PartialEq, Eq)]
struct ReleaseDigests {
    worker_sha256: String,
}

/// The checksum manifest embedded from the repository source tree.
#[derive(Debug, PartialEq, Eq)]
struct PinnedRelease {
    version: String,
    targets: BTreeMap<String, ReleaseDigests>,
}

/// Returns the pinned `pg_worker` digest for the current host target.
const fn host_target() -> Option<&'static str> {
    if cfg!(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_env = "gnu"
    )) {
        Some("x86_64-unknown-linux-gnu")
    } else if cfg!(all(
        target_os = "linux",
        target_arch = "aarch64",
        target_env = "gnu"
    )) {
        Some("aarch64-unknown-linux-gnu")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("aarch64-apple-darwin")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("x86_64-apple-darwin")
    } else if cfg!(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc"
    )) {
        Some("x86_64-pc-windows-msvc")
    } else {
        None
    }
}

/// Validates both digests on one target row.
fn validate_target_digests(worker: &str, setup: &str, line_number: usize) -> Result<(), String> {
    validate_digest(worker)
        .map_err(|detail| format!("line {line_number} has an invalid worker digest: {detail}"))?;
    validate_digest(setup)
        .map_err(|detail| format!("line {line_number} has an invalid setup digest: {detail}"))
}

/// Records the manifest version, rejecting repeats.
fn record_version(
    version: &mut Option<String>,
    value: &str,
    line_number: usize,
) -> Result<(), String> {
    if version.replace(value.to_owned()).is_some() {
        return Err(format!("line {line_number} repeats the version"));
    }
    Ok(())
}

/// Validates and records one target row, rejecting duplicate targets.
fn record_target(
    targets: &mut BTreeMap<String, ReleaseDigests>,
    row: [&str; 3],
    line_number: usize,
) -> Result<(), String> {
    let [target, worker, setup] = row;
    validate_target_digests(worker, setup, line_number)?;
    let digests = ReleaseDigests {
        worker_sha256: worker.to_owned(),
    };
    if targets.insert(target.to_owned(), digests).is_some() {
        return Err(format!("line {line_number} repeats target {target}"));
    }
    Ok(())
}

/// Parses and records one non-comment manifest line.
fn parse_manifest_line(
    line: &str,
    line_number: usize,
    version: &mut Option<String>,
    targets: &mut BTreeMap<String, ReleaseDigests>,
) -> Result<(), String> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    match fields.as_slice() {
        ["version", value] => record_version(version, value, line_number),
        [target, worker, setup] => record_target(targets, [target, worker, setup], line_number),
        _ => Err(format!(
            "line {line_number} is malformed; expected 2 or 3 fields"
        )),
    }
}

/// Parses the embedded checksum manifest.
fn parse_pinned_release(text: &str) -> Result<PinnedRelease, String> {
    let mut version = None;
    let mut targets = BTreeMap::new();
    for (index, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if !line.is_empty() && !line.starts_with('#') {
            parse_manifest_line(line, index + 1, &mut version, &mut targets)?;
        }
    }
    let manifest_version = version.ok_or_else(|| "missing version line".to_owned())?;
    if targets.is_empty() {
        return Err("no target checksum entries".to_owned());
    }
    Ok(PinnedRelease {
        version: manifest_version,
        targets,
    })
}

/// Validates a lowercase 64-character SHA-256 digest.
fn validate_digest(value: &str) -> Result<(), String> {
    let is_hex = value.len() == 64
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    if is_hex {
        Ok(())
    } else {
        Err(format!("{value:?} is not a lowercase SHA-256 digest"))
    }
}

/// Whether a path is an executable regular file, mirroring pgtestkit discovery.
fn is_executable_worker(path: &Path) -> bool {
    let Ok(metadata) = fixture_fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use cap_std::fs::PermissionsExt as _;
        metadata.permissions().mode() & WORKER_ACCESS_MODE != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Resolves the worker path from an explicit override or the search path.
fn selected_worker_path<F>(
    override_value: Option<OsString>,
    path_value: Option<&OsStr>,
    is_executable: F,
) -> Result<PathBuf, WorkerVerificationError>
where
    F: Fn(&Path) -> bool,
{
    if let Some(value) = override_value {
        if value.is_empty() {
            return Err(WorkerVerificationError::EmptyWorkerOverride);
        }
        return Ok(PathBuf::from(value));
    }
    discover_worker_on_path(path_value, &is_executable)
        .ok_or(WorkerVerificationError::WorkerNotFound)
}

/// Searches `PATH` for the first executable `pg_worker`, skipping `.`.
fn discover_worker_on_path(
    path_value: Option<&OsStr>,
    is_executable: &impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let path = path_value?;
    env::split_paths(path)
        .filter(|dir| !dir.as_os_str().is_empty() && dir != Path::new("."))
        .map(|dir| dir.join(WORKER_BINARY_NAME))
        .find(|candidate| is_executable(candidate))
}

/// Resolves the worker path from the process environment.
fn process_worker_path() -> Result<PathBuf, WorkerVerificationError> {
    let path = env::var_os(ENV_PATH);
    selected_worker_path(
        env::var_os(ENV_WORKER),
        path.as_deref(),
        is_executable_worker,
    )
}

/// Validates that the selected worker is a regular executable file.
fn validate_worker_file(path: &Path) -> Result<(), WorkerVerificationError> {
    let metadata =
        fixture_fs::metadata(path).map_err(|source| WorkerVerificationError::Access {
            path: path.to_path_buf(),
            source,
        })?;
    if !metadata.is_file() {
        return Err(WorkerVerificationError::NotRegularFile {
            path: path.to_path_buf(),
        });
    }
    #[cfg(unix)]
    {
        use cap_std::fs::PermissionsExt as _;
        if metadata.permissions().mode() & WORKER_ACCESS_MODE == 0 {
            return Err(WorkerVerificationError::NotExecutable {
                path: path.to_path_buf(),
            });
        }
    }
    Ok(())
}

/// Computes the lowercase SHA-256 digest of a file's contents.
fn sha256_file(path: &Path) -> Result<String, WorkerVerificationError> {
    let bytes = fixture_fs::read_bytes(path).map_err(|source| WorkerVerificationError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

/// Checks one worker file against the pinned digest for a target.
fn verify_worker_file(
    path: &Path,
    target: &str,
    release: &PinnedRelease,
) -> Result<(), WorkerVerificationError> {
    let Some(digests) = release.targets.get(target) else {
        return Err(WorkerVerificationError::TargetMissing {
            version: release.version.clone(),
            target: target.to_owned(),
        });
    };
    validate_worker_file(path)?;
    let actual = sha256_file(path)?;
    if actual != digests.worker_sha256 {
        return Err(WorkerVerificationError::ChecksumMismatch {
            path: path.to_path_buf(),
            version: release.version.clone(),
            target: target.to_owned(),
            expected: digests.worker_sha256.clone(),
            actual,
        });
    }
    Ok(())
}

/// Runs the worker verification against the process environment.
fn verify_pinned_worker() -> Result<(), WorkerVerificationError> {
    let release =
        parse_pinned_release(PINNED_CHECKSUMS).map_err(WorkerVerificationError::Manifest)?;
    let target = host_target().ok_or(WorkerVerificationError::UnsupportedHost {
        os: env::consts::OS,
        arch: env::consts::ARCH,
    })?;
    let worker = process_worker_path()?;
    verify_worker_file(&worker, target, &release)
}

/// Ensures the selected `pg_worker` matches the pinned release on every call.
///
/// # Errors
///
/// Returns a message describing why the selected worker could not be verified.
pub(super) fn ensure_pg_worker_verified() -> Result<(), String> {
    verify_pinned_worker().map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
