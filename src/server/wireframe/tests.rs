//! Unit tests for the wireframe server bootstrap.

#[cfg(feature = "sqlite")]
use std::net::Ipv4Addr;

use argon2::Argon2;
use rstest::{fixture, rstest};
#[cfg(feature = "sqlite")]
use tempfile::TempDir;
use tokio::runtime::Builder;
use wireframe::WireframeError;

use super::*;
use crate::{presence::PresenceRegistry, wireframe::test_helpers::dummy_pool};

#[fixture]
fn bound_config() -> AppConfig {
    AppConfig {
        bind: "127.0.0.1:7777".to_string(),
        ..AppConfig::default()
    }
}

#[rstest]
#[case("127.0.0.1:6000")]
#[case("[::1]:7000")]
fn parses_socket_addrs(#[case] bind: &str) {
    let addr = parse_bind_addr(bind).expect("bind");
    assert_eq!(
        addr.to_string(),
        bind,
        "parsed bind address must round-trip through display"
    );
}

#[rstest]
#[case("invalid")]
#[case("127.0.0.1")]
fn rejects_invalid_addrs(#[case] bind: &str) {
    let err = parse_bind_addr(bind).expect_err("must fail");
    assert!(
        err.to_string().contains("invalid bind address"),
        "invalid bind input must report the parse context, got {err}"
    );
}

#[rstest]
fn resolves_hostnames() {
    let addr = parse_bind_addr("localhost:6010").expect("bind");
    assert!(
        addr.ip().is_loopback(),
        "localhost must resolve to a loopback address"
    );
    assert_eq!(addr.port(), 6010, "hostname resolution must keep the port");
}

#[rstest]
fn bootstrap_captures_bind(bound_config: AppConfig) {
    let bootstrap = WireframeBootstrap::prepare(bound_config).expect("bootstrap");
    assert_eq!(
        bootstrap.bind_addr,
        "127.0.0.1:7777".parse().expect("valid socket address"),
        "bootstrap must capture the parsed bind address"
    );
    assert_eq!(
        bootstrap.config.bind, "127.0.0.1:7777",
        "bootstrap must retain the configured bind string"
    );
}

/// A Wireframe start-up audit failure must beat the listener bind.
///
/// The audit sits between `establish_pool` and `WireframeServer::bind`, and
/// that ordering is the whole point of the check: an incompatible library must
/// fail startup, not the first query. Asserting only that `run` returns the
/// audit error cannot detect a misordering, because a run that bound first and
/// audited second would still report the audit failure.
///
/// The address is therefore bound by this test and held for the duration. With
/// an occupied address the outcomes separate cleanly: an audit before the bind
/// returns the audit error, while a bind before the audit fails with
/// `failed to bind wireframe server`. A free address would be worse than
/// useless here, because a run that dropped the audit would bind and serve
/// until the test timed out instead of failing.
///
/// The audit seam is thread-local, so the runtime flavour is load-bearing:
/// under a multi-threaded runtime `run` could resume on a different polling
/// thread after the pool is established and lose the guard. The flavour is
/// spelled out rather than left to the macro default, because a future tokio
/// change to that default would silently make this test pass for the wrong
/// reason. On a current-thread runtime the whole of `run` is polled on this
/// thread, including the awaits inside the audit.
///
/// Migration ordering is deliberately not asserted: this path establishes a
/// pool and runs no migrations at all.
#[cfg(feature = "sqlite")]
#[tokio::test(flavor = "current_thread")]
async fn run_audits_before_binding_the_listener() {
    let occupied = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .expect("occupying listener must bind");
    let bind_addr = occupied
        .local_addr()
        .expect("occupied address must resolve");
    let temp_dir = TempDir::new().expect("temporary directory must be created");
    let config = AppConfig {
        bind: bind_addr.to_string(),
        database: temp_dir
            .path()
            .join("audited.mxd.db")
            .to_string_lossy()
            .into_owned(),
        // Cheap Argon2 parameters: the audit fails first, but a misordered run
        // would reach key derivation and the default cost is needlessly slow.
        argon2_m_cost: 1024,
        argon2_t_cost: 1,
        argon2_p_cost: 1,
        ..AppConfig::default()
    };
    let bootstrap = WireframeBootstrap::prepare(config).expect("bootstrap must prepare");

    let error = {
        // Held across the whole `run` call, including its awaits.
        let _injection = crate::db::fail_next_audit();
        bootstrap
            .run()
            .await
            .expect_err("an audit failure must abort startup")
    };

    let chain = format!("{error:#}");
    assert!(
        chain.contains("SQLite capability audit failed"),
        "the error must carry the audit context: {chain}"
    );
    assert!(
        !chain.contains("failed to bind wireframe server"),
        "the audit must run before the listener binds: {chain}"
    );
}

#[rstest]
fn app_factory_wraps_build_application_errors() {
    let duplicate_route = crate::wireframe::route_ids::FALLBACK_ROUTE_ID;
    let error = anyhow::anyhow!(
        "wireframe error: {}",
        WireframeError::<wireframe::NoProtocolError>::DuplicateRoute(duplicate_route)
    );
    let wrapped = AppFactoryError::BuildApplication(error);

    let message = wrapped.to_string();
    assert!(
        message.contains("failed to build wireframe application"),
        "wrapped error should name the build failure, got {message}"
    );
    let source = std::error::Error::source(&wrapped)
        .map(ToString::to_string)
        .unwrap_or_default();
    assert!(
        source.contains(&format!(
            "route id {duplicate_route} was already registered"
        )),
        "wrapped source should preserve the wireframe failure details, got {source}"
    );
}

#[rstest]
fn builder_produces_one_shared_application_with_memory_budgets() {
    let runtime = Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("current-thread runtime");
    let pool = dummy_pool();
    let argon2 = Arc::new(Argon2::default());
    let builder = ApplicationBuilder {
        pool,
        argon2,
        presence: Arc::new(PresenceRegistry::default()),
    };
    let app = runtime
        .block_on(async { builder.build_app() })
        .expect("application builds");
    assert!(
        app.message_assembler().is_some(),
        "production application must install the Hotline message assembler"
    );
    assert!(
        app.session_registry().active_handles().is_empty(),
        "a freshly built application must have no active sessions"
    );
}

#[rstest]
fn builder_shares_session_registry_with_connection_state_factory() {
    use wireframe::session::SessionRegistry;

    let runtime = Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("current-thread runtime");
    let pool = dummy_pool();
    let sessions = Arc::new(SessionRegistry::<crate::wireframe::codec::HotlineFrame>::new());
    let compat_bridge = Arc::new(crate::wireframe::protocol::ConnectionCompatBridge::new());
    let factory = crate::wireframe::context::ConnectionStateFactory::new(
        pool.clone(),
        Arc::new(Argon2::default()),
        Arc::new(PresenceRegistry::default()),
        crate::wireframe::context::ConnectionRegistries::new(
            Arc::clone(&sessions),
            compat_bridge.clone(),
        ),
    );
    let protocol = crate::wireframe::protocol::HotlineProtocol::new(compat_bridge);
    let app = runtime
        .block_on(async {
            ApplicationBuilder::build_app_with_state_factory(
                factory,
                protocol,
                pool,
                Arc::clone(&sessions),
            )
        })
        .expect("application builds");
    assert!(
        Arc::ptr_eq(&app.session_registry(), &sessions),
        "application must use the same session registry as outbound lookup"
    );
}

/// The Wireframe boundary reports an audit failure as a structured warning
/// naming the failing capability, and still returns the audit error.
///
/// `run_audits_before_binding_the_listener` checks ordering but not reporting:
/// the warning could be deleted, or its `capability` field set to a constant,
/// and that test would still pass. This one captures the event the boundary
/// emits and pins its level, message and label.
///
/// The audit runs on a current-thread runtime inside the captured scope, so the
/// event is recorded on the thread that installed the dispatcher.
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

    let subscriber = RecordingSubscriber::default();
    let dispatch = tracing::Dispatch::new(subscriber.clone());
    let occupied = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .expect("occupying listener must bind");
    let bind_addr = occupied
        .local_addr()
        .expect("occupied address must resolve");
    let temp_dir = TempDir::new().expect("temporary directory must be created");
    let config = AppConfig {
        bind: bind_addr.to_string(),
        database: temp_dir
            .path()
            .join("audited.mxd.db")
            .to_string_lossy()
            .into_owned(),
        argon2_m_cost: 1024,
        argon2_t_cost: 1,
        argon2_p_cost: 1,
        ..AppConfig::default()
    };
    let bootstrap = WireframeBootstrap::prepare(config).expect("bootstrap must prepare");
    let runtime = Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("current-thread runtime must build");

    let error = tracing::dispatcher::with_default(&dispatch, || {
        let _injection = crate::db::inject_audit_failure(injected);
        runtime
            .block_on(bootstrap.run())
            .expect_err("an audit failure must abort startup")
    });

    let chain = format!("{error:#}");
    assert!(
        chain.contains(crate::server::audit_report::SQLITE_AUDIT_CONTEXT),
        "the boundary must attach the audit context: {chain}"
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
        Some(crate::server::audit_report::SQLITE_AUDIT_CONTEXT),
        "the warning must carry the audit context message"
    );
}
