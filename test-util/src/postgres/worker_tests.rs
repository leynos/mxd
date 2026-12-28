//! Unit tests for pinned `pg_worker` selection, manifest parsing and hashing.

use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

use super::{
    ENV_WORKER,
    PINNED_CHECKSUMS,
    PinnedRelease,
    ReleaseDigests,
    WORKER_BINARY_NAME,
    WorkerVerificationError,
    host_target,
    parse_pinned_release,
    selected_worker_path,
    verify_worker_file,
};
use crate::fixture_fs::write_executable;

const MATCHING_SHA256: &str = "6755ec4fad47fdc4adbef125de87cd7bdf5836d9ae90497f658cc5a85934e11c";
const OTHER_SHA256: &str = "59e9193d28359c4c8b5857ba4f77509c44d9675e3e7b63dbe3912a3f19f20598";
const ZERO_SHA256: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const TEST_TARGET: &str = "test-target";

/// Builds a release manifest with one test target.
fn release_for(worker_sha256: &str) -> PinnedRelease {
    let mut targets = BTreeMap::new();
    targets.insert(
        TEST_TARGET.to_owned(),
        ReleaseDigests {
            worker_sha256: worker_sha256.to_owned(),
        },
    );
    PinnedRelease {
        version: "0.9.1".to_owned(),
        targets,
    }
}

/// Writes a worker file and marks it executable.
fn write_worker(directory: &Path, contents: &[u8]) -> PathBuf {
    let path = directory.join(WORKER_BINARY_NAME);
    write_executable(&path, contents).expect("the test worker file should be writable");
    path
}

#[test]
fn parse_pinned_release_reads_version_and_targets() {
    let manifest = format!("version 0.9.1\n{TEST_TARGET} {MATCHING_SHA256} {ZERO_SHA256}\n");
    let release = parse_pinned_release(&manifest).expect("a valid manifest should parse");
    assert_eq!(
        release.version, "0.9.1",
        "the manifest version should be retained"
    );
    let digests = release
        .targets
        .get(TEST_TARGET)
        .expect("the test target should be present");
    assert_eq!(
        digests.worker_sha256, MATCHING_SHA256,
        "the worker digest should be retained"
    );
}

#[test]
fn parse_pinned_release_rejects_malformed_rows() {
    let cases = [
        (
            "missing version",
            format!("{TEST_TARGET} {MATCHING_SHA256} {ZERO_SHA256}\n"),
        ),
        (
            "short digest",
            format!("version 0.9.1\n{TEST_TARGET} abc {ZERO_SHA256}\n"),
        ),
        (
            "duplicate target",
            format!(
                "version 0.9.1\n{TEST_TARGET} {MATCHING_SHA256} {ZERO_SHA256}\n{TEST_TARGET} \
                 {MATCHING_SHA256} {ZERO_SHA256}\n"
            ),
        ),
        (
            "duplicate version",
            format!(
                "version 0.9.1\nversion 0.9.1\n{TEST_TARGET} {MATCHING_SHA256} {ZERO_SHA256}\n"
            ),
        ),
        (
            "invalid setup digest",
            format!("version 0.9.1\n{TEST_TARGET} {MATCHING_SHA256} ABC\n"),
        ),
        ("no targets", "version 0.9.1\n".to_owned()),
    ];
    for (name, manifest) in cases {
        let error =
            parse_pinned_release(&manifest).expect_err("a malformed manifest should be rejected");
        assert!(
            !error.is_empty(),
            "case {name} should explain why the manifest is invalid"
        );
    }
}

#[test]
fn selected_worker_path_prefers_an_explicit_override() {
    let selected = selected_worker_path(Some(OsString::from("/custom/pg_worker")), None, |_| false)
        .expect("an explicit override should be selected without searching PATH");
    assert_eq!(
        selected,
        PathBuf::from("/custom/pg_worker"),
        "the override path should be returned unchanged"
    );
}

#[test]
fn selected_worker_path_rejects_an_empty_override() {
    let error = selected_worker_path(Some(OsString::new()), None, |_| false)
        .expect_err("an empty override should be rejected");
    assert!(
        matches!(error, WorkerVerificationError::EmptyWorkerOverride),
        "an empty {ENV_WORKER} should report EmptyWorkerOverride, got {error}"
    );
}

#[test]
fn selected_worker_path_discovers_the_first_executable_entry() {
    let path_value = env::join_paths([
        PathBuf::from("."),
        PathBuf::from("first"),
        PathBuf::from("second"),
    ])
    .expect("the test PATH should join");
    let expected = PathBuf::from("second").join(WORKER_BINARY_NAME);
    let selected = selected_worker_path(None, Some(path_value.as_os_str()), |candidate| {
        candidate == expected
    })
    .expect("PATH discovery should find the executable worker");
    assert_eq!(
        selected, expected,
        "PATH discovery should skip '.' and non-executable entries"
    );
}

#[test]
fn selected_worker_path_reports_a_missing_worker() {
    let error = selected_worker_path(None, Some(std::ffi::OsStr::new("/empty")), |_| false)
        .expect_err("a missing worker should be reported");
    assert!(
        matches!(error, WorkerVerificationError::WorkerNotFound),
        "a missing worker should report WorkerNotFound, got {error}"
    );
}

#[test]
fn verify_worker_file_accepts_the_pinned_digest() {
    let directory = tempfile::tempdir().expect("a temporary directory should be created");
    let worker = write_worker(directory.path(), b"matching worker\n");
    verify_worker_file(&worker, TEST_TARGET, &release_for(MATCHING_SHA256))
        .expect("the matching worker should pass verification");
}

#[test]
fn verify_worker_file_reports_a_digest_mismatch() {
    let directory = tempfile::tempdir().expect("a temporary directory should be created");
    let worker = write_worker(directory.path(), b"other worker\n");
    let error = verify_worker_file(&worker, TEST_TARGET, &release_for(MATCHING_SHA256))
        .expect_err("a mismatched worker should fail verification");
    match error {
        WorkerVerificationError::ChecksumMismatch {
            expected,
            actual,
            version,
            target,
            ..
        } => {
            assert_eq!(
                expected, MATCHING_SHA256,
                "the expected digest should be reported"
            );
            assert_eq!(actual, OTHER_SHA256, "the actual digest should be reported");
            assert_eq!(version, "0.9.1", "the pinned version should be reported");
            assert_eq!(target, TEST_TARGET, "the target should be reported");
        }
        other => panic!("expected ChecksumMismatch, got {other}"),
    }
}

#[test]
fn verify_worker_file_rejects_a_missing_file() {
    let directory = tempfile::tempdir().expect("a temporary directory should be created");
    let worker = directory.path().join("pg_worker");
    let error = verify_worker_file(&worker, TEST_TARGET, &release_for(MATCHING_SHA256))
        .expect_err("a missing worker should fail verification");
    assert!(
        matches!(error, WorkerVerificationError::Access { .. }),
        "a missing worker should report Access, got {error}"
    );
}

#[test]
fn verify_worker_file_rejects_a_directory() {
    let directory = tempfile::tempdir().expect("a temporary directory should be created");
    let error = verify_worker_file(directory.path(), TEST_TARGET, &release_for(MATCHING_SHA256))
        .expect_err("a directory is not a worker file");
    assert!(
        matches!(error, WorkerVerificationError::NotRegularFile { .. }),
        "a directory should report NotRegularFile, got {error}"
    );
}

#[cfg(unix)]
#[test]
fn verify_worker_file_rejects_a_non_executable_worker() {
    use cap_std::{
        ambient_authority,
        fs::{Dir, Permissions, PermissionsExt as _},
    };

    use crate::fixture_fs::write_file;

    let directory = tempfile::tempdir().expect("a temporary directory should be created");
    let worker = directory.path().join(WORKER_BINARY_NAME);
    write_file(&worker, b"matching worker\n").expect("the worker should be writable");
    let parent = Dir::open_ambient_dir(directory.path(), ambient_authority())
        .expect("the temporary directory should open");
    parent
        .set_permissions(WORKER_BINARY_NAME, Permissions::from_mode(0o644))
        .expect("the worker permissions should be set");
    let error = verify_worker_file(&worker, TEST_TARGET, &release_for(MATCHING_SHA256))
        .expect_err("a non-executable worker should fail verification");
    assert!(
        matches!(error, WorkerVerificationError::NotExecutable { .. }),
        "a non-executable worker should report NotExecutable, got {error}"
    );
}

#[test]
fn pinned_manifest_covers_the_build_host() {
    let release = parse_pinned_release(PINNED_CHECKSUMS)
        .expect("the committed release checksum manifest should parse");
    if let Some(target) = host_target() {
        assert!(
            release.targets.contains_key(target),
            "the pinned manifest should cover the build target {target}"
        );
    }
}

/// Replace a verified worker during backoff, before a second start can run.
fn check_replacement_during_retry(worker: &Path, asynchronous: bool) -> anyhow::Result<()> {
    use std::{cell::Cell, future::ready};

    use futures_util::FutureExt;

    use crate::postgres::{embedded, test_errors::NestedError};

    let attempts = Cell::new(0);
    let start = |_| {
        attempts.set(attempts.get() + 1);
        ready(Err::<(), _>(NestedError::new(
            "slot lock /test is already held",
        )))
    };
    let mut replacement = Ok(());
    let backoff = |_| {
        replacement = write_executable(worker, b"replacement");
        ready(())
    };
    let result = if asynchronous {
        tokio::runtime::Builder::new_current_thread()
            .build()?
            .block_on(embedded::start_cluster_async_retrying_slot_contention(
                embedded::provision_worker()?,
                start,
                backoff,
            ))
    } else {
        embedded::retry_slot_contention(embedded::provision_worker()?, start, backoff)
            .now_or_never()
            .ok_or_else(|| anyhow::anyhow!("synchronous retry suspended"))?
    };
    replacement?;
    anyhow::ensure!(attempts.get() == 1, "expected only the first start to run");
    let Err(error) = result else {
        anyhow::bail!("retry accepted a replacement worker");
    };
    anyhow::ensure!(
        error.to_string().contains("does not match the pinned"),
        "unexpected retry error: {error}"
    );
    Ok(())
}

/// Exercise both retry paths and direct synchronous startup in an isolated child.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "distinguish the isolated child invocation from its parent test"
)]
fn replaced_worker_is_rejected() -> anyhow::Result<()> {
    const SOURCE: &str = "MXD_TEST_RELEASE_WORKER";
    const DIRECTORY: &str = "worker-replacement";
    if let Some(source) = env::var_os(SOURCE) {
        // Create a private directory even if the child marker was set externally.
        let directory = tempfile::Builder::new()
            .prefix(DIRECTORY)
            .rand_bytes(0)
            .tempdir_in(".")?;
        let worker = directory.path().join(WORKER_BINARY_NAME);
        let bytes = crate::fixture_fs::read_bytes(Path::new(&source))?;
        for asynchronous in [false, true] {
            write_executable(&worker, &bytes)?;
            check_replacement_during_retry(&worker, asynchronous)?;
        }
        let Err(error) = crate::postgres::embedded::start_cluster_retrying_slot_contention() else {
            anyhow::bail!("direct start accepted a replacement worker");
        };
        let message = error.to_string();
        anyhow::ensure!(
            message.contains("does not match the pinned"),
            "expected a digest mismatch after replacement, got {error}"
        );
        return Ok(());
    }

    let directory = tempfile::tempdir()?;
    let output = crate::subprocess::output_with_timeout(
        std::process::Command::new(env::current_exe()?)
            .current_dir(directory.path())
            .arg("replaced_worker_is_rejected")
            .env(SOURCE, std::path::absolute(super::process_worker_path()?)?)
            .env(ENV_WORKER, Path::new(DIRECTORY).join(WORKER_BINARY_NAME)),
        std::time::Duration::from_secs(60),
        "worker replacement check",
    )?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    anyhow::ensure!(
        output.status.success() && stdout.contains("1 passed"),
        "worker replacement child failed: {stdout} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

#[path = "worker_properties.rs"]
mod properties;
