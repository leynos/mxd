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
`#[cfg(kani)]`.

The transaction framing harnesses use the following inclusive byte bounds.

- In `src/transaction/reader/kani.rs`, `KANI_MAX_TOTAL` is 64. First-header
  total and data sizes range up to 65, including the first size over the limit.
  The continuation check allows up to 64 remaining bytes and a next data size
  up to 65. Both reader proofs compare shared admission against independent
  predicates. These bounds do not exercise the 32 KiB frame ceiling.
- In `src/wireframe/codec/kani.rs`, header validation explores total sizes
  through 1,048,577 and data sizes through 32,769. Each range includes one byte
  beyond the corresponding production limit.
- The codec consistency proof compares two independent headers over the full
  scalar ranges. Flags, reply status, type, ID, error and total size must
  agree. Fragment data sizes vary independently. Separate admission checks
  enforce their limits.
- The same codec module bounds fragment sizing to two 32,768-byte frames
  (`KANI_MAX_FRAGMENTS = 2`) with `#[kani::unwind(3)]`. The symbolic `u16`
  length reaches 65,535 bytes, so the proof excludes the exact 65,536-byte
  endpoint and longer sequences.
- In `src/header_util/kani.rs`, the reply proof checks transaction ID echoing
  for `usize` payload lengths through `u32::MAX` (4,294,967,295). It makes no
  claim about larger lengths on wider targets.

Roadmap item 1.5.4 extends Kani coverage to compatibility invariants in
`src/wireframe/compat/kani.rs` and `src/wireframe/compat_policy/kani.rs`. These
harnesses prove XOR encode/decode round-trips for bounded payloads and
sub-version/version gating behaviour for bounded handshake and login values,
without panics.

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

| Kernel                     | Production caller                                  | Models                                          |
| -------------------------- | -------------------------------------------------- | ----------------------------------------------- |
| `presence::PresenceTable`  | `mxd::presence::PresenceRegistry`                  | `crates/mxd-concurrency/tests/loom_presence.rs` |
| `context::ContextRegistry` | `mxd::wireframe::connection`'s task-keyed registry | `crates/mxd-concurrency/tests/loom_context.rs`  |

The models assert:

- two connections coming online together get distinct presence IDs, and each
  sees the other as a peer exactly as some serial order would have it;
- a departure racing an arrival leaves a result one of the two serial orders
  produces;
- an updating connection keeps its presence ID beside an arrival;
- a reader never sees an entry without its assigned ID; and
- concurrent connection tasks each see and remove only their own context,
  while another live connection's context survives.

Each model uses two threads, the model's own included, and runs at
`LOOM_MAX_PREEMPTIONS=3`. Every model builds a fresh table or registry, so no
state survives from one explored interleaving to the next.

Outside the model, by design:

- the process-wide `OnceLock` holding the context registry, Tokio's task
  identifiers and task-local storage, which are the environment the kernel is
  called from;
- the routes' shared session, a `tokio::sync::Mutex`. Loom cannot schedule
  Tokio's own primitives from a downstream crate. The session's gating
  semantics are covered by the Stateright session model instead; and
- networking, the database, and wall-clock time.

Assurance is bounded. Loom explores every interleaving within its preemption
bound for the participants each model names. That is a strong statement about a
bounded space, not a proof for all executions.

Each assertion was shown able to fail. Five mutations were each applied alone
and rejected: splitting the upsert's or the removal's critical section in two,
reallocating an updating connection's ID, inserting an entry before assigning
its ID, and storing a context by copying the map out of the lock and back. The
two split critical sections and the copy-on-write store can only be observed
between two acquisitions of the lock, so their rejection shows the models
explore interleavings rather than run one.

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
under `--cfg loom` without exploring them. See "Loom models" in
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
cargo kani -p mxd --harness kani_fragment_consistency_matches_identity
cargo kani -p mxd --harness kani_fragment_ranges_cover_payload
cargo kani -p mxd --harness kani_validate_first_header_matches_predicate
cargo kani -p mxd --harness kani_validate_continuation_frame_matches_predicate
cargo kani -p mxd --harness kani_reply_header_echoes_id

# Kani harnesses (compatibility invariants)
cargo kani -p mxd --harness kani_xor_bytes_round_trip_bounded
cargo kani -p mxd --harness kani_xor_payload_round_trip_text_fields_bounded
cargo kani -p mxd --harness kani_client_kind_sub_version_precedence
cargo kani -p mxd --harness kani_login_extras_boundary_gate
```
