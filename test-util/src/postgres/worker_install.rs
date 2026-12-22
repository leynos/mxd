//! Publish verified workers for pgtestkit without replacing live executables.

use std::{
    env,
    io,
    path::{Path, PathBuf},
};

use cap_std::{ambient_authority, fs::Dir};
use pgtestkit::{PgEnvCfg, TestBootstrapConfig};

use super::{
    PINNED_CHECKSUMS,
    WORKER_BINARY_NAME,
    host_target,
    parse_pinned_release,
    process_worker_path,
    verify_worker_file,
};
use crate::fixture_fs;

/// Publish a complete executable or leave the winning install untouched.
/// Callers must verify the destination even when another process won.
fn publish(source: &Path, directory: &Path) -> io::Result<PathBuf> {
    let destination = directory.join(WORKER_BINARY_NAME);
    if destination.try_exists()? {
        return Ok(destination);
    }
    let staging = tempfile::NamedTempFile::new_in(directory)?.into_temp_path();
    fixture_fs::write_executable(&staging, &fixture_fs::read_bytes(source)?)?;
    match staging.persist_noclobber(&destination) {
        Ok(()) => Ok(destination),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => Ok(destination),
        Err(error) => Err(error.error),
    }
}

/// Inputs captured at the process boundary. Tests can supply a private root.
struct WorkerInputs {
    source: PathBuf,
    base: PathBuf,
    privileged: bool,
    config: TestBootstrapConfig,
}

impl WorkerInputs {
    fn from_process() -> anyhow::Result<Self> {
        validate_backend(env::var_os("PG_TEST_BACKEND").as_deref())?;
        let source = process_worker_path()?;
        let privileged = nix::unistd::Uid::effective().is_root();
        let base = if privileged {
            PathBuf::from("/var/cache")
        } else {
            env::home_dir().ok_or_else(|| anyhow::anyhow!("missing home directory"))?
        };
        let mut config = TestBootstrapConfig::new(PgEnvCfg::load()?);
        if let Some(value) = env::var_os("PG_SHUTDOWN_TIMEOUT_SECS") {
            let text = value
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("invalid shutdown timeout"))?;
            config =
                config.with_shutdown_timeout(std::time::Duration::from_secs(text.trim().parse()?));
        }
        Ok(Self {
            source,
            base,
            privileged,
            config,
        })
    }
}

/// A snapshot of the selected paths, never a cached verification result.
struct WorkerPlan {
    inputs: WorkerInputs,
    release: super::PinnedRelease,
    target: &'static str,
    directory: PathBuf,
}

impl WorkerPlan {
    fn new(inputs: WorkerInputs, release: super::PinnedRelease, target: &'static str) -> Self {
        let prefix = if inputs.privileged {
            "mxd-pgtestkit"
        } else {
            ".cache/mxd/pgtestkit"
        };
        let directory = Path::new(prefix).join(&release.version).join(target);
        Self {
            inputs,
            release,
            target,
            directory,
        }
    }

    /// Publish once when missing. A conflicting installation is never repaired in place.
    fn provision(&self) -> anyhow::Result<()> {
        verify_worker_file(&self.inputs.source, self.target, &self.release)?;
        let directory = self.inputs.base.join(&self.directory);
        let parent = Dir::open_ambient_dir(&self.inputs.base, ambient_authority())?;
        if self.inputs.privileged {
            create_cache_tree(parent, &self.directory, 0)?;
        } else if !directory.try_exists()? {
            parent.create_dir_all(&self.directory)?;
        }
        publish(&self.inputs.source, &directory)?;
        Ok(())
    }

    /// Verify both paths without creating files or changing permissions.
    fn verified_config(&self) -> anyhow::Result<TestBootstrapConfig> {
        verify_worker_file(&self.inputs.source, self.target, &self.release)?;
        let worker = self
            .inputs
            .base
            .join(&self.directory)
            .join(WORKER_BINARY_NAME);
        verify_worker_file(&worker, self.target, &self.release)?;
        let absolute = std::path::absolute(worker)?;
        let path = absolute
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("pg_worker path is not UTF-8"))?;
        Ok(self.inputs.config.clone().with_worker_binary(path))
    }
}

/// Refuse unsafe existing entries before granting traversal to the worker.
fn create_cache_tree(mut parent: Dir, directory: &Path, owner: u32) -> anyhow::Result<()> {
    use cap_std::fs::{DirBuilder, DirBuilderExt, MetadataExt, Permissions, PermissionsExt};

    // A group-friendly umask must not make a new directory fail our own check.
    let mut builder = DirBuilder::new();
    builder.mode(0o755);
    for name in directory {
        if let Err(error) = parent.create_dir_with(name, &builder)
            && error.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(error.into());
        }
        let metadata = parent.symlink_metadata(name)?;
        anyhow::ensure!(
            metadata.is_dir() && metadata.uid() == owner && metadata.mode() & 0o022 == 0,
            "expected a root-owned pgtestkit cache directory without group or public write access"
        );
        if metadata.mode() & 0o777 != 0o755 {
            parent.set_permissions(name, Permissions::from_mode(0o755))?;
        }
        parent = parent.open_dir(name)?;
    }
    Ok(())
}

/// Provision at lifecycle entry and return a read-only check for each attempt.
pub(in crate::postgres) fn provision_worker()
-> anyhow::Result<impl Fn() -> anyhow::Result<TestBootstrapConfig>> {
    let inputs = WorkerInputs::from_process()?;
    let release =
        parse_pinned_release(PINNED_CHECKSUMS).map_err(super::WorkerVerificationError::Manifest)?;
    let target = host_target().ok_or(super::WorkerVerificationError::UnsupportedHost {
        os: env::consts::OS,
        arch: env::consts::ARCH,
    })?;
    let plan = WorkerPlan::new(inputs, release, target);
    plan.provision()?;
    Ok(move || plan.verified_config())
}

/// Preserve the pinned release's backend selection rules before provisioning.
fn validate_backend(value: Option<&std::ffi::OsStr>) -> anyhow::Result<()> {
    let backend = value.unwrap_or_default().to_string_lossy();
    anyhow::ensure!(
        matches!(backend.trim(), "" | "postgresql_embedded"),
        "SKIP-TEST-CLUSTER: unsupported PG_TEST_BACKEND, expected postgresql_embedded"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Exercise no-clobber publication independently of installation state.

    use super::{fixture_fs, publish};

    #[rstest::rstest]
    #[case(None, true)]
    #[case(Some("  "), true)]
    #[case(Some(" postgresql_embedded "), true)]
    #[case(Some("sqlite"), false)]
    fn backend_selection_matches_ambient_bootstrap(
        #[case] value: Option<&str>,
        #[case] accepted: bool,
    ) {
        let result = super::validate_backend(value.map(std::ffi::OsStr::new));
        assert_eq!(
            result.is_ok(),
            accepted,
            "unexpected backend outcome for {value:?}"
        );
    }

    /// Exercise a permissive umask in a child without changing the test runner.
    #[test]
    fn cache_tree_respects_the_creation_mode() -> anyhow::Result<()> {
        use cap_std::fs::{Dir, Permissions, PermissionsExt};
        const CHILD: &str = "MXD_CACHE_MODE_CHILD";
        if std::env::var_os(CHILD).is_some() {
            let temporary = tempfile::tempdir()?;
            let parent = Dir::open_ambient_dir(temporary.path(), super::ambient_authority())?;
            let owner = nix::unistd::Uid::effective().as_raw();
            let path = std::path::Path::new("release/target");
            super::create_cache_tree(parent.try_clone()?, path, owner)?;
            parent.set_permissions(path, Permissions::from_mode(0o775))?;
            let result = super::create_cache_tree(parent, path, owner);
            anyhow::ensure!(result.is_err(), "unsafe existing directory was accepted");
            return Ok(());
        }
        let output = crate::subprocess::output_with_timeout(
            std::process::Command::new("sh")
                .args([
                    "-c",
                    r#"umask 0002 && exec "$1" cache_tree_respects_the_creation_mode"#,
                    "sh",
                ])
                .arg(std::env::current_exe()?)
                .env(CHILD, "1"),
            std::time::Duration::from_secs(60),
            "worker cache mode check",
        )?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        anyhow::ensure!(
            output.status.success() && stdout.contains("1 passed"),
            "cache mode child failed: {stdout} {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    }

    /// The constructor must not rediscover a worker from the search path.
    #[test]
    fn bootstrap_receives_the_verified_versioned_worker() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let base = directory.path();
        let source = base.join("source");
        fixture_fs::write_executable(&source, b"abc")?;
        let inputs = super::WorkerInputs {
            base: base.to_owned(),
            source,
            privileged: false,
            config: pgtestkit::TestBootstrapConfig::new(pgtestkit::PgEnvCfg::default()),
        };
        let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let manifest = format!("version 0.9.0\ntest {digest} {digest}");
        let release = super::parse_pinned_release(&manifest).map_err(anyhow::Error::msg)?;
        let plan = super::WorkerPlan::new(inputs, release, "test");
        let expected = base
            .join(".cache/mxd/pgtestkit/0.9.0/test")
            .join(super::WORKER_BINARY_NAME);
        anyhow::ensure!(
            plan.verified_config().is_err() && !base.join(".cache").try_exists()?,
            "read-only check provisioned a missing worker"
        );
        plan.provision()?;
        let config = plan.verified_config()?;
        anyhow::ensure!(
            config.worker_binary().map(|p| p.as_std_path()) == Some(expected.as_path()),
            "bootstrap did not select the verified copy"
        );
        fixture_fs::write_executable(&expected, b"conflict")?;
        plan.provision()?;
        anyhow::ensure!(
            plan.verified_config().is_err() && fixture_fs::read_bytes(&expected)? == b"conflict",
            "conflicting worker must be rejected and left untouched"
        );
        Ok(())
    }

    #[test]
    fn repeat_provisioning_preserves_the_live_file() -> anyhow::Result<()> {
        let directory = tempfile::tempdir()?;
        let source = directory.path().join("source");
        fixture_fs::write_executable(&source, b"first")?;
        let live = publish(&source, directory.path())?;
        fixture_fs::write_executable(&source, b"second")?;
        let again = publish(&source, directory.path())?;
        anyhow::ensure!(
            again == live && fixture_fs::read_bytes(&live)? == b"first",
            "repeat provisioning changed the live worker"
        );
        Ok(())
    }
}
