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
    let home = env::home_dir().ok_or_else(|| anyhow::anyhow!("missing home directory"))?;
    let relative = Path::new(".cache/mxd/pgtestkit")
        .join(&release.version)
        .join(target);
    Dir::open_ambient_dir(&home, ambient_authority())?.create_dir_all(&relative)?;
    let worker = publish(&source, &home.join(relative))?;
    verify_worker_file(&worker, target, &release)?;
    std::path::absolute(worker)?
        .into_os_string()
        .into_string()
        .map_err(|_| anyhow::anyhow!("pg_worker path is not UTF-8"))
}

/// Supply the verified executable explicitly so discovery cannot run again.
pub(in crate::postgres) fn verified_config() -> anyhow::Result<TestBootstrapConfig> {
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
