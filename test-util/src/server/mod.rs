//! Test server harness used by integration suites.
//!
//! Provides helpers to launch the `mxd` server binary with either the `SQLite` or
//! `PostgreSQL` backend, monitor readiness, and tear it down once tests complete.

use std::{
    ffi::OsString,
    net::SocketAddr,
    path::Path,
    process::{Child, Command, Stdio},
};

mod env;
mod launch;
mod readiness;
mod target;

use anyhow::Context;
pub use env::{DbUrl, ManifestPath};
use launch::launch_server_process;
#[cfg(unix)]
use nix::{
    sys::signal::{Signal, kill},
    unistd::Pid,
};
use readiness::wait_for_server;
use target::ServerTarget;
use tempfile::TempDir;

use crate::AnyError;
#[cfg(feature = "postgres")]
use crate::postgres::PostgresTestDb;

const DEFAULT_BIND_HOST: &str = "127.0.0.1";
const TEST_BIND_HOST_ENV: &str = "MXD_TEST_BIND_HOST";

#[cfg(not(any(feature = "sqlite", feature = "postgres")))]
compile_error!("Either feature 'sqlite' or 'postgres' must be enabled");

// NOTE: The mutual exclusion of sqlite/postgres is NOT enforced at compile time
// when `--all-features` is used (e.g., by `make lint`). The `#[cfg(...)]` guards
// on `setup_sqlite` and the postgres launch path ensure correct behaviour at
// runtime. This design allows the crate to pass workspace-wide clippy checks.
#[expect(
    clippy::missing_const_for_fn,
    reason = "inline hint for call-site cfg guards; const not needed"
)]
#[inline]
fn ensure_single_backend() {
    // Intentionally empty - cfg guards handle feature selection at compile time
}

/// Creates a temporary `SQLite` database at `temp/mxd.db`, runs the provided
/// setup callback with its URL, and returns that URL on success. The callback
/// must implement `FnOnce(&DbUrl) -> Result<(), AnyError>`. Returns an error if
/// the path is not valid UTF-8 or if the callback fails.
#[cfg(all(feature = "sqlite", not(feature = "postgres")))]
fn setup_sqlite<F>(temp: &TempDir, setup: F) -> Result<DbUrl, AnyError>
where
    F: FnOnce(&DbUrl) -> Result<(), AnyError>,
{
    let path = temp.path().join("mxd.db");
    let path_str = path
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("database path is not valid UTF-8"))?;
    let url = DbUrl::from(path_str);
    setup(&url)?;
    Ok(url)
}

/// Execute only the file selected before database setup.
fn build_server_command(target: &ServerTarget, addr: SocketAddr, db_url: &DbUrl) -> Command {
    let mut cmd = Command::new(target.binary());
    cmd.arg("--bind");
    cmd.arg(addr.to_string());
    cmd.arg("--database");
    cmd.arg(db_url.as_str());
    cmd.stdout(Stdio::piped()).stderr(Stdio::inherit());
    cmd
}

fn resolve_bind_host() -> Result<String, AnyError> {
    let value =
        std::env::var_os(TEST_BIND_HOST_ENV).unwrap_or_else(|| OsString::from(DEFAULT_BIND_HOST));
    value
        .into_string()
        .map_err(|_| anyhow::anyhow!("{TEST_BIND_HOST_ENV} must be valid UTF-8"))
}

/// Integration test server wrapper that spawns the `mxd` process with the
/// selected backend, waits for readiness, and tears it down automatically on
/// drop.
pub struct TestServer {
    child: Child,
    port: u16,
    bind_addr: SocketAddr,
    db_url: DbUrl,
    /// Held so the test database outlives the server; dropping it drops the
    /// database.
    #[cfg(feature = "postgres")]
    _db: PostgresTestDb,
    temp_dir: Option<TempDir>,
}

impl TestServer {
    /// Launches a server with the default (empty) setup, returning an error if
    /// the database or server cannot be initialized or readiness times out (ten
    /// seconds).
    ///
    /// # Errors
    ///
    /// Returns an error if database or server initialization fails.
    pub fn start(manifest_path: impl Into<ManifestPath>) -> Result<Self, AnyError> {
        Self::start_with_setup(manifest_path, |_| Ok(()))
    }

    /// Launches a server and runs the setup callback with the database URL
    /// before starting, useful for seeding data or running migrations; returns
    /// an error if setup, database initialization, or launch fails.
    ///
    /// # Errors
    ///
    /// Returns an error if setup, database initialization, or launch fails.
    pub fn start_with_setup<F>(
        manifest_path: impl Into<ManifestPath>,
        setup: F,
    ) -> Result<Self, AnyError>
    where
        F: FnOnce(&DbUrl) -> Result<(), AnyError>,
    {
        Self::start_with_binary_and_setup(manifest_path, None, setup)
    }

    /// Launches a server from the prebuilt binary at `binary`, running the
    /// setup callback with the database URL before starting.
    ///
    /// The binary is an argument, so no test changes the process environment to
    /// say which server to run, and concurrent tests do not queue behind a
    /// lock. Only an omitted path consults Cargo's binary environment.
    /// The manifest argument is retained for compatibility and is ignored.
    ///
    /// # Errors
    ///
    /// Returns an error if setup, database initialization, or launch fails.
    pub fn start_with_binary_and_setup<F>(
        _manifest_path: impl Into<ManifestPath>,
        binary: Option<&Path>,
        setup: F,
    ) -> Result<Self, AnyError>
    where
        F: FnOnce(&DbUrl) -> Result<(), AnyError>,
    {
        let target = ServerTarget::new(binary, || std::env::var_os(env::SERVER_BINARY_ENV))
            .context(target::BUILD_GUIDANCE)?;
        Self::start_target(&target, setup)
    }

    fn start_target<F>(target: &ServerTarget, setup: F) -> Result<Self, AnyError>
    where
        F: FnOnce(&DbUrl) -> Result<(), AnyError>,
    {
        let bind_host = resolve_bind_host()?;
        ensure_single_backend();
        #[cfg(all(feature = "sqlite", not(feature = "postgres")))]
        {
            let temp = TempDir::new()?;
            let db_url = setup_sqlite(&temp, setup)?;
            Self::launch_with(
                target,
                &bind_host,
                db_url,
                move |child, bind_addr, db_url_value| Self {
                    child,
                    port: bind_addr.port(),
                    bind_addr,
                    db_url: db_url_value,
                    temp_dir: Some(temp),
                },
            )
        }

        #[cfg(feature = "postgres")]
        {
            let db = crate::postgres::PostgresTestDb::new()?;
            let db_url = DbUrl::from(db.url.as_ref());
            setup(&db_url)?;
            Self::launch_with(
                target,
                &bind_host,
                db_url,
                move |child, bind_addr, db_url_value| Self {
                    child,
                    port: bind_addr.port(),
                    bind_addr,
                    db_url: db_url_value,
                    _db: db,
                    temp_dir: None,
                },
            )
        }
    }

    fn launch_with<F>(
        target: &ServerTarget,
        bind_host: &str,
        db_url: DbUrl,
        build_self: F,
    ) -> Result<Self, AnyError>
    where
        F: FnOnce(Child, SocketAddr, DbUrl) -> Self,
    {
        let (child, bind_addr) = launch_server_process(target, bind_host, &db_url)?;
        Ok(build_self(child, bind_addr, db_url))
    }

    /// Returns the ephemeral port on which the server is listening.
    #[must_use]
    pub const fn port(&self) -> u16 { self.port }

    /// Returns the database URL used by the server.
    #[must_use]
    pub const fn db_url(&self) -> &DbUrl { &self.db_url }

    /// Returns the bind address used by the server.
    #[must_use]
    pub const fn bind_addr(&self) -> SocketAddr { self.bind_addr }

    /// Returns the temporary directory holding the `SQLite` database, if
    /// applicable. Returns `None` when using `PostgreSQL`.
    #[must_use]
    pub const fn temp_dir(&self) -> Option<&TempDir> { self.temp_dir.as_ref() }
}

impl Drop for TestServer {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "best-effort cleanup; Drop cannot propagate errors"
    )]
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            #[expect(
                clippy::cast_possible_wrap,
                reason = "process IDs won't exceed i32::MAX on supported platforms"
            )]
            let _ = kill(Pid::from_raw(self.child.id() as i32), Signal::SIGTERM);
        }
        #[cfg(not(unix))]
        {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}
