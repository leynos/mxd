# Verification strategy

This document describes how mxd verifies correctness-critical behaviour with
Temporal Logic of Actions (TLA+) and the TLA+ Model Checker (TLC), the
Stateright model checker, and the Kani bounded verifier for Rust. It complements
`docs/design.md` and the wireframe migration plans by describing the boundary
between domain logic and adapters and by making verification a deliverable of
each roadmap step.

## Goals and scope

- Treat verification as a first-class deliverable alongside implementation.
- Exhaustively explore domain state transitions and concurrency interleavings.
- Pin protocol invariants such as handshake gating, privilege enforcement,
  drop box hiding, and news threading consistency.
- Keep verification artefacts co-located with code and easy to run locally.

Non-goals:

- Prove performance targets, throughput, or database liveness.
- Model external services in detail beyond their adapter contracts.

## Verification boundaries

Verification assumes the domain core is expressed as a deterministic transition
system:

- Server-wide and per-session state, captured in `DomainState`.
- `DomainEvent` for semantic inputs.
- Semantic outputs represented by `DomainEffect`.
- Pure transitions via `step(state, event) -> (state', effects)`.

Adapters (wireframe framing, persistence, object storage) translate between I/O
and the domain. This keeps verification focused on semantics rather than
transport details.

## Tooling layers

### TLA+/TLC

TLA+ expresses high-level behaviour and invariants with a small state model.
The TLC model checker explores finite configurations and produces
counterexample traces.

Use TLA+ when:

- verifying state-machine progression (handshake -> login -> online),
- specifying permissions and visibility rules, and
- checking sequencing and threading invariants in news and file flows.

Specs live under `crates/mxd-verification/tla/` with a `.tla` and matching
`.cfg` file per subsystem.

### Stateright

Stateright model-checks executable Rust actors and can share types with the
domain crate. Use it to explore interleavings of multiple clients, retries, and
out-of-order delivery.

Use Stateright when:

- concurrency or ordering matters (presence updates, chat, file uploads),
- domain logic must remain deterministic under reordering, and
- effects must be gated by authentication or privileges.

Models live in `crates/mxd-verification/` and call the domain `step` function
directly where it is available. Some models (such as session gating) encode
protocol semantics in isolation to keep the verification crate
dependency-light. Properties should assert both state invariants and effect
safety.

The session gating Stateright model lives in
`crates/mxd-verification/src/session_model` and explores login, logout,
privilege checks, and out-of-order delivery across multiple concurrent clients.
It asserts that privileged effects never occur before authentication and that
insufficient privileges are rejected.

### Kani

Kani is a bounded verifier for Rust. Use it for small, pure functions with
clear preconditions and invariants.

Use Kani when:

- validating codecs, parsers, and parameter encoders,
- proving pointer-like linkage updates (news threading), and
- locking down permission table mapping and predicate logic.

Harnesses live adjacent to the code they verify and compile only under
`#[cfg(kani)]`. One exception lives outside that gate: the independent protocol
oracle literals sit in `src/transaction/mod.rs` and the compile-time equality
assertions that tie `MAX_PAYLOAD_SIZE` and `MAX_FRAME_DATA` to them live in
`src/transaction/oracle_assertions.rs`, which `src/transaction/mod.rs`
includes, so every ordinary build enforces them, not only `make kani`. Kani's
codec harness imports the same oracle constants, so the literals are defined
once. The `tests/rstest-bdd-ui` trybuild suite includes the same
`oracle_assertions.rs` source with a matching-limit pass fixture and two
deliberately drifted compile-fail fixtures, so the negative controls are
reproducible in CI.

Five framing harnesses cover transaction framing invariants in
`src/transaction/reader/kani.rs`, `src/wireframe/codec/kani.rs`, and
`src/header_util/kani.rs`: first-header and continuation validation against
independent protocol predicates in the reader, header validation against the 1
MiB and 32 KiB protocol literals and contiguous fragment offsets for payloads
up to 64 KiB through two physical fragments in the codec, and transaction ID
echoing in the reply header. The reader's configured limit is 64 bytes with
one-over assumptions; fragment coverage stops at 64 KiB through at most two 32
KiB fragments; the reply-header harness excludes payload-length overflow. The
header and fragment harnesses compare against independent protocol literals (1
MiB, 32 KiB) rather than deriving their expectations from the production
constants. The codec harness exercises `validate_header` and
`for_each_fragment_range`, not `HotlineFrameCodec::wrap_payload` or the frame
encoder; frame tests cover those encoding paths separately, including the
`HotlineFrameEncoder` fail-closed rejections for `HotlineFrame::Invalid` and
`HotlineFrame::InboundEnvelope` (both `InvalidData` with an empty destination
buffer) and byte-for-byte agreement with `HotlineCodec` for an outbound
transaction. Independent predicates are test assertions. The compile-time
oracle equality is guarded by two recorded compile-fail fixtures in
`tests/rstest-bdd-ui`: each drifts one production limit one byte above its
oracle literal and expects the `E0080` evaluation failure carrying the custom
oracle message. The ExecPlan also records the earlier manual negative-control
runs that mutated each production constant and observed the same normal-build
compile failure.

Six compatibility and policy harnesses in `src/wireframe/compat/kani.rs` and
`src/wireframe/compat_policy/kani.rs` assert the exact `0xff` complement and
round-trip for bounded byte slices, Data-field transformation and round-trip,
exclusion of Name and numeric fields, and sub-version/version gating against
independent threshold literals (2, 151, 190). The four-byte field witnesses are
bounded; symbolic slice lengths are covered from zero through eight bytes for
the byte transform, while payload vectors use fixed witnesses to stay within
Kani's memory envelope. These proofs do not cover Tokio concurrency, connection
lifecycle interleavings, or unbounded payloads; real-socket lifecycle tests and
RAII inspection carry those obligations. The budget arithmetic and assembly
state-machine properties below are separate from Kani; the budget mutation
controls do not establish Kani fault sensitivity, and no Kani mutation run is
claimed.

### Property tests (`proptest`)

For sampled, deterministic exploration of small pure state machines and
arithmetic boundaries, mxd uses `proptest` alongside the named and `rstest`
tests. These tests are bounded samples rather than exhaustive proofs:

- `src/server/wireframe/budget_properties.rs` and its step runner/model in
  `src/server/wireframe/budget_sequence_model.rs` generate first-frame,
  continuation and expiry sequences for the configured message-assembly caps
  and compare admission and `total_charged_bytes()` with an independent
  live-partial charge model (`header + body + 64`) across duplicate,
  out-of-sequence, declared-total, concurrent-cap and terminal-release paths.
- `src/server/wireframe/budget_arithmetic_properties.rs` checks aggregate
  admission against `header + body + 64` and pins the production budgets and
  assembly configuration to the protocol literals at boundary values.
- `src/wireframe/context_cleanup_tests.rs` generates pre-cleanup histories and
  normal, drop and panic-unwinding paths, checking that session, compatibility
  and presence registrations are released at most once, one disconnect
  notification is delivered, and one teardown log event is emitted.

The properties use bounded sizes and case counts, so they complement rather
than replace the Kani harnesses, real-socket lifecycle suites and mutation
controls described above.

### Loom

Loom model-checks Rust code that shares state between threads. It runs a test
many times, choosing a different interleaving of every lock acquisition each
time, until it has explored every interleaving within a preemption bound. It
can only schedule operations performed through its own primitives, so code
under a Loom model must lock with `loom::sync::Mutex` rather than the standard
library's.

Use Loom when:

- several tasks mutate one piece of mxd-owned state behind a lock, and
- the contract is about what concurrent callers observe, such as unique IDs,
  isolation between connections, or results a serial order would produce.

The `mxd` crate cannot be built under `--cfg loom`: Tokio compiles its
networking out in that configuration. The shared-state logic Loom checks
therefore lives in `crates/mxd-concurrency` (see "Shared-state kernels" in
`docs/design.md`), a crate with no dependencies whose lock resolves to Loom's
under `--cfg loom` and to the standard library's otherwise. Production calls
those kernels, so the models exercise the code the server runs rather than a
copy of it.

| Kernel                    | Production caller                 | Models                                          |
| ------------------------- | --------------------------------- | ----------------------------------------------- |
| `presence::PresenceTable` | `mxd::presence::PresenceRegistry` | `crates/mxd-concurrency/tests/loom_presence.rs` |

The models assert:

- two connections coming online together get distinct presence IDs, and each
  sees the other as a peer exactly as some serial order would have it;
- a departure racing an arrival leaves a result one of the two serial orders
  produces;
- an updating connection keeps its presence ID beside an arrival; and
- a reader never sees an entry without its assigned ID.

Each model uses two threads, the model's own included, and runs at
`LOOM_MAX_PREEMPTIONS=3`. Every model builds a fresh table, so no state
survives from one explored interleaving to the next.

Outside the model, by design:

- the routes' shared session, a `tokio::sync::Mutex`. Loom cannot schedule
  Tokio's own primitives from a downstream crate. The session's gating
  semantics are covered by the Stateright session model instead;
- connection-owned lifecycle state (`ConnectionState` and the weak
  `ConnectionCompatBridge` keyed by Wireframe `ConnectionId`). The old task-ID
  `ContextRegistry` and its Loom model were removed with the handshake
  registry; there is no shared kernel equivalent to model here, so real-socket
  lifecycle tests, RAII cleanup tests, and the cleanup property test cover this
  state without a Loom replacement; and
- networking, the database, and wall-clock time.

Assurance is bounded. Loom explores every interleaving within its preemption
bound for the participants each model names. That is a strong statement about a
bounded space, not a proof for all executions.

Each assertion was shown able to fail. Four mutations were each applied alone
and rejected: splitting the upsert's or the removal's critical section in two,
reallocating an updating connection's ID, and inserting an entry before
assigning its ID. The two split critical sections can only be observed between
two acquisitions of the lock, so their rejection shows the models explore
interleavings rather than run one.

## TLA+ specifications

### Handshake specification (MxdHandshake.tla)

The handshake spec models the server-side state machine for client connections.
It verifies:

- Error codes correctly map to validation failures (INVALID,
  UNSUPPORTED_VERSION, TIMEOUT)
- TIMEOUT error code implies timeout condition (ticks elapsed >= threshold)
- Ready state is only reachable with valid protocol ID and supported version
- Ready and Error states are mutually exclusive

The specification uses discrete time ticks rather than real time to abstract
timing while preserving timeout semantics. With `MaxClients = 3` and
`TimeoutTicks = 5`, TLC explores approximately 10⁶ states.

For screen readers: The following state diagram illustrates the handshake state
machine modelled in `MxdHandshake.tla`.

```mermaid
stateDiagram-v2
    [*] --> Idle

    state Idle
    state AwaitingHandshake
    state Validating
    state Ready
    state Error

    Idle --> AwaitingHandshake: ClientConnect

    AwaitingHandshake --> Validating: ReceiveHandshake
    AwaitingHandshake --> Error: Timeout
    AwaitingHandshake --> AwaitingHandshake: Tick

    Validating --> Ready: Validate OK
    Validating --> Error: Validate INVALID or UNSUPPORTED_VERSION

    Ready --> Idle: ClientDisconnect
    Error --> Idle: ClientDisconnect
```

*Figure 1: Handshake state machine. Connections begin in Idle and transition
through AwaitingHandshake and Validating to reach either Ready (success) or
Error (invalid protocol, unsupported version, or timeout). Terminal states
return to Idle on disconnect.*

Run locally with:

```sh
make tlc-handshake
```

The script pulls `ghcr.io/leynos/mxd/mxd-tlc:latest` automatically. For local
development with a modified Dockerfile, build and use a local image:

```sh
docker build -t mxd-tlc -f crates/mxd-verification/Dockerfile .
TLC_IMAGE=mxd-tlc make tlc-handshake
```

## Deliverables and workflow

Each implementation step in `docs/roadmap.md` includes an explicit verification
deliverable. Choose the tool that best matches the risk:

- TLA+ for abstract state machines and policy invariants.
- Stateright for executable models and interleavings.
- Kani for sharp, local invariants and panic freedom.

Any counterexample trace should become a regression test that replays the
failing sequence through the domain `step` function.

For screen readers: The following flowchart outlines the decision path for
choosing TLA+/TLC, Stateright, or Kani for a new roadmap task.

```mermaid
graph TD
  A[New roadmap task or subsystem] --> B{What is the primary risk?}

  B -->|State machine progression or policy invariants| C[Use TLA+ and TLC]
  C --> C1["Write spec in crates/mxd-verification/tla"]
  C1 --> C2[Define invariants and bounds in cfg]
  C2 --> C3[Run TLC locally and in CI]

  B -->|Concurrency or ordering across clients| D[Use Stateright]
  D --> D1["Model actors in mxd-verification crate"]
  D1 --> D2[Call domain step function from model]
  D2 --> D3[Define safety and liveness properties]
  D3 --> D4[Run Stateright via cargo test]

  B -->|Local invariants or panic freedom in Rust code| E[Use Kani]
  E --> E1[Identify small pure functions or helpers]
  E1 --> E2["Write Kani harnesses under #[cfg(kani)]"]
  E2 --> E3[Run cargo kani for selected harnesses]

  C3 --> F[Integrate verification status into roadmap acceptance criteria]
  D4 --> F
  E3 --> F
```

## Continuous integration

The continuous integration (CI) pipeline runs a fast verification subset on
every pull request:

- Stateright models with conservative bounds,
- the highest-value Kani harnesses, and
- TLC checks for the most critical specs.

Nightly jobs run deeper bounds and the full verification set. Failures should
publish counterexample artefacts for triage.

The Loom models run daily at 17:30 UTC and on manual dispatch in
`.github/workflows/loom.yml`. A pull request touching the kernels runs
`.github/workflows/loom-check.yml` instead, which lints and compiles the models
under `--cfg loom` without exploring them; a passing compile/lint check is not
an interleaving result. `make test-loom` on the candidate worktree performs the
bounded exploration and checks the expected model list. See "Loom models" in
`docs/developers-guide.md`.

## Running locally

```sh
# TLC via Makefile (pulls ghcr.io image automatically)
make tlc-handshake

# TLC via Docker directly
./scripts/run-tlc.sh crates/mxd-verification/tla/MxdHandshake.tla

# Stateright models (bounded)
cargo test -p mxd-verification -- --nocapture

# Session gating model (explicit harness)
cargo test -p mxd-verification --test session_gating -- --nocapture

# Loom models (bounded, checked against the expected-model list)
make test-loom

# Kani harnesses (transaction framing invariants)
cargo kani -p mxd --harness kani_validate_header_matches_predicate
cargo kani -p mxd --harness kani_fragment_ranges_cover_payload
cargo kani -p mxd --harness kani_validate_first_header_matches_predicate
cargo kani -p mxd --harness kani_validate_continuation_frame_matches_predicate
cargo kani -p mxd --harness kani_reply_header_echoes_id

# Kani harnesses (compatibility invariants)
cargo kani -p mxd --harness kani_xor_bytes_matches_complement_and_round_trip
cargo kani -p mxd --harness kani_xor_payload_transforms_data_field_four_bytes
cargo kani -p mxd --harness kani_xor_payload_preserves_name_field
cargo kani -p mxd --harness kani_xor_payload_preserves_numeric_field
cargo kani -p mxd --harness kani_client_kind_sub_version_precedence
cargo kani -p mxd --harness kani_login_extras_boundary_gate
```
