//! Test server harness used by integration suites.
//!
//! Provides helpers to launch the `mxd` server binary with either the `SQLite` or
//! `PostgreSQL` backend, monitor readiness, and tear it down once tests complete.

use std::{
    ffi::OsString,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener},
    path::PathBuf,
    process::{Child, Command, Stdio},
};

mod binary;
mod env;
mod readiness;

use binary::resolve_server_binary;
pub use env::{DbUrl, ManifestPath, ensure_server_binary_env, with_env_var};
#[cfg(unix)]
use nix::{
    sys::signal::{Signal, kill},
    unistd::Pid,
};
use readiness::wait_for_server;
use tempfile::TempDir;
use tracing::{debug, info, warn};

use crate::AnyError;
#[cfg(feature = "postgres")]
use crate::postgres::PostgresTestDb;

/// Name of the server binary to use for integration tests.
///
/// The wireframe server (`mxd-wireframe-server`) is the default, as it provides
/// the production-ready transport layer implementation.
const SERVER_BINARY_NAME: &str = "mxd-wireframe-server";
const DEFAULT_BIND_HOST: &str = "127.0.0.1";
const TEST_BIND_HOST_ENV: &str = "MXD_TEST_BIND_HOST";
const MAX_SERVER_LAUNCH_ATTEMPTS: u8 = 3;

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

/// Constructs the base `cargo run` command for launching the server with the
/// requested manifest, bind address, and database URL, enabling the active backend.
fn build_server_command(manifest_path: &ManifestPath, addr: SocketAddr, db_url: &DbUrl) -> Command {
    if let Some(bin) = resolve_server_binary() {
        return server_binary_command(bin, addr, db_url);
    }
    debug!("falling back to cargo run");
    cargo_run_command(manifest_path, addr, db_url)
}

/// Builds a command that executes an already-built wireframe server binary bound
/// to the requested address and database URL, bypassing `cargo run` entirely.
fn server_binary_command(bin: PathBuf, addr: SocketAddr, db_url: &DbUrl) -> Command {
    let mut cmd = Command::new(bin);
    cmd.arg("--bind");
    cmd.arg(addr.to_string());
    cmd.arg("--database");
    cmd.arg(db_url.as_str());
    cmd.stdout(Stdio::piped()).stderr(Stdio::inherit());
    cmd
}

/// Produces a `cargo run` invocation tailored to the active backend, falling
/// back to this path when no prebuilt binary is available.
fn cargo_run_command(manifest_path: &ManifestPath, addr: SocketAddr, db_url: &DbUrl) -> Command {
    let cargo: OsString = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let mut cmd = Command::new(cargo);
    cmd.arg("run");
    // Always use --no-default-features and explicitly specify required features
    // to ensure the binary is built with the same feature set as the tests.
    cmd.arg("--no-default-features");
    #[cfg(feature = "postgres")]
    {
        cmd.args(["--features", "postgres"]);
    }
    #[cfg(feature = "sqlite")]
    {
        // Keep sqlite builds aligned with default features: the root `toml`
        // feature forwards TOML parsing to OrthoConfig and `cli-defs`, so pass
        // it explicitly to ensure the server has the same configuration path.
        cmd.args(["--features", "sqlite,toml"]);
    }
    // Ensure the server binary matches the feature set used by tests so Cargo
    // does not trigger a costly rebuild when the harness falls back to
    // `cargo run` (for example when the prebuilt binary is unavailable).
    cmd.args(["--features", "test-support"]);
    cmd.args([
        "--bin",
        SERVER_BINARY_NAME,
        "--manifest-path",
        manifest_path.as_str(),
        "--quiet",
        "--",
        "--bind",
        &addr.to_string(),
        "--database",
        db_url.as_str(),
    ])
    .stdout(Stdio::piped())
    .stderr(Stdio::inherit());
    cmd
}

fn resolve_bind_host() -> Result<String, AnyError> {
    let value =
        std::env::var_os(TEST_BIND_HOST_ENV).unwrap_or_else(|| OsString::from(DEFAULT_BIND_HOST));
    value
        .into_string()
        .map_err(|_| anyhow::anyhow!("{TEST_BIND_HOST_ENV} must be valid UTF-8"))
}

/// Spawns the configured server process on an ephemeral port and waits for the
/// socket to accept connections before returning the child handle and chosen
/// port.
///
/// The ephemeral port and its readiness address come from
/// [`reserve_ephemeral_addr`] and [`loopback_for_unspecified`]; keeping that
/// address arithmetic out of this function leaves it a single
/// readiness-and-retry loop rather than two separated complexity clusters.
#[expect(
    clippy::cognitive_complexity,
    reason = "process spawning with cleanup on failure has inherent complexity"
)]
#[expect(
    clippy::let_underscore_must_use,
    reason = "best-effort cleanup; error already being propagated"
)]
fn launch_server_process(
    manifest_path: &ManifestPath,
    bind_host: &str,
    db_url: &DbUrl,
) -> Result<(Child, SocketAddr), AnyError> {
    for attempt in 1..=MAX_SERVER_LAUNCH_ATTEMPTS {
        let addr = reserve_ephemeral_addr(bind_host)?;
        let readiness_addr = loopback_for_unspecified(addr);

        info!(
            port = addr.port(),
            db_url = %db_url,
            attempt,
            "launching server"
        );
        let mut child = build_server_command(manifest_path, addr, db_url).spawn()?;
        debug!("spawned server process, waiting for readiness");
        match wait_for_server(&mut child, readiness_addr) {
            Ok(()) => {
                info!(port = addr.port(), attempt, "server ready");
                return Ok((child, addr));
            }
            Err(error) => {
                warn!(error = %error, attempt, "wait_for_server failed");
                let _ = child.kill();
                let _ = child.wait();
                if attempt == MAX_SERVER_LAUNCH_ATTEMPTS {
                    return Err(error);
                }
                warn!(
                    attempt,
                    max_attempts = MAX_SERVER_LAUNCH_ATTEMPTS,
                    "retrying server launch after readiness failure"
                );
            }
        }
    }
    Err(anyhow::anyhow!(
        "exhausted server launch attempts without readiness success"
    ))
}

/// Bind an ephemeral port on `bind_host` to reserve it, then release it.
///
/// The address is returned so the server can be told to bind the same port. The
/// socket is dropped before the caller spawns the server, which is what lets the
/// server claim the port; the brief gap is why the launch is retried.
fn reserve_ephemeral_addr(bind_host: &str) -> Result<SocketAddr, AnyError> {
    let socket = TcpListener::bind((bind_host, 0))?;
    let addr = socket.local_addr()?;
    drop(socket);
    Ok(addr)
}

/// Map an unspecified bind address onto the loopback a client should dial.
///
/// A server bound to `0.0.0.0` or `::` is reachable locally only through the
/// matching loopback address, so readiness checks must use that instead of the
/// unspecified address, which cannot be connected to. A concrete address is
/// returned unchanged.
const fn loopback_for_unspecified(addr: SocketAddr) -> SocketAddr {
    let port = addr.port();
    let ip = match addr.ip() {
        IpAddr::V4(ip) => dialable_v4(ip),
        IpAddr::V6(ip) => dialable_v6(ip),
    };
    SocketAddr::new(ip, port)
}

/// Return `ip` itself when concrete, or loopback when it is unspecified.
const fn dialable_v4(ip: Ipv4Addr) -> IpAddr {
    if ip.is_unspecified() {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    } else {
        IpAddr::V4(ip)
    }
}

/// Return `ip` itself when concrete, or loopback when it is unspecified.
const fn dialable_v6(ip: Ipv6Addr) -> IpAddr {
    if ip.is_unspecified() {
        IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
        IpAddr::V6(ip)
    }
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
    #[expect(clippy::shadow_reuse, reason = "standard Into pattern")]
    pub fn start_with_setup<F>(
        manifest_path: impl Into<ManifestPath>,
        setup: F,
    ) -> Result<Self, AnyError>
    where
        F: FnOnce(&DbUrl) -> Result<(), AnyError>,
    {
        let manifest_path = manifest_path.into();
        let bind_host = resolve_bind_host()?;
        ensure_single_backend();
        #[cfg(all(feature = "sqlite", not(feature = "postgres")))]
        {
            let temp = TempDir::new()?;
            let db_url = setup_sqlite(&temp, setup)?;
            Self::launch_with(
                &manifest_path,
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
                &manifest_path,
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
        manifest_path: &ManifestPath,
        bind_host: &str,
        db_url: DbUrl,
        build_self: F,
    ) -> Result<Self, AnyError>
    where
        F: FnOnce(Child, SocketAddr, DbUrl) -> Self,
    {
        let (child, bind_addr) = launch_server_process(manifest_path, bind_host, &db_url)?;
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
