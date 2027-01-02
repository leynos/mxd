# Wireframe v0.3.0 to v0.4.0-alpha2 migration guide

This guide records the repository migration from `wireframe` v0.3.0 to the
published `wireframe` v0.4.0-alpha2 (and matching `wireframe_testing`
v0.4.0-alpha2). It is adapted from the upstream migration material at tag commit
`109b9b67c69c6325fba743959c817e5c0c8bdd52`, keeping only the changes that
affect mxd and noting where mxd differs from upstream examples.

## Provenance

- `wireframe = "0.4.0-alpha2"` and
  `wireframe_testing = "0.4.0-alpha2"` resolve uniquely in `Cargo.lock`.
- Upstream tag commit: `109b9b67c69c6325fba743959c817e5c0c8bdd52`.
- Upstream `docs/v0-4-0-migration-guide.md` SHA-256:
  `044e540ce8d0d91977c037630377a532a2b5e29777d1e5f801b0a18b58a47e07`.
- Upstream `docs/v0-3-0-to-v0-4-0-migration-guide.md` SHA-256:
  `50c3f84c4cea1427479b70cfda7ce9e799b5ad40365078f6f3b3649853bbbb1b`.
- Upstream `docs/v0-4-0-alpha2-release-notes.md` SHA-256:
  `1a97c1a2610510ae667650817efdc4366454060d16236941111b3610ee98c005`.
- Upstream `docs/users-guide.md` SHA-256:
  `ef610dc21c54c1abaabb68436fc6d3e06c0e25c698bc92b97bdfd2fa09b1ae1e`.

## Version resolution and dependency requirements

Use caret requirements in `Cargo.toml`:

```toml
[dependencies]
wireframe = "0.4.0-alpha2"

[dev-dependencies]
wireframe_testing = "0.4.0-alpha2"
```

`Cargo.lock` must contain exactly one version of each crate. Both alpha2 crates
declare `rust-version = "1.95"`, so Rust 1.95 is the compilation floor for mxd;
the repository toolchain for reproducible development builds remains
`nightly-2026-12-01`. Verify the floor with
`cargo +1.95 check --offline --locked --features "sqlite test-support"` for
`--lib` and `--tests`; the developers' guide records the checked result.

## The application is built once per server

v0.3.0 called the application factory once per accepted connection. v0.4.0
alpha2 builds and prepares one immutable application per server run and shares
it across workers and connections. `WireframeServer::new` remains available as
a startup-only factory that is evaluated once per server run, but the clearer
path for an already-built graph is `WireframeServer::from_app`. Replace a
per-connection factory with an application built from shared dependencies and
passed to `WireframeServer::from_app`:

```rust,ignore
let builder = ApplicationBuilder { pool, argon2, presence };
let server = builder.build_server()?;
```

Application preparation validates routes, push templates and budgets before any
worker accepts connections. A preparation failure therefore cannot announce
readiness. Request-scoped state belongs in setup, not in the application
factory.

## Connection view and setup state

Register per-connection state with `on_connection_setup`. The callback receives
a `ConnectionView<'static>` containing the published `ConnectionId`, the
accepted socket's real `peer_addr`, and the decoded preamble. Return one state
value; middleware and handlers retrieve it through
`request.connection().state::<T>()`.

mxd's `ConnectionState` owns the session mutex, negotiated `XorCompatibility`
and `ClientCompatibility`, the domain `Context` (including the real peer), the
outbound connection/messaging pair, and the RAII registration guard. Missing
preamble, peer or connection identifier produces a fail-closed state with no
registration; outbound frames for that state are rejected by the protocol hook
and no domain dispatch or presence registration occurs.

There is no task-local or process-wide task-ID handshake store in alpha2.
`take_current_context()` and task-ID lookup registries are removed from the
production path. Do not reconstruct them in adapters.

## Protocol hooks and outbound frames

`WireframeProtocol::before_send` now observes serialized outbound frames for
handler replies and queued pushes, after codec wrapping. mxd keeps receiver
specific XOR state in an application-owned weak `ConnectionCompatBridge` keyed
by Wireframe `ConnectionId`, because alpha2 `ConnectionContext` does not lend
setup state. The hook applies one receiver-specific XOR transformation and
marks frames without valid connection state `Invalid`; missing state fails
closed instead of emitting an application reply.

The codec frame type is an enum: inbound envelopes, outbound transactions and
invalid rejects. Outbound encoding accepts only transaction frames. Map
`PushError::{Closed, QueueFull, RateLimited, FrameTooLarge}` to distinct domain
errors, and remember that a push lane held during setup refuses immediately with
`QueueFull` rather than waiting for its own drain.

`OutboundError` is a public enum in this workspace and gained the `RateLimited`
and `FrameTooLarge` variants so those push outcomes stay distinct. The crate is
unpublished (`publish = false`, version 0.1.0) and all in-repository exhaustive
matches were updated; any external exhaustive match must handle the new
variants.

## Teardown and cleanup ownership

`on_connection_teardown` receives the setup state by value after the transport
has been released. It runs once for clean endings, processing errors, decode
rejections, caught handler panics and cooperative shutdown; it is skipped when
setup never completed or the connection future is dropped/aborted. Use
connection-owned RAII guards for external registrations (session registry,
presence, compatibility bridge, outbound identity) so abrupt drop still cleans
up at most once. Presence and outbound removal fan-out is synchronous and best
effort; never hold registry locks across awaits.
`tests/wireframe_production_lifecycle_abort.rs` drops a real server runtime
while a client is online to prove the RAII path removes every registration
without invoking asynchronous teardown.

## Message assembly caps and charges

Configure `MessageAssemblyConfig` explicitly alongside `MemoryBudgets`.

- Per-message logical limit: `HOTLINE_LOGICAL_MESSAGE_BYTES`
  (1,048,596 bytes including the 20-byte header). The physical frame limit
  remains `MAX_FRAME_DATA`, 32 KiB, so a logical request still travels as
  normalized 20-byte-header fragments.
- Expiry: `IO_TIMEOUT`.
- Concurrent active assemblies: one (`max_concurrent_assemblies(1)`).
- Aggregate per-connection and in-flight budget:
  `HOTLINE_LOGICAL_MESSAGE_BYTES + MESSAGE_ASSEMBLY_ENTRY_OVERHEAD_BYTES` (64
  bytes per active partial).

Alpha2 charges the 64-byte entry overhead for every buffered partial, even an
empty one. Recalculate aggregate budgets so one exact-limit logical request
plus the entry charge fits, without widening the per-message or 32 KiB physical
fragment limits. Verify exact-fit, one-over, declared-length mismatch,
excess/concurrent and abandoned partials, expiry and charge release.

User-visible changes from v0.3.0 for fragmented requests:

- A fragmented request must complete within five seconds of its first
  fragment. When the limit passes, the server releases the partial request
  without routing it and keeps the connection open while the client is idle; if
  a later fragment of that request arrives, the server closes the connection.
  This replaces the pause-based wording, which described a timeout measured
  from the last received fragment.
- The server accepts one concurrent fragmented assembly per connection; a
  second fragmented request on the same connection is rejected and counted as a
  deserialization failure (the connection closes after repeated failures).
- Buffered partial requests count against an aggregate per-connection memory
  budget of 1,048,596 bytes (the 20-byte header plus 1 MiB payload) plus 64
  bytes per active partial; when that budget is exhausted the server rejects
  the fragmented request without routing it.

Single-frame messages bypass the assembly budget; use fragmented messages when
testing assembly caps over a socket. An independent literal oracle and
failing-before-fix mutations of the aggregate budget, maximum message size and
logical cap record that these checks detect drift. A duplicate first frame and
a continuation whose declared body length differs from the supplied bytes
retain the original partial and charge until expiry; completion, expiry and
other rejections release it.

Observability: Wireframe's metrics counters and structured logs, and mxd's
adapter counters, are no-ops until the operator installs a `metrics` recorder
and a `tracing` subscriber. The shipped `mxd` and `mxd-wireframe-server`
binaries install neither; production subscriber initialization is tracked by
issue #683, with the journald strategy described in the design guide. mxd's
adapter uses the `metrics` facade directly to emit
`mxd_outbound_push_refusals_total{error}` (fixed `OutboundError` variant) and
`mxd_route_fail_closed_total{error_category}`; refused broadcast and disconnect
fan-out pushes log a warning with only the fixed error variant and numeric
target, and fail-closed routing logs a warning with transaction context. See
the Wireframe library guide for the emitted metrics and log fields.

## Start a test server with the lifecycle harness

`wireframe_testing::spawn_wireframe_server_on` binds a supplied listener, waits
for readiness and returns `RunningWireframeServer`. The handle owns the
shutdown control, exposes `local_addr()`, `shutdown_outcome()` and an
idempotent bounded `shutdown()`, and has no blocking `Drop`: dropping it
requests shutdown synchronously. `ServerHarnessOptions` sets readiness and
shutdown bounds. Do not install a caller `ready_signal` on a server handed to
the harness; for readiness-failure or custom drain tests, bind manually with
`ready_signal`, `bind_existing_listener` and `spawn`.

## Local mxd adaptations

- `src/server/wireframe/builder.rs` holds the single production route,
  middleware, protocol, budget and preamble graph; `src/wireframe/context.rs`
  owns `ConnectionState`, and `src/wireframe/protocol.rs` owns the weak
  compatibility bridge and outbound protocol hook.
- The SQLite capability audit remains before bind, and
  `mxd-wireframe-server listening on {addr}` is flushed only after preparation
  and bind.
- Existing subprocess `TestServer` suites remain for process-boundary checks;
  focused real-socket lifecycle suites use the published alpha2 harness and the
  production builder.
- The unmodified production builder is verified with a separate two-client
  socket test covering setup/teardown wiring, 301/302 presence, plaintext and
  XOR file-list replies, continued service and clean shutdown; observed-hook
  tests cover internal registries, directed pushes and broadcasts. Kani covers
  bounded framing/XOR/policy predicates only; it does not prove Tokio
  concurrency or lifecycle interleavings, and the hosted Loom check compiles
  and lints models without exploring them.
- Coordination boundaries: issue #768 owns the shared unbound production
  builder seam and its acceptance (this branch provides `builder.rs` and
  `test_support::build_server`); issue #769 owns harness/wrapper removal; issue
  #843 owns roadmap 1.7.2 testkit coverage (left unchecked with this branch's
  alpha2 evidence as input only; #843 must revalidate testkit and budget
  assumptions against the final locked alpha2 release); issue #904 is the
  separate rstest-bdd 0.6.1 migration (PR #908), merged into `main`, so this
  branch includes the 0.6.1 requirement through its base rather than making an
  incidental version upgrade; issues #777/#781 own Hotline conformance
  decisions; #324 and #806 remain open for their own acceptance criteria. This
  migration removes the old handshake registry entirely and records
  301/302/XOR/design evidence without closing #324 or #806. PR #401's harness
  design and blocker 5 status were updated in commits `a07a807`, `3cdb0c1`, and
  `8d40c49` on the PR #401 branch to the candidate-verified status; the blocker
  closes when that owning document is merged.
- Observability boundaries: alpha2 emits logs through `log` and `tracing` and
  metrics through the `metrics` facade when the default `metrics` feature is
  enabled (mxd's default dependency features enable it). Message-assembly
  rejections are reported by `DeserFailureTracker` with `warn!` messages
  including `message assembly first frame rejected`,
  `message assembly first frame malformed`,
  `message assembly continuation frame rejected`, and
  `message assembly continuation frame length mismatch` (plus streaming
  equivalents); these cover budget, declared-total, size and
  concurrent-assembly refusals and increment
  `wireframe_errors_total{kind="deserialization"}`; codec-recovery failures
  separately increment
  `wireframe_codec_errors_total{error_type,recovery_policy}`. Expired buffered
  and streaming partials increment
  `wireframe_message_assemblies_expired_total{kind="buffered"|"streaming"}` and
  log at `debug!` (`purged expired message assemblies` on the frame path;
  streaming expiry logs its deferred and newly evicted counts). Backpressure
  logs `memory budget hard cap exceeded` at `warn!` and soft-pressure pauses at
  `debug!`. Preamble decode failures log with `operation="preamble_decode"` and
  a fixed `rejection_category`, incrementing
  `wireframe_decode_rejections_total{path="preamble",reason=...}`; semantic
  success-callback rejections increment
  `wireframe_preamble_rejections_total{reason=...}`. The alpha2 connection
  actor logs `connection opened`, `connection closed`, and aborted-connection
  events; teardown finalization logs at `debug!` or `error!` on panic. Alpha2
  also creates a per-connection `connection` span (`peer_addr`) around stream
  processing and a `prepared_connection` span (`outcome`, `elapsed_ms`) around
  prepared connection setup, middleware, processing and teardown, so adapter
  setup/teardown hooks run inside those spans; the adapter's events carry
  `connection_id` fields rather than adding a duplicate connection-scoped span
  whose guard could not cross async boundaries. mxd's adapter adds bounded
  counters `mxd_outbound_push_refusals_total{error}`,
  `mxd_route_fail_closed_total{error_category}`, lifecycle info setup/teardown
  events, and warning events for fail-closed routing and refused pushes; it
  does not duplicate alpha2 counters. mxd does not install a metrics recorder
  or tracing subscriber in the `mxd` or `mxd-wireframe-server` binaries (issue
  #683 owns production subscriber initialization, and metrics backend selection
  remains a separate design decision), so both upstream counters and adapter
  counters are no-ops unless an operator or embedding host installs them.
