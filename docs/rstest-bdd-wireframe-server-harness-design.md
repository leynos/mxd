# `rstest-bdd` Wireframe server harness design

Status: Proposed companion design

Audience: developers implementing mxd behavioural tests, reviewers of the
`rstest-bdd` harness contract, and maintainers of `wireframe_testing`.

Scope: design an in-process harness for behavioural tests of the mxd Wireframe
server using `rstest-bdd` v0.6.0. This document does not implement the harness
or change production server behaviour.

Baseline: reviewed on 3 December 2026 against `rstest-bdd` v0.6.0, the mxd
workspace pin of `wireframe` v0.3.0, and `leynos/wireframe` at commit
`ebca7a3`, which declares v0.4.0-alpha1.

Companion documents:

- [mxd design](design.md)
- [verification strategy](verification-strategy.md)
- [rstest-bdd user's guide](rstest-bdd-users-guide.md)
- [Wireframe user's guide](wireframe-users-guide.md)

## 1. Problem and context

The current Wireframe behavioural suites launch the `mxd-wireframe-server`
executable, release an ephemeral port before the child binds it, poll for
readiness, and use blocking `TcpStream` helpers. This gives valuable black-box
coverage, but every scenario pays for process startup, contains a
port-allocation race, and reports failures far from the server task that caused
them.

The bootstrap BDD module under `src/server/wireframe/` only validates bind
address parsing and preparation. It does not run the server, exchange the
Hotline preamble, route transactions, or exercise cleanup.

`rstest-bdd` v0.6.0 provides `HarnessAdapter`, an associated context,
`ScenarioRunRequest`, `ScenarioMetadata`, and the `#[harness_context]` step
parameter marker over the reserved `rstest_bdd_harness_context` fixture key.
The Skyjoust Bevy design supplies the structural precedent: a `Default` adapter
creates scenario-owned state, injects a cloneable context, and cleans up after
success or panic.

mxd already depends on `rstest-bdd`, `rstest-bdd-macros`, and
`rstest-bdd-harness-tokio` at v0.6.0. The outbound messaging and transaction
streaming suites use the first-party `TokioHarness`, but they drive in-memory
components and never bind a listener. No suite yet runs the Wireframe server
in-process.

mxd additionally needs a continuously driven Tokio runtime, selectable database
fixtures, a Hotline preamble, `HotlineFrameCodec`, and a real loopback
connection through framing, middleware, routing, and session state.

## 2. Goals and non-goals

### Goals

- Add a project-specific `MxdWireframeHarness` in `test-util`.
- Give each scenario a dedicated current-thread Tokio runtime and `LocalSet`.
- Inject `MxdWireframeScenario` through the `#[harness_context]` marker.
- Let a `Given` step seed the database before starting the server.
- Bind a listener before spawning the server, removing the released-port race.
- Run the production application factory in-process with one server worker.
- Use a typed Hotline client backed by `HotlineCodec`.
- Preserve feature path, scenario name, and line in diagnostics.
- Clean up client, server, runtime thread, and database after success and panic.
- Reuse `wireframe_testing` wherever its public API matches mxd, including the
  alpha2 server lifecycle harness now in production use.
- Retain a narrow subprocess suite for binary and CLI wiring.

### Non-goals

- Do not implement the harness in this design-only change.
- Do not replace codec, fuzz, Kani, validator, or black-box coverage.
- Do not create a speculative generic Wireframe harness crate.
- Do not duplicate the production route and middleware graph in `test-util`.
- Do not enable global observability capture for every scenario.

## 3. Constraints in `rstest-bdd` v0.6.0

The adapter contract is synchronous. Scenario macros reject an `async fn`
scenario when `harness = ...` is present. An async step called while a Tokio
runtime is active on the scenario thread receives only one poll; a network
operation that returns `Pending` fails with an `ExecutionError` instead of
reaching completion. The stable release keeps this one-poll wrapper contract
from the prereleases. Upstream tracks multi-poll support in `rstest-bdd` issue
820, targeted at v0.6.1.[^1]

This rules out the tempting design where `MxdWireframeHarness::run` enters a
Tokio runtime and then invokes `request.run(context)`. Hotline handshake,
database work, and transaction exchange all need multi-poll futures.

The harness should instead run the server runtime on a dedicated operating
system thread. The scenario runner remains outside any Tokio runtime and talks
to that thread through commands. Existing step definitions can stay
synchronous, while the driver performs asynchronous work to completion.

A second limitation affects failure reporting. `HarnessError` remains a
`#[non_exhaustive]` enum whose only variant is `RuntimeBuildFailed`. Server
startup errors can remain ordinary step errors because startup is lazy, but
cleanup errors cannot be represented faithfully through `HarnessResult`.
Section 7 defines the temporary policy.

Three v0.6.0 details shape the generated tests:

- A custom harness named without `attributes = ...` receives the ordinary
  synchronous `#[rstest::rstest]` attribute set. Only the first-party harnesses
  infer their own policy. The design still names `DefaultAttributePolicy`
  explicitly, so the choice is visible at the call site.
- Steps should request the context with `#[harness_context]`. The
  `#[from(rstest_bdd_harness_context)]` spelling still compiles, but the marker
  hides the fixture key and reads as intent.
- `rstest_bdd::skip!` raises a panic payload that the step wrapper intercepts.
  A harness that wraps the runner in `catch_unwind` must resume any payload it
  does catch unchanged, so skip requests and step panics keep their meaning.

## 4. Design decision

The first implementation belongs under `test-util`, not in a new
`rstest-bdd-harness-wireframe` workspace crate.

A useful mxd scenario needs a Hotline preamble and codec, mxd database
fixtures, mxd configuration, session state, and mxd transaction helpers. Hiding
those behind associated types would create a nominally generic crate whose only
useful implementation still belongs entirely to mxd. That is abstraction by fog
machine.

The design separates two boundaries:

1. `mxd::server::wireframe::test_support` exposes the production server
   builder as a configured, unbound `WireframeServer`.
2. `test_util::wireframe_harness` owns the `rstest-bdd` adapter, driver thread,
   server lifecycle, database fixture, Hotline client, and scenario command
   protocol.

`wireframe_testing` v0.4.0-alpha1 now owns a protocol-agnostic server
lifecycle, so the lifecycle part of the second boundary is temporary.
Extracting the remaining mxd-specific adapter into a shared crate should still
wait until a second application validates the API.

## 5. Architecture

The public API centres on `MxdWireframeHarness`, its cloneable
`MxdWireframeScenario` context, `ClientHandshake`, and `MxdHarnessError`.

`MxdWireframeHarness` implements `HarnessAdapter` with
`type Context = MxdWireframeScenario`. Its `run` method starts one
`ScenarioDriver` thread before invoking the scenario runner. The driver owns:

- a current-thread Tokio runtime and `LocalSet`;
- mutable scenario state;
- the test database guard and pool;
- the in-process server handle;
- the typed Hotline client; and
- the last decoded reply.

The context contains `ScenarioMetadata` and a cloneable command sender. Steps
do not borrow server or client objects directly. Each method sends one command
and waits for a typed reply under a command timeout.

```text
Scenario test thread                   Scenario driver thread
--------------------                   ----------------------
request.run(context)                   Tokio runtime + LocalSet
        |                                      |
        +---- Start(setup) ------------------->| build database and server
        <---- Result --------------------------+
        +---- Exchange(transaction) ---------->| send, receive, decode
        <---- HotlineTransaction --------------+
        +---- Shutdown ------------------------>| stop server and release DB
        <---- Result ---------------------------+
```

_Figure 1: The synchronous `rstest-bdd` runner communicates with a dedicated
asynchronous scenario driver. The runner never enters the driver's runtime._

The private state machine moves from `Created` to `Running` or `Failed`;
successful cleanup moves `Running` to `Stopped`. `Shutdown` is idempotent.
Commands invalid for the current state return `MxdHarnessError::InvalidState`.

## 6. Scenario context contract

The first API should remain synchronous and task-oriented:

```rust
impl MxdWireframeScenario {
    pub fn metadata(&self) -> &ScenarioMetadata;
    pub fn set_handshake(&self, value: ClientHandshake) -> Result<(), MxdHarnessError>;
    pub fn start(&self, setup: SetupFn) -> Result<(), MxdHarnessError>;
    pub fn exchange(&self, request: HotlineTransaction)
        -> Result<HotlineTransaction, MxdHarnessError>;
    pub fn last_reply(&self)
        -> Result<Option<HotlineTransaction>, MxdHarnessError>;
    pub fn database_pool(&self) -> Result<DbPool, MxdHarnessError>;
    pub fn reconnect(&self, value: ClientHandshake) -> Result<(), MxdHarnessError>;
    pub fn shutdown(&self) -> Result<(), MxdHarnessError>;
}
```

`set_handshake` is valid only before startup and supports sub-version
compatibility scenarios without process environment variables. `start` sends a
command that calls `build_test_db_async`, starts the server with that pool,
performs the preamble exchange, and stores a typed client.

`exchange` sends one request, awaits one reply under an operation timeout,
stores a clone as `last_reply`, and returns the owned reply. No command exposes
a mutex guard or a runtime-bound resource to a step.

`start` has no "unavailable" outcome. Every PostgreSQL test database now comes
from an embedded cluster, and a cluster that cannot start is a failure to
report, not a reason to skip. `build_test_db_async` returns `None` only when no
database backend is compiled in; the driver maps that to
`MxdHarnessError::NoDatabaseBackend`, so a misconfigured build fails loudly.
The fixture already runs the synchronous `SetupFn` on its own thread when a
runtime is active, so calling it from the driver does not nest runtimes.

The command channel can use `tokio::sync::mpsc::UnboundedSender`; each command
carries a bounded standard-library reply channel. `recv_timeout` gives a useful
failure when the driver panics or deadlocks. The driver remains the sole owner
of mutable state, so no cross-thread application locks are required.

## 7. Harness lifecycle and diagnostics

`MxdWireframeHarness::run` should:

1. clone `ScenarioMetadata`;
2. spawn the driver thread and await runtime readiness;
3. create `MxdWireframeScenario` from the command sender and metadata;
4. run `request.run(scenario.clone())` inside `catch_unwind`;
5. send `Shutdown` and join the driver thread regardless of outcome; and
6. return the value or resume the original panic payload unchanged, after
   logging the scenario context.

Runtime construction failure maps to `HarnessError::RuntimeBuildFailed`. The
driver startup handshake must complete before the scenario runner receives the
context.

Generated tests use the ordinary synchronous attribute policy:

```rust
scenarios!(
    "tests/features/wireframe_routing",
    harness = test_util::MxdWireframeHarness,
    attributes = rstest_bdd_harness::DefaultAttributePolicy,
);
```

Server behavioural steps should remain synchronous and call the context
methods. This avoids one runtime per async step and makes the driver boundary
obvious. An async façade may be added later without changing the command
protocol.

Shutdown closes the client, signals the server, awaits its task under a bounded
timeout, aborts only after timeout, drops the database guard, and then lets the
runtime thread exit. A driver-thread `Drop` fallback may abort resources, but
it must not replace explicit shutdown and join.

The order matters on Wireframe v0.3.0, where a stopping server waits for every
peer to disconnect. A client connection left open turns shutdown into a timeout
and an abort. Wireframe v0.4.0 ends idle connections when the server stops, so
the same order stays correct after the upgrade and the timeout becomes a
backstop.

The panic path logs cleanup failures and resumes the original panic. On the
normal path, v0.6.0 cannot return a semantic cleanup error through
`HarnessResult`; the harness should therefore panic with feature path, scenario
name, line, cleanup stage, and source error. Mislabelling it as a runtime build
failure would corrupt diagnostics.

## 8. Production server seam and client

The harness must use the production application graph. The server module should
extract common construction from `WireframeBootstrap::run` and expose it
through a feature-gated entry point:

```rust
#[cfg(feature = "test-support")]
pub mod test_support {
    /// The production server: application factory, Hotline preamble, and
    /// handshake hooks installed, with no listener bound.
    pub fn build_server(
        config: &AppConfig,
        pool: DbPool,
    ) -> Result<UnboundHotlineServer<impl HotlineAppFactory>>;
}
```

`build_server` should build Argon2, fresh outbound and presence registries, the
production application factory, `HotlinePreamble`, and production handshake
hooks. It should validate the factory as the daemon does today. It should not
bind, print status lines, or choose a worker count.

Production startup and test startup must call the same private builder. The
daemon then binds its configured address and runs; the harness binds a listener
it already owns. A separate test route graph would make the harness fast but
untrustworthy.

Returning the unbound server, instead of a running handle, matches the input
that `wireframe_testing::spawn_wireframe_server_on` accepts in v0.4.0-alpha1.
It also keeps `wireframe_testing` out of the dependencies of the `mxd` crate.

The lifecycle lives in `test_util::wireframe_harness::server` and has two
stages:

1. On Wireframe v0.3.0, a local `RunningMxdServer` forces one worker, installs
   a readiness sender, binds the reserved listener with
   `bind_existing_listener`, spawns `run_with_shutdown` on the driver runtime,
   and awaits readiness under a timeout. It exposes only `local_addr` and async
   `shutdown`, mirroring the upstream handle.
2. On Wireframe v0.4.0, `spawn_wireframe_server_on(server.workers(1), listener)`
   replaces that wrapper, and `RunningWireframeServer` replaces the local type.
   `ServerHarnessOptions` supplies the readiness and drain bounds, and
   `ShutdownOutcome` distinguishes a clean drain, an abnormal termination, and
   a timeout. The harness must not set `ready_signal` itself, because the
   helper owns it.

The driver owns a typed client:

```rust
struct HotlineTestClient {
    framed: Framed<TcpStream, HotlineCodec>,
}
```

Connection setup writes the 12-byte Hotline preamble, validates the 8-byte
reply, and then wraps the stream in `Framed`. Connect, send, and receive each
use explicit timeouts carrying scenario metadata.

Typed exchange covers current routing, login, file, news, fragmentation, and
XOR compatibility scenarios. A raw-byte client remains a follow-up for
malformed frames and partial writes; existing raw tests should remain until it
lands.

## 9. `wireframe_testing` reuse and gaps

mxd pins `wireframe` v0.3.0, so the first implementation adds
`wireframe_testing = "0.3.0"` to `test-util`. The companion crate must stay in
step with the `wireframe` version in use. Table 1 lists what each version
offers.

| Capability                 | v0.3.0              | v0.4.0-alpha1 (HEAD)                                                                         | Decision                                                                                            |
| -------------------------- | ------------------- | -------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| `unused_listener()`        | Present             | Present                                                                                      | Use now; binding before spawn removes the port race.                                                |
| Codec and fragment drivers | Present             | Present; decode helpers now borrow                                                           | Use in component tests.                                                                             |
| `ObservabilityHandle`      | Present             | Present                                                                                      | Opt in; global logger and thread-local metrics constrain parallel use.                              |
| Server lifecycle harness   | Absent              | `spawn_wireframe_server`, `spawn_wireframe_server_on`, `spawn_wireframe_server_with_options` | Available in alpha2; candidate migration is verified in PR #911, blocker 5 is closed pending merge. |
| `WireframePair`            | Default client only | Default client only, delegating to the lifecycle harness                                     | Do not use; its client cannot speak Hotline.                                                        |
| Echo envelope and factory  | Present             | Present                                                                                      | Do not use; they test Wireframe, not mxd's application graph.                                       |

_Table 1: `wireframe_testing` capabilities by version, and the decision for the
mxd harness._

### 9.1. Gaps closed at Wireframe HEAD

The earlier revision of this design proposed an upstream server lifecycle
primitive. Wireframe has since shipped one as
`wireframe_testing::server_harness`, present in the v0.4.0-alpha1 crate and at
HEAD. It closes three of the five gaps recorded against the v0.3.0 pair harness:

- **Server-only handle.** `RunningWireframeServer` is not generic over the
  application or protocol types. It reports `local_addr()`, stops idempotently
  through `shutdown().await`, records a `ShutdownOutcome`, and requests
  shutdown when dropped.
- **Server configuration.** The helpers accept a fully configured, unbound
  `WireframeServer` of any serializer, codec, preamble, and worker count.
  `HotlinePreamble`, the handshake hooks, and `HotlineFrameCodec` therefore
  need no harness-specific injection point.
- **Listener ownership.** `spawn_wireframe_server_on` takes a caller-supplied
  listener, so the driver can know the address before the server starts.

`WireframeServer::spawn` and `ServerShutdown` in the core crate carry the same
lifecycle for callers that do not want the test crate.

### 9.2. Gaps that remain

Two client-side gaps remain at HEAD, and neither blocks mxd:

1. `WireframeClient` still frames with Wireframe's length-delimited codec; mxd
   needs `HotlineCodec`.
2. `spawn_wireframe_pair` still accepts and returns
   `WireframeClientBuilder<BincodeSerializer, (), ()>`, so its closure cannot
   install a preamble, and the pair is not generic over a caller-supplied
   client.

The server-only handle makes a generic pair unnecessary for mxd. The driver
combines the running server with its own `HotlineTestClient`. This design
therefore withdraws the earlier proposal for a generic `WireframePair<C>` and
client connector; it is a convenience that a second protocol could request
later, not a dependency of this harness.

### 9.3. Migration completed for the upstream harness

The lifecycle harness requires Wireframe v0.4.0-alpha2, which issue 767 now
provides. Changes from the earlier baseline that affected this design were: the
application is built once and prepared immutably while per-connection state is
created from `ConnectionView`; preamble validation is stricter (five-second
timeout and a failing success callback closes the connection); shutdown ends
idle connections as section 7 describes; and the dependency uses a caret
requirement locked to `0.4.0-alpha2`, with further alpha or stable tracks
remaining future work.

## 10. Migration, layout, and verification

Setup steps request `MxdWireframeScenario` through `#[harness_context]` and call
`start(setup_login_db)`. Transaction steps build `HotlineTransaction` values
and call `exchange`. Assertions read `last_reply`. The wrapper worlds in
`wireframe_routing_bdd.rs`, `wireframe_login_compat.rs`, and
`wireframe_xor_compat.rs` then disappear.

The process-based `TestServer` remains for executable startup, CLI and
environment configuration, database URL propagation, process termination, and
one successful handshake and transaction.

```text
test-util/src/wireframe_harness/
|-- mod.rs
|-- client.rs
|-- command.rs
|-- context.rs
|-- driver.rs
|-- error.rs
|-- harness.rs
|-- panic.rs
`-- server.rs

src/server/wireframe/
|-- mod.rs
|-- builder.rs
`-- test_support.rs
```

`src/server/wireframe/mod.rs` is already close to the 400-line limit, so the
shared builder moves to `builder.rs` in the same change that introduces the
seam.

The workspace already pins `rstest-bdd`, `rstest-bdd-macros`, and
`rstest-bdd-harness-tokio` at v0.6.0. A custom adapter implements a trait from
`rstest-bdd-harness`, which mxd currently receives only transitively, so the
workspace needs one direct addition:

```toml
[workspace.dependencies]
rstest-bdd-harness = "0.6.0"
```

`test-util` also needs `rstest-bdd-harness`, `wireframe_testing`, Tokio
networking, synchronization, time, and I/O features, `tokio-util` with `codec`,
and `futures-util`.

Unit coverage should verify metadata injection, driver readiness, state
transitions, handshake validation, command and operation timeouts, idempotent
shutdown, cleanup after success and panic, driver panic propagation, and the
missing-backend error.

Behavioural migration should start with unknown transaction routing and login,
then add file, news, and sub-version/XOR scenarios. Parallel coverage should
prove distinct listeners, databases, registries, runtime threads, and sessions.
Observability scenarios remain serialized.

Macro coverage should prove a `Default` custom harness with `scenarios!`,
`DefaultAttributePolicy`, synchronous steps, and `#[harness_context]` injection
under v0.6.0. The existing `tests/rstest-bdd-ui` compile-time suite is the
place for it.

The implementation must pass:

```bash
make check-fmt
make lint
make test
cargo test --workspace --no-default-features --features sqlite,test-support
cargo test --workspace --no-default-features --features postgres,test-support
```

`make test` already runs the PostgreSQL lane against the embedded cluster, so
the migrated scenarios run on both backends without a separate opt-in.

## 11. Risks and rejected alternatives

A driver thread adds a command boundary. Typed commands and reply timeouts make
that boundary explicit, while sole ownership removes a larger tangle of
cross-thread locks and runtime re-entry hazards.

Cleanup must never replace the original step panic. Cleanup failures on that
path become structured tracing records with the same scenario metadata.

The test seam could drift from production. Shared private construction plus one
subprocess parity scenario prevents a quiet fork.

Wrapping the subprocess world in `HarnessAdapter` would preserve startup cost,
blocking I/O, the port race, and weak task diagnostics.

Entering a harness runtime around `request.run` would trigger the one-poll
async-step limitation in v0.6.0. Repeatedly calling `Runtime::block_on` from
steps would also risk nested-runtime panics as soon as an async step appears.

Starting the server before the runner would require metadata tags to select a
database fixture. Lazy startup preserves the readable `Given` contract and
avoids a hidden tag-to-function registry.

Generalizing now would require associated types for preamble, codec, client,
factory, database, configuration, and errors. That surface should emerge from
two working applications, not speculative type parameters.

A byte adapter cannot force `WireframePair` to fit because the mismatch occurs
at the client's transport codec and preamble typestate.

The connection-model migration is separately verified as a candidate in issue
767 (PR #911), so the harness can build directly on the published lifecycle
handle rather than a local wrapper.

## 12. Blockers to close before implementation

Table 2 lists what must be settled before the harness is built. The first four
block the first implementation. The fifth blocks only the end state in which
mxd deletes its local lifecycle wrapper.

| No. | Blocker                                              | Blocks                     | Close by                                                                                                                                                                  | Tracked by    |
| --- | ---------------------------------------------------- | -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------- |
| 1   | Wireframe baseline is undecided                      | First implementation       | Confirm the harness targets the alpha2 pin with `spawn_wireframe_server_on` rather than a local wrapper.                                                                  | Roadmap 1.7.4 |
| 2   | No shared server builder exists                      | First implementation       | Landing a behaviour-preserving refactor that extracts `build_server` from `WireframeBootstrap::run`, with the daemon calling it.                                          | Issue 768     |
| 3   | The custom-harness macro contract is unproven in mxd | First implementation       | Adding `rstest-bdd-harness` as a direct dependency and a passing `tests/rstest-bdd-ui` case for a custom adapter.                                                         | Issue 769     |
| 4   | Parallel in-process servers are unproven             | Suite migration            | A spike that runs two harness scenarios concurrently and asserts isolation.                                                                                               | Roadmap 1.7.4 |
| 5   | mxd cannot adopt Wireframe v0.4.0 as written         | Upstream lifecycle harness | Candidate verified in PR #911; issue 767 has migrated mxd to v0.4.0-alpha2 with connection-owned setup state and verified the production builder/harness; awaiting merge. | Issue 767     |

_Table 2: Blockers for the planned harness, how each is closed, and where it is
tracked._

Roadmap task 1.7.4 carries the harness and lists these blockers as its
sub-tasks.

### 12.1. Decide the Wireframe baseline

The lifecycle primitive this design wanted exists in v0.4.0-alpha2, and mxd now
pins alpha2 after issue 767. The earlier v0.3.0 baseline recommendation is
superseded: the first implementation can target the published lifecycle harness
after confirming the remaining blockers in section 12.

### 12.2. Extract the shared server builder

`WireframeBootstrap::run` currently establishes the pool, builds the factory,
installs the preamble and handshake, binds, prints status lines, and runs, all
in one function. Nothing returns an unbound server, so the seam in section 8
cannot be feature-gated onto that shape.

The refactor should land on its own, before any harness code, and the existing
subprocess suites should pass unchanged across it.

### 12.3. Prove the custom-harness contract

mxd uses only the first-party `TokioHarness` today. The plan depends on four
properties that no mxd test exercises: a `Default` custom adapter accepted by
`scenarios!`, a non-unit context delivered through `#[harness_context]`, the
explicit `DefaultAttributePolicy`, and a runner that stays outside any Tokio
runtime. A compile-time case in `tests/rstest-bdd-ui` and one trivial runtime
scenario close this.

### 12.4. Prove parallel isolation

Each scenario owns its listener, database, registries, and runtime thread, but
some state is process-wide. The alpha2 migration removes the old handshake
connection-context registry, so per-connection metadata no longer lives in a
process-wide task-ID map. Tracing subscribers and metrics recorders remain
global.

The spike should still start two scenarios with different handshake
sub-versions at once and assert that each server sees its own client's metadata
and shuts down cleanly when its client has closed.

### 12.5. Wireframe v0.4.0-alpha2 migration (complete)

Issue 767 has candidate verification against `wireframe` and
`wireframe_testing` v0.4.0-alpha2 on PR #911; the migration has not yet landed
on `main`. The production application is built once and prepared immutably;
per-connection session, compatibility, peer, outbound identity and RAII cleanup
live in connection-owned setup state created from `ConnectionView<'static>`. No
task-local or task-ID handshake registry remains on the production path.

The migration's focused real-socket suites exercise the production builder and
the published `wireframe_testing::spawn_wireframe_server_on` lifecycle harness,
including two overlapping clients, invalid/stalled/aborted preambles, teardown,
preemption and runtime-drop cleanup. The owning evidence and adaptation record
are in
`docs/execplans/issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.md` and
`docs/wireframe-v0-3-0-to-v0-4-0-alpha2-migration-guide.md`.[^2] The upstream
lifecycle harness is therefore available for this design; the local
`RunningMxdServer` wrapper is no longer required to work around v0.3.0. What
remains for this document's programme is the custom harness itself and its
blockers 1 to 4, not a missing Wireframe lifecycle primitive.

### 12.6. Accepted constraints

These limit the design but do not block it:

- **One-poll async steps.** Server behavioural steps stay synchronous until
  `rstest-bdd` issue 820 ships. The driver thread makes that sufficient.
- **No cleanup variant in `HarnessError`.** Section 7's panic policy stands. An
  upstream request for a cleanup or teardown variant would let the harness
  return the error instead.
- **No raw-byte client.** Malformed-frame and partial-write scenarios stay on
  the existing raw tests until the follow-up client lands.
- **No Hotline-capable `WireframeClient`.** mxd keeps its own typed client.

## 13. Recommendation

Implement `MxdWireframeHarness` in `test-util` as a synchronous scenario façade
over a dedicated Tokio driver thread, against the repository's pinned
`rstest-bdd` and Wireframe v0.4.0-alpha2 crates. First close the remaining
blockers in section 12: confirm the baseline (alpha2 is verified), land the
shared unbound server builder, and prove the custom-harness macro contract.
Then build the driver on the published `spawn_wireframe_server_on` lifecycle
harness, and prove parallel isolation before migrating suites.

Reuse `wireframe_testing::unused_listener` immediately, and use its codec and
observability tools where their constraints fit. Do not use `WireframePair`,
and do not propose a generic pair upstream on mxd's behalf.

The Wireframe v0.4.0-alpha2 migration in issue 767 is complete; mxd can use
`spawn_wireframe_server_on` and swap out the local lifecycle wrapper without
redesigning Gherkin steps, the driver protocol, or the `rstest-bdd` context
contract. Blocker 5 is closed; blockers 1 to 4 remain for the harness programme.

[^1]: `rstest-bdd` issue 820, "Support multi-poll async steps in harness-driven
    Tokio scenarios": <https://github.com/leynos/rstest-bdd/issues/820>

[^2]: mxd issue 767, "Migrate from wireframe v0.3.0 to v0.4.0":
    <https://github.com/leynos/mxd/issues/767>
