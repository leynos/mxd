//! Embedded `PostgreSQL` cluster lifecycle helpers for integration tests.

use std::{
    error::Error as StdError,
    future::Future,
    time::{Duration, Instant},
};

use eyre::eyre;
use futures_util::FutureExt;
use pgtestkit::{BootstrapResult as PgBootstrapResult, ClusterGuard, ClusterHandle, TestCluster};

use super::common::{
    DatabaseName,
    DatabaseUrl,
    drop_database,
    generate_db_name,
    migration_template_name,
};

/// Verifies the selected worker before a cluster lifecycle starts.
///
/// Raw Cargo invocations bypass the Makefile preflight, so the harness repeats
/// the pinned-release check before bootstrapping. The binary can change
/// between starts, even when its path stays the same.
fn verify_worker_for_cluster() -> Result<(), EmbeddedPgError> {
    super::worker::ensure_pg_worker_verified()
        .map_err(|error| EmbeddedPgError::BootstrapFailed(format!("verifying pg_worker: {error}")))
}

/// How many times a cluster start is attempted when it loses a slot race.
///
/// `pg-embed-setup-unpriv` 0.6.3 swept dead cluster slots before taking the
/// guard that orders slot claims, and it created a slot's lock file before
/// locking it. Two processes bootstrapping at once could therefore have the
/// second process's just-created lock locked by the first process's sweep,
/// which then removed the slot as dead. The loser saw
/// `slot lock ... is already held` and gave up, even though a fresh attempt
/// would claim a new, differently named slot.
///
/// Upstream 0.7.0 fixed that race by holding `.claim-guard` across the sweep
/// and slot creation, and `pgtestkit` 0.9.0 retains the fix. The retry is
/// retained as defence until upstream issue
/// [#516](https://github.com/leynos/pg-embed-setup-unpriv/issues/516) confirms
/// the fix with a cross-process test and gives slot contention a typed error.
const SLOT_CONTENTION_ATTEMPTS: u32 = 8;

/// The increment in the pause before retrying a lost slot race.
const SLOT_CONTENTION_BACKOFF: Duration = Duration::from_millis(25);

/// Renders an error together with every cause beneath it.
///
/// For example, an outer `bootstrap failed` error caused by `disk full`
/// renders as `bootstrap failed: disk full`.
///
/// `pgtestkit::BootstrapError` displays only its outermost
/// context, and that crate wraps the underlying `postgresql_embedded` failure
/// as a source rather than folding it into the message. Formatting with
/// `Display` alone therefore reports `postgresql_embedded::start() failed` and
/// discards the `pg_ctl` diagnostics that say why the server would not start.
pub(super) fn describe_error_chain(error: &dyn StdError) -> String {
    let mut message = error.to_string();
    let mut cause = error.source();
    while let Some(source) = cause {
        message.push_str(": ");
        message.push_str(&source.to_string());
        cause = source.source();
    }
    message
}

/// Whether a failure is the lost slot race described on
/// [`SLOT_CONTENTION_ATTEMPTS`].
///
/// Matched on the message because the crate reports this failure as a plain
/// bootstrap error of kind `Other`: it has no variant of its own, so there is
/// nothing typed to inspect.
/// For example, an error caused by `slot lock /x is already held` matches.
pub(super) fn is_slot_contention(error: &impl StdError) -> bool {
    let message = describe_error_chain(error);
    message.contains("slot lock") && message.contains("is already held")
}

/// Decides what a failed cluster start means.
///
/// `Ok` carries how long to wait before the next attempt, so a lost slot race
/// costs another bootstrap. `Err` carries the failure to report, either
/// because the attempt budget is spent or because the failure is something
/// other than the lost slot race.
/// For example, the first lost slot gets a 25 ms delay; an unrelated error
/// is returned immediately.
fn slot_contention_retry(attempt: u32, error: &impl StdError) -> Result<Duration, EmbeddedPgError> {
    if attempt < SLOT_CONTENTION_ATTEMPTS && is_slot_contention(error) {
        Ok(SLOT_CONTENTION_BACKOFF * attempt)
    } else {
        Err(EmbeddedPgError::BootstrapFailed(format!(
            "bootstrapping embedded PostgreSQL: {}",
            describe_error_chain(error)
        )))
    }
}

/// Retry a whole bootstrap after a lost slot race, using the caller's wait.
/// For example, one lost slot followed by success starts twice and waits once.
#[tracing::instrument(skip_all, fields(operation = "cluster_start"))]
pub(super) async fn retry_slot_contention<T, E, Start, StartFuture, Wait, WaitFuture>(
    mut start: Start,
    mut wait: Wait,
) -> Result<T, EmbeddedPgError>
where
    E: StdError,
    Start: FnMut() -> StartFuture,
    StartFuture: Future<Output = Result<T, E>>,
    Wait: FnMut(Duration) -> WaitFuture,
    WaitFuture: Future<Output = ()>,
{
    let started = Instant::now();
    let mut attempt = 0;
    loop {
        // The selected binary can be replaced during backoff.
        verify_worker_for_cluster()?;
        attempt += 1;
        match start().await {
            Ok(value) => {
                metrics::histogram!("mxd_test_postgres_bootstrap_seconds")
                    .record(started.elapsed().as_secs_f64());
                tracing::debug!(
                    attempt,
                    max_attempts = SLOT_CONTENTION_ATTEMPTS,
                    outcome = "success",
                    "embedded PostgreSQL bootstrap completed"
                );
                return Ok(value);
            }
            Err(error) => match slot_contention_retry(attempt, &error) {
                Ok(delay) => {
                    metrics::counter!("mxd_test_postgres_retry_attempts_total").increment(1);
                    tracing::warn!(
                        attempt,
                        max_attempts = SLOT_CONTENTION_ATTEMPTS,
                        delay_seconds = delay.as_secs_f64(),
                        error_category = "slot_contention",
                        outcome = "retry",
                        "retrying embedded PostgreSQL bootstrap"
                    );
                    wait(delay).await;
                }
                Err(failure) => {
                    let category = if is_slot_contention(&error) {
                        "slot_contention"
                    } else {
                        "other"
                    };
                    if category == "slot_contention" {
                        metrics::counter!("mxd_test_postgres_retry_exhausted_total").increment(1);
                    }
                    metrics::histogram!("mxd_test_postgres_bootstrap_seconds")
                        .record(started.elapsed().as_secs_f64());
                    tracing::warn!(
                        attempt,
                        max_attempts = SLOT_CONTENTION_ATTEMPTS,
                        error_category = category,
                        outcome = "failure",
                        "embedded PostgreSQL bootstrap failed; cause returned to caller"
                    );
                    return Err(failure);
                }
            },
        }
    }
}

/// Start a cluster synchronously without constructing a nested runtime.
///
/// Both callbacks complete synchronously, so the retry future cannot suspend.
/// For example, a lost slot is retried before a handle and guard are returned.
pub(super) fn start_cluster_retrying_slot_contention()
-> Result<(ClusterHandle, ClusterGuard), EmbeddedPgError> {
    retry_slot_contention(
        || std::future::ready(TestCluster::new_split()),
        |delay| {
            std::thread::sleep(delay);
            std::future::ready(())
        },
    )
    .now_or_never()
    .ok_or_else(|| EmbeddedPgError::BootstrapFailed("synchronous retry suspended".to_owned()))?
}

pub(crate) struct EmbeddedPg {
    pub(crate) url: DatabaseUrl,
    pub(crate) db_name: DatabaseName,
    admin_url: DatabaseUrl,
    _guard: Option<ClusterGuard>,
}

impl Drop for EmbeddedPg {
    fn drop(&mut self) { drop_database(&self.admin_url, &self.db_name) }
}

/// Error type distinguishing a cluster that never started from one that did.
#[derive(Debug)]
pub(crate) enum EmbeddedPgError {
    /// The cluster could not be bootstrapped or started.
    BootstrapFailed(String),
    /// The cluster started but preparing the test database failed.
    InitFailed(Box<dyn StdError + Send + Sync>),
}

impl std::fmt::Display for EmbeddedPgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BootstrapFailed(msg) => write!(f, "PostgreSQL bootstrap failed: {msg}"),
            Self::InitFailed(e) => write!(f, "PostgreSQL initialization failed: {e}"),
        }
    }
}

impl StdError for EmbeddedPgError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::BootstrapFailed(_) => None,
            Self::InitFailed(e) => Some(&**e),
        }
    }
}

/// Starts an embedded `PostgreSQL` cluster with optional template support.
///
/// When `use_template` is true:
/// - The first database is prepared once by `setup` in the shared cluster
/// - Subsequent tests clone from that template (10-50ms vs 2-10s)
/// - The template name is a cache key derived from the embedded Diesel migration set via
///   [`migration_template_name`]; `setup` decides the template's contents and mxd's reset setup
///   applies no migrations
///
/// When `use_template` is false:
/// - Each test gets a fresh database prepared by `setup`
/// - Traditional approach, slower but fully isolated
pub(crate) fn start_embedded_postgres_with_strategy<F>(
    setup: F,
    use_template: bool,
) -> Result<EmbeddedPg, EmbeddedPgError>
where
    F: FnOnce(&DatabaseUrl) -> Result<(), Box<dyn StdError + Send + Sync>>,
{
    if use_template {
        verify_worker_for_cluster()?;
        start_from_template(setup)
    } else {
        start_fresh_cluster(setup)
    }
}

/// Clone a test database from the prepared template in the shared cluster.
///
/// Template-based creation uses per-template locking in the shared handle, so
/// `setup` runs only once per process. mxd passes `reset_postgres_db`, so the
/// template holds an empty `public` schema rather than a migrated one.
fn start_from_template<F>(setup: F) -> Result<EmbeddedPg, EmbeddedPgError>
where
    F: FnOnce(&DatabaseUrl) -> Result<(), Box<dyn StdError + Send + Sync>>,
{
    let handle = super::shared::initialize_shared_cluster()?;
    let connection = handle.connection();
    let admin_url = parse_url(&connection.database_url("postgres"))?;
    let db_name =
        generate_db_name("test_").map_err(|e| EmbeddedPgError::InitFailed(Box::new(e)))?;
    let template_name = migration_template_name().map_err(EmbeddedPgError::InitFailed)?;
    handle
        .ensure_template_exists(
            template_name.as_ref(),
            |template_db| -> PgBootstrapResult<()> {
                let template_url = DatabaseUrl::parse(&connection.database_url(template_db))
                    .map_err(|e| eyre!("failed to parse template URL: {e}"))?;
                setup(&template_url).map_err(|e| eyre!("template setup failed: {e}"))?;
                Ok(())
            },
        )
        .map_err(|e| EmbeddedPgError::InitFailed(Box::new(e)))?;
    handle
        .create_database_from_template(db_name.as_ref(), template_name.as_ref())
        .map_err(|e| EmbeddedPgError::InitFailed(Box::new(e)))?;
    let url = parse_url(&connection.database_url(db_name.as_ref()))?;
    Ok(EmbeddedPg {
        url,
        db_name,
        admin_url,
        _guard: None,
    })
}

/// Start a cluster of this database's own, create the database and run setup.
fn start_fresh_cluster<F>(setup: F) -> Result<EmbeddedPg, EmbeddedPgError>
where
    F: FnOnce(&DatabaseUrl) -> Result<(), Box<dyn StdError + Send + Sync>>,
{
    let (handle, guard) = start_cluster_retrying_slot_contention()?;
    let connection = handle.connection();
    let admin_url = parse_url(&connection.database_url("postgres"))?;
    let db_name =
        generate_db_name("test_").map_err(|e| EmbeddedPgError::InitFailed(Box::new(e)))?;
    handle
        .create_database(db_name.as_ref())
        .map_err(|e| EmbeddedPgError::InitFailed(Box::new(e)))?;
    let url = parse_url(&connection.database_url(db_name.as_ref()))?;
    setup(&url).map_err(EmbeddedPgError::InitFailed)?;
    Ok(EmbeddedPg {
        url,
        db_name,
        admin_url,
        _guard: Some(guard),
    })
}

/// Start a cluster on the caller's runtime, yielding during retry backoff.
/// For example, one failed start waits once before a successful second start.
pub(super) async fn start_cluster_async_retrying_slot_contention<
    T,
    E,
    Start,
    StartFuture,
    Wait,
    WaitFuture,
>(
    start: Start,
    wait: Wait,
) -> Result<T, EmbeddedPgError>
where
    E: StdError,
    Start: FnMut() -> StartFuture,
    StartFuture: Future<Output = Result<T, E>>,
    Wait: FnMut(Duration) -> WaitFuture,
    WaitFuture: Future<Output = ()>,
{
    retry_slot_contention(start, wait).await
}

/// Parse a URL the cluster produced, as an initialization failure if invalid.
fn parse_url(url: &str) -> Result<DatabaseUrl, EmbeddedPgError> {
    DatabaseUrl::parse(url).map_err(|e| EmbeddedPgError::InitFailed(Box::new(e)))
}

/// Starts an embedded `PostgreSQL` cluster (backward compatibility wrapper).
///
/// This function maintains backward compatibility by using the traditional
/// approach (no templates). For faster tests, use `start_embedded_postgres_with_strategy`
/// with `use_template = true`.
pub(crate) fn start_embedded_postgres<F>(setup: F) -> Result<EmbeddedPg, EmbeddedPgError>
where
    F: FnOnce(&DatabaseUrl) -> Result<(), Box<dyn StdError + Send + Sync>>,
{
    start_embedded_postgres_with_strategy(setup, false)
}

/// Starts an embedded `PostgreSQL` cluster on the caller's async runtime.
///
/// This variant avoids creating a nested runtime and is therefore safe to call
/// from async contexts.
pub(crate) async fn start_embedded_postgres_async<F>(
    setup: F,
) -> Result<EmbeddedPg, EmbeddedPgError>
where
    F: FnOnce(&DatabaseUrl) -> Result<(), Box<dyn StdError + Send + Sync>> + Send + 'static,
{
    let (handle, guard) = start_cluster_async_retrying_slot_contention(
        TestCluster::start_async_split,
        tokio::time::sleep,
    )
    .await?;
    let admin_url = DatabaseUrl::parse(&handle.connection().database_url("postgres"))
        .map_err(|e| EmbeddedPgError::InitFailed(Box::new(e)))?;
    let (url, db_name) = tokio::task::spawn_blocking(move || {
        let db_name =
            generate_db_name("test_").map_err(|e| EmbeddedPgError::InitFailed(Box::new(e)))?;
        handle
            .create_database(db_name.as_ref())
            .map_err(|e| EmbeddedPgError::InitFailed(Box::new(e)))?;
        let url = DatabaseUrl::parse(&handle.connection().database_url(db_name.as_ref()))
            .map_err(|e| EmbeddedPgError::InitFailed(Box::new(e)))?;
        setup(&url).map_err(EmbeddedPgError::InitFailed)?;
        Ok::<(DatabaseUrl, DatabaseName), EmbeddedPgError>((url, db_name))
    })
    .await
    .map_err(|error| EmbeddedPgError::InitFailed(Box::new(error)))??;
    Ok(EmbeddedPg {
        url,
        db_name,
        admin_url,
        _guard: Some(guard),
    })
}

#[cfg(test)]
#[path = "retry_tests.rs"]
mod retry_tests;
