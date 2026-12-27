//! Helpers for wireframe routing BDD integration tests.

use std::any::Any;

// The lint feature enables combined sqlite/postgres builds for full static
// analysis coverage, so only enforce exclusivity outside lint runs.
#[cfg(all(feature = "sqlite", feature = "postgres", not(feature = "lint")))]
compile_error!("Choose either sqlite or postgres, not both");

use anyhow::Context as _;
use mxd::db::{DbPool, establish_pool};
#[cfg(feature = "sqlite")]
use tempfile::TempDir;
use tokio::runtime::Runtime;

#[cfg(feature = "postgres")]
use crate::postgres::PostgresTestDb;
use crate::{AnyError, DatabaseUrl};

/// Fixture database setup function signature.
pub type SetupFn = fn(DatabaseUrl) -> Result<(), AnyError>;

/// Holds a database pool and the guard needed to keep the database alive.
pub struct TestDb {
    /// The pool keeps the fixture database available to callers.
    pool: DbPool,
    /// The guard keeps the SQLite file alive for the pool lifetime.
    #[cfg(feature = "sqlite")]
    _temp_dir: TempDir,
    /// Keep the PostgreSQL database alive for the lifetime of the pool.
    #[cfg(feature = "postgres")]
    _postgres: PostgresTestDb,
}

impl TestDb {
    /// Clone the underlying database pool.
    #[must_use]
    pub fn pool(&self) -> DbPool { self.pool.clone() }
}

/// Create an isolated SQLite file and its connection URL.
#[cfg(all(feature = "sqlite", not(feature = "postgres")))]
fn sqlite_temp_dir_and_url() -> Result<(TempDir, DatabaseUrl), AnyError> {
    let temp_dir = TempDir::new()?;
    let path = temp_dir.path().join("mxd.db");
    let db_url_str = path
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("database path is not valid UTF-8"))?;
    let db_url = DatabaseUrl::from(db_url_str);
    Ok((temp_dir, db_url))
}

/// Wrap the pool with the guard that owns the database file.
#[cfg(all(feature = "sqlite", not(feature = "postgres")))]
const fn sqlite_test_db(pool: DbPool, temp_dir: TempDir) -> TestDb {
    TestDb {
        pool,
        _temp_dir: temp_dir,
    }
}

/// Pair a pool with its PostgreSQL database guard.
#[cfg(all(feature = "postgres", not(feature = "sqlite")))]
const fn postgres_test_db(pool: DbPool, db: PostgresTestDb) -> TestDb {
    TestDb {
        pool,
        _postgres: db,
    }
}

/// Convert supported panic payloads to readable text for setup failures.
fn panic_payload_to_string(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<String>() {
        return message.clone();
    }
    if let Some(message) = payload.downcast_ref::<&str>() {
        return (*message).to_owned();
    }
    "non-string panic payload".to_owned()
}

/// Run database setup on a helper thread when the caller already has a runtime.
async fn run_setup_fn(
    setup: SetupFn,
    db_url: DatabaseUrl,
    setup_context: &'static str,
    join_context: &'static str,
) -> Result<(), AnyError> {
    if tokio::runtime::Handle::try_current().is_ok() {
        let (result_tx, result_rx) = tokio::sync::oneshot::channel::<Result<(), AnyError>>();
        std::thread::spawn(move || {
            let setup_result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| setup(db_url)))
                    .map_err(|payload| {
                        anyhow::anyhow!(
                            "setup function panicked: {}",
                            panic_payload_to_string(payload.as_ref())
                        )
                    })
                    .and_then(|result| result);
            let _send_result = result_tx.send(setup_result);
        });
        result_rx
            .await
            .context(join_context)?
            .context(setup_context)?;
    } else {
        setup(db_url).context(setup_context)?;
    }
    Ok(())
}

/// Failure messages naming the backend a test database was built on.
#[cfg(any(feature = "sqlite", feature = "postgres"))]
struct BackendContext {
    /// Carry backend-specific context for fixture and pool failures.
    setup: &'static str,
    /// Describe failure to execute the database setup callback.
    join: &'static str,
    /// Describe failure to receive setup from the helper thread.
    pool: &'static str,
}

/// Run the fixture setup against a database, then open a pool on it.
///
/// # Errors
///
/// Returns the setup failure, or the pool failure, under the backend's
/// message.
#[cfg(any(feature = "sqlite", feature = "postgres"))]
async fn prepare_pool(
    setup: SetupFn,
    db_url: DatabaseUrl,
    context: &BackendContext,
) -> Result<DbPool, AnyError> {
    run_setup_fn(setup, db_url.clone(), context.setup, context.join).await?;
    establish_pool(db_url.as_str()).await.context(context.pool)
}

/// Messages attach backend identity to setup and pool errors.
#[cfg(all(feature = "sqlite", not(feature = "postgres")))]
const SQLITE: BackendContext = BackendContext {
    setup: "failed to run SQLite test database setup",
    join: "failed to receive SQLite setup result",
    pool: "failed to establish SQLite connection pool",
};

/// Use these messages when preparing a PostgreSQL-backed fixture.
#[cfg(all(feature = "postgres", not(feature = "sqlite")))]
const POSTGRES: BackendContext = BackendContext {
    setup: "failed to run Postgres test database setup",
    join: "failed to receive Postgres setup result",
    pool: "failed to establish Postgres connection pool",
};

/// Run setup outside an active runtime before opening the pool.
#[cfg(all(feature = "sqlite", not(feature = "postgres")))]
async fn build_sqlite_test_db_async(setup: SetupFn) -> Result<Option<TestDb>, AnyError> {
    let (temp_dir, db_url) = sqlite_temp_dir_and_url()?;
    let pool = prepare_pool(setup, db_url, &SQLITE).await?;
    Ok(Some(sqlite_test_db(pool, temp_dir)))
}

/// Create the pool while retaining ownership of the PostgreSQL fixture.
#[cfg(all(feature = "postgres", not(feature = "sqlite")))]
async fn build_postgres_test_db_async(setup: SetupFn) -> Result<Option<TestDb>, AnyError> {
    let db = PostgresTestDb::new_async().await?;
    let pool = prepare_pool(setup, DatabaseUrl::from(db.url.as_ref()), &POSTGRES).await?;
    Ok(Some(postgres_test_db(pool, db)))
}

/// Select the fixture constructor for the compiled database backend.
macro_rules! dispatch_by_backend {
    ($sqlite_expr:expr, $postgres_expr:expr, $fallback:block) => {{
        #[cfg(all(feature = "sqlite", not(feature = "postgres")))]
        {
            return $sqlite_expr;
        }

        #[cfg(all(feature = "postgres", not(feature = "sqlite")))]
        {
            return $postgres_expr;
        }

        #[cfg(not(any(feature = "sqlite", feature = "postgres")))]
        $fallback
    }};
}

/// Build a test database, returning `None` when no backend is compiled in.
///
/// # Errors
///
/// Returns any error raised while creating the database or connection pool.
pub async fn build_test_db_async(setup: SetupFn) -> Result<Option<TestDb>, AnyError> {
    dispatch_by_backend!(
        build_sqlite_test_db_async(setup).await,
        build_postgres_test_db_async(setup).await,
        {
            let _ = setup;
            Ok(None)
        }
    )
}

/// Build a test database, returning `None` when no backend is compiled in.
///
/// # Errors
///
/// Returns any error raised while creating the database or connection pool.
pub fn build_test_db(rt: &Runtime, setup: SetupFn) -> Result<Option<TestDb>, AnyError> {
    rt.block_on(build_test_db_async(setup))
}
