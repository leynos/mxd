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

/// Root drops to nobody before exec, so its home cannot host the live worker.
fn install_directory(version: &str, target: &str) -> anyhow::Result<PathBuf> {
    let relative = Path::new(version).join(target);
    if nix::unistd::Uid::effective().is_root() {
        return root_install_directory(&relative);
    }
    let home = env::home_dir().ok_or_else(|| anyhow::anyhow!("missing home directory"))?;
    let directory = Path::new(".cache/mxd/pgtestkit").join(relative);
    Dir::open_ambient_dir(&home, ambient_authority())?.create_dir_all(&directory)?;
    Ok(home.join(directory))
}

/// Give the execution user traversal rights only within the managed cache.
fn root_install_directory(relative: &Path) -> anyhow::Result<PathBuf> {
    let base = Path::new("/var/cache");
    let directory = Path::new("mxd-pgtestkit").join(relative);
    let parent = Dir::open_ambient_dir(base, ambient_authority())?;
    create_cache_tree(parent, &directory, 0)?;
    Ok(base.join(directory))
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
        parent.set_permissions(name, Permissions::from_mode(0o755))?;
        parent = parent.open_dir(name)?;
    }
    Ok(())
}

/// Resolve and verify the source and the actual path passed to pgtestkit.
fn installed_worker() -> anyhow::Result<String> {
    let release =
        parse_pinned_release(PINNED_CHECKSUMS).map_err(super::WorkerVerificationError::Manifest)?;
    let target = host_target().ok_or(super::WorkerVerificationError::UnsupportedHost {
        os: env::consts::OS,
        arch: env::consts::ARCH,
    })?;
    let source = process_worker_path()?;
    verify_worker_file(&source, target, &release)?;
    let directory = install_directory(&release.version, target)?;
    let worker = publish(&source, &directory)?;
    verify_worker_file(&worker, target, &release)?;
    std::path::absolute(worker)?
        .into_os_string()
        .into_string()
        .map_err(|_| anyhow::anyhow!("pg_worker path is not UTF-8"))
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

/// Supply the verified executable explicitly so discovery cannot run again.
pub(in crate::postgres) fn verified_config() -> anyhow::Result<TestBootstrapConfig> {
    // Explicit constructors bypass pgtestkit's ambient backend validation.
    validate_backend(env::var_os("PG_TEST_BACKEND").as_deref())?;
    let worker = installed_worker()?;
    let config = TestBootstrapConfig::new(PgEnvCfg::load()?).with_worker_binary(worker);
    // Explicit bootstrap skips the ambient shutdown option. Keep its semantics.
    match env::var("PG_SHUTDOWN_TIMEOUT_SECS") {
        Ok(value) => {
            Ok(config.with_shutdown_timeout(std::time::Duration::from_secs(value.trim().parse()?)))
        }
        Err(env::VarError::NotPresent) => Ok(config),
        Err(error) => Err(error.into()),
    }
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
        let output = std::process::Command::new("sh")
            .args([
                "-c",
                r#"umask 0002 && exec "$1" cache_tree_respects_the_creation_mode"#,
                "sh",
            ])
            .arg(std::env::current_exe()?)
            .env(CHILD, "1")
            .output()?;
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
        let config = super::verified_config()?;
        let path = config
            .worker_binary()
            .ok_or_else(|| anyhow::anyhow!("no explicit worker"))?;
        let release =
            super::parse_pinned_release(super::PINNED_CHECKSUMS).map_err(anyhow::Error::msg)?;
        let target = super::host_target().ok_or_else(|| anyhow::anyhow!("unsupported host"))?;
        let suffix = std::path::Path::new(&release.version)
            .join(target)
            .join(super::WORKER_BINARY_NAME);
        anyhow::ensure!(
            path.is_absolute() && path.as_std_path().ends_with(suffix),
            "worker must use an absolute versioned path: {path}"
        );
        super::verify_worker_file(path.as_std_path(), target, &release)?;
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
