//! Shared cluster initialization with a fallback for upstream slot races.
//!
//! The caller in `embedded.rs` supplies one verifier from `worker_install.rs`
//! for primary and fallback starts. The fallback uses direct retry telemetry
//! from `retry_telemetry.rs`. Both handles serve the template keyed by `common.rs`.

use std::{cell::Cell, error::Error, sync::OnceLock};

use pgtestkit::{ClusterHandle, TestBootstrapConfig, fixtures::shared_cluster_handle_with};

use super::embedded::{
    EmbeddedPgError,
    describe_error_chain,
    is_slot_contention,
    start_with_verifier,
    telemetry,
};

static FALLBACK_CLUSTER: OnceLock<Result<ClusterHandle, String>> = OnceLock::new();

/// Initialize the shared cluster, falling back if the upstream singleton lost a slot race.
///
/// For example, repeated calls return the same initialized handle.
#[tracing::instrument(skip_all, fields(operation = "shared_cluster_initialize"))]
pub(super) fn initialize_shared_cluster(
    verify: impl Fn() -> Result<TestBootstrapConfig, EmbeddedPgError>,
) -> Result<&'static ClusterHandle, EmbeddedPgError> {
    let config = verify()?;
    initialize_or_select_shared_cluster(
        &FALLBACK_CLUSTER,
        || shared_cluster_handle_with(config),
        || initialize_fallback_cluster(verify),
    )
}

/// Initialize or reuse a fallback after a primary slot-contention failure.
///
/// For example, an unrelated primary failure is returned without a fallback.
fn initialize_or_select_shared_cluster<'a, T, E: Error>(
    fallback: &'a OnceLock<Result<T, String>>,
    primary: impl FnOnce() -> Result<&'a T, E>,
    initialize: impl FnOnce() -> Result<T, EmbeddedPgError>,
) -> Result<&'a T, EmbeddedPgError> {
    match primary() {
        Ok(handle) => {
            telemetry::record_primary();
            Ok(handle)
        }
        Err(error) if is_slot_contention(&error) => initialize_fallback(fallback, initialize),
        Err(error) => Err(EmbeddedPgError::BootstrapFailed(format!(
            "bootstrapping shared embedded PostgreSQL: {}",
            describe_error_chain(&error)
        ))),
    }
}

/// Initialize or reuse the fallback, recording its bounded cache outcome.
/// For example, a second call reuses the result of the first initialization.
fn initialize_fallback<T>(
    fallback: &OnceLock<Result<T, String>>,
    initialize: impl FnOnce() -> Result<T, EmbeddedPgError>,
) -> Result<&T, EmbeddedPgError> {
    telemetry::record_selection();
    let (cached, initialized) = cached_fallback(fallback, initialize);
    telemetry::record_fallback(cached.is_ok(), initialized);
    cached
        .as_ref()
        .map_err(|message| EmbeddedPgError::BootstrapFailed(message.clone()))
}

/// Cache successes and failures once, returning whether this call initialized it.
fn cached_fallback<T>(
    fallback: &OnceLock<Result<T, String>>,
    initialize: impl FnOnce() -> Result<T, EmbeddedPgError>,
) -> (&Result<T, String>, bool) {
    let initialized = Cell::new(false);
    let cached = fallback.get_or_init(|| {
        initialized.set(true);
        initialize().map_err(|failure| failure.to_string())
    });
    (cached, initialized.get())
}

/// Keep the fallback alive until the upstream shutdown hook runs at exit.
/// For example, successful registration returns a process-lifetime handle.
///
/// `pgtestkit` has removed `ensure_worker_env` and
/// `ClusterGuard::with_worker_guard`. Every lifecycle launches `pg_worker`
/// with the prepared environment in its request, so the guard only has to be
/// forgotten after the exit hook is armed, as the upstream shared singleton
/// does.
fn initialize_fallback_cluster(
    verify: impl Fn() -> Result<TestBootstrapConfig, EmbeddedPgError>,
) -> Result<ClusterHandle, EmbeddedPgError> {
    let (handle, guard) = start_with_verifier(verify)?;
    handle.register_shutdown_on_exit().map_err(|error| {
        EmbeddedPgError::BootstrapFailed(format!(
            "registering shared PostgreSQL shutdown: {}",
            describe_error_chain(&error)
        ))
    })?;
    std::mem::forget(guard);
    Ok(handle)
}

#[cfg(test)]
mod tests {
    //! Exercise fallback selection, retries, caching and error reporting.

    use std::{
        cell::{Cell, RefCell},
        future::ready,
        sync::OnceLock,
        time::Duration,
    };

    use futures_util::FutureExt;

    use super::initialize_or_select_shared_cluster;
    use crate::postgres::{
        embedded::{EmbeddedPgError, retry_slot_contention},
        test_errors::NestedError,
    };

    /// Construct a contention error whose outer display hides its cause.
    fn slot_failure() -> NestedError { NestedError::new("slot lock /test is already held") }

    /// Inject one lost slot before invoking the selected bootstrap.
    fn fail_first<T>(
        attempts: &Cell<u32>,
        start: impl FnOnce() -> Result<T, NestedError>,
    ) -> Result<T, NestedError> {
        attempts.set(attempts.get() + 1);
        if attempts.get() == 1 {
            Err(slot_failure())
        } else {
            start()
        }
    }

    /// Run a synchronous test bootstrap through the production retry policy.
    fn retry_test_start<T>(
        mut start: impl FnMut() -> Result<T, NestedError>,
    ) -> Result<T, EmbeddedPgError> {
        retry_slot_contention(
            || Ok(crate::postgres::embedded::test_config()),
            |_| ready(start()),
            |_| ready(()),
        )
        .now_or_never()
        .ok_or_else(|| EmbeddedPgError::BootstrapFailed("test retry suspended".into()))?
    }

    /// Start a real cluster for the template fallback regression.
    fn start_real_cluster()
    -> Result<(pgtestkit::ClusterHandle, pgtestkit::ClusterGuard), NestedError> {
        crate::postgres::embedded::start_cluster_retrying_slot_contention()
            .map_err(|error| NestedError::new(&error.to_string()))
    }

    /// Verify contention retries precede caching the shared fallback handle.
    #[test]
    fn slot_failure_retries_fallback_before_caching_template_handle() {
        let fallback = OnceLock::new();
        let attempts = Cell::new(0);
        let initializes = Cell::new(0);
        let resolve = || {
            initialize_or_select_shared_cluster(
                &fallback,
                || Err(slot_failure()),
                || {
                    initializes.set(initializes.get() + 1);
                    retry_test_start(|| fail_first(&attempts, || Ok("template-ready")))
                },
            )
        };

        let handle = resolve().expect("fallback succeeds after contention");
        assert_eq!(
            *handle, "template-ready",
            "slot failure retries fallback before caching template handle"
        );
        assert!(
            std::ptr::eq(handle, resolve().expect("cached handle")),
            "slot failure retries fallback before caching template handle"
        );
        assert_eq!(
            attempts.get(),
            2,
            "slot failure retries fallback before caching template handle: attempts.get()"
        );
        assert_eq!(
            initializes.get(),
            1,
            "slot failure retries fallback before caching template handle: initializes.get()"
        );
    }

    /// An injected rejection must win over the valid ambient worker.
    #[test]
    fn fallback_obeys_the_injected_worker_verifier() -> anyhow::Result<()> {
        let ambient = crate::postgres::embedded::provision_worker()?;
        ambient()?;
        let reject = || {
            Err(EmbeddedPgError::BootstrapFailed(
                "injected rejection".into(),
            ))
        };
        let result = super::initialize_fallback_cluster(reject);
        anyhow::ensure!(
            matches!(result, Err(EmbeddedPgError::BootstrapFailed(message)) if message == "injected rejection"),
            "fallback ignored the supplied verifier or changed its rejection"
        );
        Ok(())
    }

    /// Confirm the fallback serves connections until the child exits, then stops.
    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "distinguish the isolated child invocation from its parent test"
    )]
    fn fallback_shutdown_runs_at_process_exit() -> anyhow::Result<()> {
        use std::net::{Ipv4Addr, TcpStream};
        const CHILD: &str = "MXD_FALLBACK_PORT_FILE";
        if let Some(file) = std::env::var_os(CHILD) {
            let verify = crate::postgres::embedded::provision_worker()?;
            let handle = super::initialize_fallback_cluster(verify)?;
            let port = handle.connection().port();
            let _connection = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
            crate::fixture_fs::write_file(
                std::path::Path::new(&file),
                port.to_string().as_bytes(),
            )?;
            return Ok(());
        }
        let directory = tempfile::tempdir()?;
        let file = directory.path().join("port");
        let output = crate::subprocess::output_with_timeout(
            std::process::Command::new(std::env::current_exe()?)
                .arg("fallback_shutdown_runs_at_process_exit")
                .env(CHILD, &file),
            std::time::Duration::from_secs(300),
            "shared cluster shutdown check",
        )?;
        anyhow::ensure!(
            output.status.success(),
            "fallback child failed: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let port = crate::fixture_fs::read_to_string(&file)?.parse::<u16>()?;
        let result = TcpStream::connect((Ipv4Addr::LOCALHOST, port));
        anyhow::ensure!(
            matches!(result, Err(ref e) if e.kind() == std::io::ErrorKind::ConnectionRefused),
            "fallback port {port} should refuse connections after exit: {result:?}"
        );
        Ok(())
    }

    /// Verify a retried fallback supports template creation and cloning.
    #[test]
    fn slot_race_fallback_supports_template_database() -> anyhow::Result<()> {
        let fallback = OnceLock::new();
        let attempts = Cell::new(0);
        let (handle, _guard) = initialize_or_select_shared_cluster(
            &fallback,
            || Err(slot_failure()),
            || retry_test_start(|| fail_first(&attempts, start_real_cluster)),
        )?;
        handle.ensure_template_exists("fallback_test_template", |_| Ok(()))?;
        handle.create_database_from_template("fallback_test_database", "fallback_test_template")?;
        anyhow::ensure!(
            handle.database_exists("fallback_test_database")?,
            "the database cloned from the template was not found"
        );
        anyhow::ensure!(attempts.get() == 2, "expected exactly two startup attempts");
        Ok(())
    }

    /// Verify non-contention primary failures retain their cause without fallback.
    #[test]
    fn terminal_primary_error_reports_its_cause_without_fallback() {
        let fallback: OnceLock<Result<(), String>> = OnceLock::new();
        let result = initialize_or_select_shared_cluster(
            &fallback,
            || Err(NestedError::new("primary terminal source marker")),
            || {
                Err(EmbeddedPgError::BootstrapFailed(
                    "unexpected fallback".into(),
                ))
            },
        );

        let error = result.expect_err("unrelated startup error remains terminal");
        assert!(
            error.to_string().contains("primary terminal source marker"),
            "terminal primary error reports its cause without fallback"
        );
        assert!(
            fallback.get().is_none(),
            "terminal error: expected fallback.get().is_none()"
        );
    }

    /// Simulate a lost slot followed by a different terminal failure.
    fn terminal_fallback_start(
        attempts: &Cell<u32>,
        delays: &RefCell<Vec<Duration>>,
    ) -> Result<(), EmbeddedPgError> {
        retry_slot_contention(
            || Ok(crate::postgres::embedded::test_config()),
            |_| {
                attempts.set(attempts.get() + 1);
                let cause = if attempts.get() == 1 {
                    "slot lock /test is already held"
                } else {
                    "fallback terminal source marker"
                };
                ready(Err::<(), _>(NestedError::new(cause)))
            },
            |delay| {
                delays.borrow_mut().push(delay);
                ready(())
            },
        )
        .now_or_never()
        .ok_or_else(|| EmbeddedPgError::BootstrapFailed("test retry suspended".into()))?
    }

    /// Verify a terminal fallback cause survives caching and repeated lookup.
    #[test]
    fn terminal_fallback_failure_is_cached_with_its_cause() {
        let fallback: OnceLock<Result<(), String>> = OnceLock::new();
        let initializes = Cell::new(0);
        let attempts = Cell::new(0);
        let delays = RefCell::new(Vec::new());
        let resolve = || {
            initialize_or_select_shared_cluster(
                &fallback,
                || Err(slot_failure()),
                || {
                    initializes.set(initializes.get() + 1);
                    terminal_fallback_start(&attempts, &delays)
                },
            )
        };

        for _ in 0..2 {
            assert!(
                resolve()
                    .expect_err("failure is cached")
                    .to_string()
                    .contains("fallback terminal source marker"),
                "terminal fallback failure is cached with its cause"
            );
        }
        assert_eq!(
            initializes.get(),
            1,
            "terminal fallback failure is cached with its cause: initializes.get()"
        );
        assert_eq!(
            attempts.get(),
            2,
            "terminal fallback failure is cached with its cause: attempts.get()"
        );
        assert_eq!(
            *delays.borrow(),
            vec![Duration::from_millis(25)],
            "terminal fallback failure is cached with its cause"
        );
    }
}
