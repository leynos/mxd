//! Prepare and check the scenario macro's migration fixtures. `trybuild` runs
//! `cargo build --bin`, which omits `#[test]` bodies. The `fixture_scenarios`
//! module checks the generated wrappers in test mode as well.

use std::{
    env,
    ffi::OsString,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Write},
};

#[test]
fn build_identity_tracks_cargo_inputs() {
    let run = |inputs: &[(&str, &str)]| {
        std::process::Command::new(env!("MXD_UI_SCRIPT"))
            .env_clear()
            // Cargo supplies the loader path for dynamically linked build scripts.
            .envs(
                ["LD_LIBRARY_PATH", "DYLD_LIBRARY_PATH", "PATH", "SystemRoot"]
                    .into_iter()
                    .filter_map(|key| env::var_os(key).map(|value| (key, value))),
            )
            .envs(inputs.iter().copied())
            .output()
            .expect("run the prebuilt Cargo script")
    };
    for key in ["TARGET", "PROFILE"] {
        let output = run(&[(key, "only")]);
        assert!(!output.status.success(), "accepted only {key}");
    }
    for (target, profile) in [("host", "debug"), ("other", "debug"), ("host", "release")] {
        let mut inputs = vec![("TARGET", target), ("PROFILE", profile)];
        for suffix in ["", "CARGO_FEATURE_A,CARGO_FEATURE_Z"] {
            let output = run(&inputs);
            assert!(output.status.success(), "build script failed: {output:?}");
            let stdout = String::from_utf8(output.stdout).expect("Cargo directives");
            let identity = stdout
                .lines()
                .find_map(|line| line.strip_prefix("cargo::rustc-env=MXD_UI_BUILD="));
            let expected = format!("{target}:{profile}:{suffix}");
            assert_eq!(identity, Some(expected.as_str()), "wrong Cargo identity");
            inputs.extend([("CARGO_FEATURE_Z", "1"), ("CARGO_FEATURE_A", "1")]);
        }
    }
}

const BUILD_KEYS: [&str; 10] = [
    "MXD_UI_RUN",
    "CARGO_TARGET_DIR",
    "CARGO_BUILD_TARGET_DIR",
    "CARGO_BUILD_TARGET",
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "CARGO_BUILD_RUSTFLAGS",
    "RUSTUP_TOOLCHAIN",
    "CARGO_PROFILE_DEV_CODEGEN_BACKEND",
    "CARGO_PROFILE_TEST_CODEGEN_BACKEND",
];

/// Trybuild discovers its target via Cargo metadata in the fixture workspace.
/// An outer coverage runner's private --target-dir never reaches that command.
fn fingerprint(build: &str, lookup: impl Fn(&str) -> Option<OsString>) -> String {
    let mut state = DefaultHasher::new();
    env!("CARGO_MANIFEST_DIR").hash(&mut state);
    build.hash(&mut state);
    for key in BUILD_KEYS {
        lookup(key).hash(&mut state);
    }
    format!("{:016x}", state.finish())
}

/// Only the launcher may authorize a warm-up. Nextest scopes its handoff
/// to the current session, while Make owns the plain Cargo invocation.
fn prepared(expected: &str, lookup: impl Fn(&str) -> Option<OsString>) -> bool {
    lookup("MXD_UI_RUN").is_some_and(|run| !run.is_empty())
        && lookup("CARGO_NET_OFFLINE").as_deref() == Some("true".as_ref())
        && lookup("NESTED_BUILDS_PREPARED").as_deref() == Some(expected.as_ref())
        && lookup("NEXTEST_RUN_ID") == lookup("MXD_UI_SESSION")
}

#[test]
fn scenario_selection_and_harness_compile_contracts_are_stable() -> io::Result<()> {
    check_and_publish_warmup_receipt(
        |key| env::var_os(key),
        check_compile_contracts,
        io::stdout(),
    )
}

fn check_and_publish_warmup_receipt(
    lookup: impl Fn(&str) -> Option<OsString> + Copy,
    check: impl FnOnce(),
    output: impl Write,
) -> io::Result<()> {
    let expected = fingerprint(env!("MXD_UI_BUILD"), lookup);
    let warming = lookup("MXD_UI_WARMUP").as_deref() == Some("1".as_ref())
        && lookup("CARGO_NET_OFFLINE").as_deref() == Some("true".as_ref())
        && lookup("MXD_UI_RUN").is_some_and(|run| !run.is_empty())
        && lookup("NEXTEST").is_none_or(|_| lookup("NEXTEST_ENV").is_some());
    if !warming && !prepared(&expected, lookup) {
        return Err(io::Error::other(
            "UI dependencies are unprepared or stale. Run make test-rstest-bdd-ui",
        ));
    }
    check();
    if warming {
        publish_readiness(output, &expected)?;
    }
    Ok(())
}

#[rstest::rstest]
#[case::missing(None, "run", false)]
#[case::stale(Some("stale"), "run", false)]
#[case::matching(Some("matching"), "run", true)]
#[case::empty_run(Some("matching"), "", false)]
fn timed_receipt(#[case] receipt: Option<&str>, #[case] run: &str, #[case] valid: bool) {
    let inputs = |key: &str| match key {
        "MXD_UI_RUN" => Some(run.into()),
        "CARGO_NET_OFFLINE" => Some("true".into()),
        _ => None,
    };
    let expected = fingerprint(env!("MXD_UI_BUILD"), inputs);
    let lookup = |key: &str| match key {
        "NESTED_BUILDS_PREPARED" if receipt == Some("matching") => Some(expected.clone().into()),
        "NESTED_BUILDS_PREPARED" => receipt.map(OsString::from),
        _ => inputs(key),
    };
    let mut checked = false;
    let mut output = Vec::new();
    let result = check_and_publish_warmup_receipt(lookup, || checked = true, &mut output);
    assert_eq!(result.is_ok(), valid, "timed receipt {receipt:?}");
    assert_eq!(checked, valid, "fixture admission for {receipt:?}");
    assert!(output.is_empty(), "timed runs must never publish a receipt");
}

fn check_compile_contracts() {
    let cases = trybuild::TestCases::new();
    cases.pass("tests/ui/pass_named_harness.rs");
    cases.pass("tests/ui/pass_mutable_world_async_steps.rs");
    cases.pass("tests/ui/pass_protocol_limit_assertions.rs");
    cases.compile_fail("tests/ui/fail_missing_scenario.rs");
    cases.compile_fail("tests/ui/fail_protocol_limit_payload.rs");
    cases.compile_fail("tests/ui/fail_protocol_limit_frame_data.rs");
    // TestCases runs its queued checks on drop, before publication.
}

fn publish_readiness(mut output: impl Write, expected: &str) -> io::Result<()> {
    writeln!(output, "\nMXD_UI_READY={expected}")
}

#[rstest::rstest]
#[case::make(None, false)]
#[case::nextest(None, true)]
#[case::online(Some("CARGO_NET_OFFLINE"), false)]
#[case::empty_run(Some("MXD_UI_RUN"), false)]
#[case::missing_environment(Some("NEXTEST_ENV"), true)]
fn warmup_receipt(#[case] invalid: Option<&str>, #[case] nextest: bool) {
    let lookup = |key: &str| match key {
        "MXD_UI_WARMUP" => Some("1".into()),
        "MXD_UI_RUN" if invalid == Some(key) => Some(OsString::new()),
        _ if invalid == Some(key) => None,
        "MXD_UI_RUN" => Some("run".into()),
        "CARGO_NET_OFFLINE" => Some("true".into()),
        "NEXTEST" | "NEXTEST_ENV" if nextest => Some("probe".into()),
        _ => None,
    };
    let mut checked = false;
    let mut output = Vec::new();
    let result = check_and_publish_warmup_receipt(lookup, || checked = true, &mut output);
    assert_eq!(checked, invalid.is_none(), "warm-up admission");
    assert_eq!(result.is_ok(), checked, "unexpected result: {result:?}");
    if checked {
        let id = fingerprint(env!("MXD_UI_BUILD"), lookup);
        let line = format!("\nMXD_UI_READY={id}\n");
        assert_eq!(output, line.as_bytes(), "isolated receipt");
        output.clear();
        let fail = || std::panic::resume_unwind(Box::new("fixture failed"));
        let attempt = || check_and_publish_warmup_receipt(lookup, fail, &mut output);
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(attempt));
        assert!(panic.is_err(), "fixture panic must propagate");
    }
    assert!(output.is_empty(), "failed preparation published evidence");
}

#[test]
fn readiness_matches_only_the_prepared_build() {
    let build = "host:debug:feature";
    let inputs = |key: &str| match key {
        "MXD_UI_RUN" | "NEXTEST_RUN_ID" | "MXD_UI_SESSION" => Some(OsString::from("run")),
        "CARGO_NET_OFFLINE" => Some(OsString::from("true")),
        _ => None,
    };
    let receipt = fingerprint(build, inputs);
    let lookup = |key: &str| match key {
        "NESTED_BUILDS_PREPARED" => Some(OsString::from(&receipt)),
        _ => inputs(key),
    };
    assert!(
        prepared(&receipt, lookup),
        "matching run should consume its receipt"
    );
    for changed in [
        "MXD_UI_RUN",
        "CARGO_TARGET_DIR",
        "CARGO_BUILD_TARGET",
        "RUSTFLAGS",
        "NEXTEST_RUN_ID",
        "MXD_UI_SESSION",
        "CARGO_NET_OFFLINE",
        "NESTED_BUILDS_PREPARED",
    ] {
        let stale = |key: &str| match key {
            k if k == changed => Some(OsString::from("changed")),
            _ => lookup(key),
        };
        assert!(
            !prepared(&fingerprint(build, stale), stale),
            "reject changed {changed}"
        );
    }
    for other in ["other:debug:feature", "host:release:feature", "host:debug:"] {
        assert!(
            !prepared(&fingerprint(other, lookup), lookup),
            "reject a different target, profile or feature set {other}"
        );
    }
}

/// Generate every presence pattern for the optional build inputs. Vary one
/// input at a time, keeping the old receipt and its run identifier intact.
#[test]
fn any_build_input_change_invalidates_readiness() {
    use std::{
        collections::BTreeMap,
        hash::{BuildHasher, RandomState},
    };

    let random = RandomState::new();
    let sample = |mask: usize, key: &str| -> String {
        (0..(random.hash_one((mask, key)) & 31))
            .filter_map(|i| u32::try_from(random.hash_one((mask, key, i)) & 0x001f_ffff).ok())
            .filter_map(char::from_u32)
            .collect()
    };

    let build = env!("MXD_UI_BUILD");
    // Independent inventory so a missing production key fails the test.
    let optional = [
        "CARGO_TARGET_DIR",
        "CARGO_BUILD_TARGET_DIR",
        "CARGO_BUILD_TARGET",
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_BUILD_RUSTFLAGS",
        "RUSTUP_TOOLCHAIN",
        "CARGO_PROFILE_DEV_CODEGEN_BACKEND",
        "CARGO_PROFILE_TEST_CODEGEN_BACKEND",
    ];
    for mask in 0..(1_usize << optional.len()) {
        let mut inputs = BTreeMap::from([
            ("MXD_UI_RUN", OsString::from(format!("run-{mask}"))),
            ("CARGO_NET_OFFLINE", OsString::from("true")),
        ]);
        for (index, key) in optional.iter().enumerate() {
            if mask & (1 << index) != 0 {
                inputs.insert(*key, OsString::from(sample(mask, key)));
            }
        }
        let generated = fingerprint(&sample(mask, "build"), |key| inputs.get(key).cloned());
        assert!(
            generated.len() == 16
                && generated
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
            "invalid receipt {generated}"
        );
        let receipt = fingerprint(build, |key| inputs.get(key).cloned());
        inputs.insert("NESTED_BUILDS_PREPARED", OsString::from(&receipt));
        let lookup = |key: &str| inputs.get(key).cloned();
        assert!(prepared(&receipt, lookup), "valid inputs for mask {mask}");
        for key in optional {
            check_input_transitions(key, mask, lookup);
        }
        check_input_transitions("MXD_UI_RUN", mask, lookup);
    }
}

fn check_input_transitions(changed: &str, mask: usize, lookup: impl Fn(&str) -> Option<OsString>) {
    for value in [None, Some(""), Some("débogage"), Some("other")] {
        let replacement = value.map(OsString::from);
        if replacement == lookup(changed) {
            continue;
        }
        let stale = |key: &str| match key {
            k if k == changed => replacement.clone(),
            _ => lookup(key),
        };
        assert!(
            !prepared(&fingerprint(env!("MXD_UI_BUILD"), stale), stale),
            "accepted a stale receipt for {changed} set to {value:?} at mask {mask}"
        );
    }
}

#[cfg(test)]
mod fixture_scenarios {
    //! Scenario wrappers pinned in test mode, where they are actually type-checked.
    //!
    //! Feature paths here resolve against this package's manifest directory
    //! (`tests/rstest-bdd-ui`), which is why they carry fewer `../` hops than the
    //! trybuild fixtures. Those fixtures are compiled in a scratch crate nested
    //! under `target/tests/trybuild/`, so the same file needs a longer relative
    //! path from there. Both forms reach the same `.feature` files.

    use rstest::fixture;
    use rstest_bdd_macros::{given, scenario, then, when};

    /// World with plain owned state, mirroring `HandshakeWorld`.
    #[derive(Default)]
    struct World {
        recorded: Option<u32>,
    }

    // `rustfmt`'s `fn_single_line` keeps this a one-liner, and the `fixture`
    // expansion wraps the body in braces, so the lint is unavoidable here.
    // `allow` rather than `expect` for the same reason as `handshake_bdd.rs`:
    // rustc does not emit the paired `unfulfilled_lint_expectations` warning.
    #[expect(
        clippy::allow_attributes,
        reason = "rustc compiler does not emit expected lint"
    )]
    #[allow(unused_braces, reason = "rstest-bdd macro expansion produces braces")]
    #[fixture]
    fn world() -> World { World::default() }

    #[given("a mutable world")]
    fn given_world(world: &mut World) { world.recorded = None; }

    /// The await is what pins the pattern: the mutable borrow of `world` is
    /// held across a suspension point, so this fails to compile if the
    /// wrapper ever takes the world by value or re-borrows it eagerly.
    #[when("the world records a value")]
    async fn when_records(world: &mut World) {
        std::future::ready(()).await;
        world.recorded = Some(7);
    }

    #[then("the value is recorded")]
    fn then_recorded(world: &World) {
        assert_eq!(
            world.recorded,
            Some(7),
            "the async step must record the mutated value"
        );
    }

    /// Yields at least once, so the harness must await more than one poll.
    #[when("the world suspends and then records a value")]
    async fn when_suspends_and_records(world: &mut World) {
        tokio::task::yield_now().await;
        world.recorded = Some(11);
    }

    #[then("the value is eleven")]
    fn then_eleven(world: &World) {
        assert_eq!(
            world.recorded,
            Some(11),
            "the suspending async step must mutate the borrowed world"
        );
    }

    #[given("a migration UI step")]
    fn migration_ui_step() {}

    /// Named selection plus an external current-thread Tokio test.
    #[scenario(path = "tests/ui/mutable_world.feature", name = "async mutable world")]
    #[tokio::test(flavor = "current_thread")]
    async fn async_mutable_world(_world: World) {}

    /// Named selection with the explicit `TokioHarness` and a genuinely
    /// suspending async step over a borrowed mutable world.
    #[scenario(
        path = "tests/ui/mutable_world.feature",
        name = "tokio harness suspends a mutable world",
        harness = rstest_bdd_harness_tokio::TokioHarness,
    )]
    fn tokio_harness_suspends_mutable_world(_world: World) {}

    /// Named selection with the explicit `TokioHarness`.
    #[scenario(
        path = "tests/ui/feature.feature",
        name = "named scenario",
        harness = rstest_bdd_harness_tokio::TokioHarness,
    )]
    fn named_scenario() {}
}
