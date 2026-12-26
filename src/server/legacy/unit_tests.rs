//! Unit tests for legacy server helpers, ensuring internal behaviours remain
//! stable without requiring the external binary.

use std::sync::Arc;

use anyhow::Result;
use argon2::Argon2;
#[cfg(feature = "sqlite")]
use diesel_async::{AsyncConnection, RunQueryDsl};
// One import covers both lanes: the PostgreSQL-only tests use it without the
// `sqlite` feature, and the audit-ordering tests use it with it. A separate
// import per lane would collide when `lint` builds enable both backends.
#[cfg(any(feature = "sqlite", feature = "postgres"))]
use rstest::rstest;
#[cfg(feature = "sqlite")]
use tempfile::TempDir;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::watch,
    task::JoinSet,
};

use super::{ServerResources, handle_accept_result, test_helpers};
use crate::{presence::PresenceRegistry, protocol};

#[cfg(all(feature = "postgres", not(feature = "sqlite")))]
#[rstest]
#[case("postgres://localhost", true)]
#[case("postgresql://localhost", true)]
#[case("sqlite://localhost", false)]
fn postgres_url_detection(#[case] url: &str, #[case] expected: bool) {
    assert_eq!(super::is_postgres_url(url), expected);
}

#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[tokio::test]
async fn handle_accept_result_shares_argon2_between_clients() -> Result<()> {
    let pool = test_helpers::dummy_pool();
    let argon2 = Arc::new(Argon2::default());
    let strong_before = Arc::strong_count(&argon2);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let mut join_set = JoinSet::new();
    let resources = ServerResources {
        pool,
        argon2: Arc::clone(&argon2),
        presence: Arc::new(PresenceRegistry::default()),
    };
    // resources holds one clone; count is now strong_before + 1
    let after_resources = Arc::strong_count(&argon2);

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let mut client = TcpStream::connect(addr).await?;
    let (server_socket, peer) = listener.accept().await?;

    handle_accept_result(
        Ok((server_socket, peer)),
        &resources,
        &shutdown_rx,
        &mut join_set,
    );

    // Spawned task receives a clone of resources, adding one more reference.
    assert_eq!(Arc::strong_count(&argon2), after_resources + 1);

    client.write_all(&test_helpers::handshake_frame()).await?;
    let mut reply = [0u8; protocol::REPLY_LEN];
    client.read_exact(&mut reply).await?;
    client.shutdown().await?;

    shutdown_tx
        .send(true)
        .expect("shutdown receivers should remain until broadcast");

    while let Some(result) = join_set.join_next().await {
        result.expect("client handler task");
    }

    // After task completes, only the original and resources clone remain.
    assert_eq!(Arc::strong_count(&argon2), strong_before + 1);

    Ok(())
}

/// Count the rows in a table, or return `None` when it does not exist.
///
/// `sqlite_master` is consulted first so that a missing table reads as "nothing
/// was written" rather than as a query error; `COUNT(*)` always yields a row, so
/// `BigInt` is the correct `sql_type` for the aggregate.
#[cfg(feature = "sqlite")]
async fn count_rows(conn: &mut crate::db::DbConnection, table: &str) -> Option<i64> {
    use diesel::{
        QueryableByName,
        sql_query,
        sql_types::{BigInt, Text},
    };

    #[derive(QueryableByName)]
    struct RowCount {
        #[diesel(sql_type = BigInt)]
        total: i64,
    }

    #[derive(QueryableByName)]
    struct TableExists {
        #[diesel(sql_type = BigInt)]
        present: i64,
    }

    let exists = sql_query(
        "SELECT COUNT(*) AS present FROM sqlite_master WHERE type = 'table' AND name = ?",
    )
    .bind::<Text, _>(table)
    .get_result::<TableExists>(conn)
    .await
    .expect("sqlite_master must be queryable");
    if exists.present == 0 {
        return None;
    }

    let query = format!("SELECT COUNT(*) AS total FROM \"{table}\"");
    let count = sql_query(query)
        .get_result::<RowCount>(conn)
        .await
        .expect("row count must be readable once the table exists");
    Some(count.total)
}

/// A legacy start-up audit failure must stop the migration runner.
///
/// `setup_database` audits before it calls `apply_migrations`, and that ordering
/// is what makes the check worth having: a library that cannot execute the
/// probes must fail the server rather than migrate a schema the server cannot
/// then use. Nothing else in the suite reaches this ordering, because every
/// other test either uses the in-memory pool or never gets past argument
/// parsing.
///
/// The assertion is on table absence rather than a zero row count, so it cannot
/// pass vacuously on a migration table that was created and left empty.
#[cfg(feature = "sqlite")]
#[tokio::test]
async fn setup_database_stops_before_migrating_when_the_audit_fails() {
    let temp_dir = TempDir::new().expect("temporary directory must be created");
    let database = temp_dir.path().join("audited.mxd.db");

    let error = {
        let _injection = crate::db::fail_next_audit();
        super::setup_database(&database.to_string_lossy(), None)
            .await
            .expect_err("an audit failure must abort start-up")
    };

    assert!(
        format!("{error:#}").contains("SQLite capability audit failed"),
        "the start-up error must carry the audit context: {error:#}"
    );

    let mut conn = crate::db::DbConnection::establish(&database.to_string_lossy())
        .await
        .expect("the database file must be openable");
    assert_eq!(
        count_rows(&mut conn, "__diesel_schema_migrations").await,
        None,
        "no migration may run when the audit fails"
    );
}

/// A legacy start-up audit failure must beat the listener bind.
///
/// `run_daemon` seeds the pool, binds, announces `mxd listening on …`, and only
/// then serves. The ordering under test is audit-then-bind: `setup_database`
/// audits before it migrates, and `run_daemon` binds only after
/// `setup_database` returns. Nothing else in the suite observes that: the test
/// above stops inside `setup_database`, and every other legacy test uses the
/// in-memory pool or never gets past argument parsing.
///
/// The address is bound by this test and held for the duration, so the two
/// regressions fail promptly rather than hang. An audit before the bind
/// returns the audit error; a bind before the audit returns a bind error
/// instead, because the address is already taken. A free address would let a
/// misordered run bind and accept connections until the test timed out.
///
/// The seam is thread-local, so the test pins the current-thread runtime
/// flavour explicitly. The macro's default is current-thread today, but relying
/// on that default would make a runtime-flavour change look like a product
/// regression rather than a test-harness mistake.
#[cfg(feature = "sqlite")]
#[tokio::test(flavor = "current_thread")]
async fn run_daemon_audits_before_binding_the_listener() {
    let occupied = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .expect("occupying listener must bind");
    let bind_addr = occupied
        .local_addr()
        .expect("occupied address must resolve");
    let temp_dir = TempDir::new().expect("temporary directory must be created");
    let cfg = crate::server::AppConfig {
        bind: bind_addr.to_string(),
        database: temp_dir
            .path()
            .join("audited.mxd.db")
            .to_string_lossy()
            .into_owned(),
        argon2_m_cost: 1024,
        argon2_t_cost: 1,
        argon2_p_cost: 1,
        ..crate::server::AppConfig::default()
    };

    let error = {
        let _injection = crate::db::fail_next_audit();
        super::run_daemon(cfg)
            .await
            .expect_err("an audit failure must abort start-up")
    };

    let chain = format!("{error:#}");
    assert!(
        chain.contains("SQLite capability audit failed"),
        "the start-up error must carry the audit context: {chain}"
    );
    assert!(
        !chain.contains("Address already in use"),
        "the audit must run before the listener binds: {chain}"
    );
}

/// The legacy boundary reports the failure as a structured warning.
///
/// `run_daemon_audits_before_binding_the_listener` proves the ordering but not
/// the reporting: the warning could be removed, or its label set to a
/// constant, and it would still pass. This captures the event and pins its
/// level, message and capability field.
#[cfg(feature = "sqlite")]
#[rstest]
#[case::version(crate::db::TestCapability::Version, "version")]
#[case::json1(crate::db::TestCapability::Json1JsonEach, "json1_json_each")]
#[case::recursive_cte(crate::db::TestCapability::RecursiveCte, "recursive_cte")]
fn audit_failure_is_reported_at_the_boundary(
    #[case] injected: crate::db::TestCapability,
    #[case] expected_label: &str,
) {
    use crate::wireframe::test_helpers::tracing::RecordingSubscriber;

    let occupied = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .expect("occupying listener must bind");
    let bind_addr = occupied
        .local_addr()
        .expect("occupied address must resolve");
    let temp_dir = TempDir::new().expect("temporary directory must be created");
    let cfg = crate::server::AppConfig {
        bind: bind_addr.to_string(),
        database: temp_dir
            .path()
            .join("audited.mxd.db")
            .to_string_lossy()
            .into_owned(),
        argon2_m_cost: 1024,
        argon2_t_cost: 1,
        argon2_p_cost: 1,
        ..crate::server::AppConfig::default()
    };
    let subscriber = RecordingSubscriber::default();
    let dispatch = tracing::Dispatch::new(subscriber.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("current-thread runtime must build");

    let error = tracing::dispatcher::with_default(&dispatch, || {
        let _injection = crate::db::inject_audit_failure(injected);
        runtime
            .block_on(super::run_daemon(cfg))
            .expect_err("an audit failure must abort start-up")
    });

    assert!(
        format!("{error:#}").contains(crate::server::audit_report::SQLITE_AUDIT_CONTEXT),
        "the boundary must attach the audit context: {error:#}"
    );

    let events = subscriber.take_events();
    let warning = events
        .iter()
        .find(|event| event.level() == tracing::Level::WARN)
        .unwrap_or_else(|| panic!("the boundary must emit a warning; events: {events:?}"));
    assert_eq!(
        warning.field("capability"),
        Some(expected_label),
        "the warning must name the failing capability"
    );
    assert_eq!(
        warning.message(),
        Some(crate::server::audit_report::SQLITE_AUDIT_CONTEXT)
    );
}

#[tokio::test]
async fn idle_drain_releases_finished_clients_and_keeps_live_work() -> Result<()> {
    use futures_util::FutureExt as _;

    let mut tasks = JoinSet::new();
    let (release, wait) = tokio::sync::oneshot::channel::<()>();
    let live = tasks.spawn(async move {
        drop(wait.await);
    });
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    for _ in 0..8 {
        let client = TcpStream::connect(listener.local_addr()?).await?;
        let (socket, _) = listener.accept().await?;
        let completed = tasks.spawn(async move {
            drop(socket);
        });
        drop(client);
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            wait_for_completion(&completed),
        )
        .await?;
        anyhow::ensure!(tasks.len() == 2, "completed client must still need joining");
        anyhow::ensure!(
            super::accept_while_reaping(&listener, &mut tasks)
                .now_or_never()
                .is_none(),
            "a live handler must keep the drain pending"
        );
        anyhow::ensure!(
            tasks.len() == 1 && !live.is_finished(),
            "retain only live work"
        );
    }
    release
        .send(())
        .map_err(|()| anyhow::anyhow!("handler cancelled before shutdown"))?;
    super::await_spawned_tasks(&mut tasks).await;
    anyhow::ensure!(
        tasks.is_empty() && live.is_finished(),
        "shutdown must finish live work"
    );
    Ok(())
}

/// Wait for completion without consuming the result that the listener must reap.
async fn wait_for_completion(task: &tokio::task::AbortHandle) {
    while !task.is_finished() {
        tokio::task::yield_now().await;
    }
}
