# Architectural decision record (ADR) 0005: Outbound push and broadcast policy

## Status

Accepted (2026-12-30). Outbound broadcasts attempt every live receiver and
return the first refusal; disconnect fan-out and broadcasts use non-blocking
`try_push` with `PushPolicy::ReturnErrorIfFull`; push failures remain distinct;
and a setup-held push lane refuses a full push immediately.

## Date

2026-12-30.

## Context and problem statement

Wireframe v0.4.0-alpha2 publishes each connection's push handle in the shared
`SessionRegistry` before connection setup and runs `before_send` for queued
frames. Presence updates, directed pushes, broadcasts, and disconnect
notifications therefore cross a shared application and connection-owned
outbound state that may disappear while another connection is still draining
its queue. The adapter must not let one stalled or closing receiver block
cleanup or a healthy peer, and callers still need to distinguish queue
capacity, closed lanes, rate limiting, and oversized frames.

## Decision drivers

- Keep disconnect cleanup synchronous and cancellation-safe.
- Let one stalled or full receiver fail without stopping delivery to healthy
  peers.
- Preserve the distinction between push failure modes at the domain boundary.
- Refuse pushes during setup rather than waiting for a lane that cannot drain
  until setup returns.
- Keep the policy at the Wireframe adapter boundary.

## Requirements

### Functional requirements

- A broadcast attempts every live receiver and reports the first error.
- Disconnect fan-out and broadcasts do not await queue capacity.
- Full push lanes during setup refuse immediately.
- `QueueFull`, `Closed`, `RateLimited`, and `FrameTooLarge` remain distinct.

### Technical requirements

- Use Wireframe's `PushHandle::try_push` with
  `PushPolicy::ReturnErrorIfFull` for non-blocking fan-out.
- Perform registration removal and disconnect fan-out at most once per
  connection.
- Keep `SessionRegistry` lookups short and never hold registry locks across an
  await.

## Options considered

### Option A: Await capacity for every push

This preserves delivery attempts for healthy receivers but lets a stalled peer
delay broadcast and disconnect cleanup, and can deadlock a push attempted while
the target connection is still in setup.

### Option B: Drop non-blocking refusals

This keeps fan-out fast but hides delivery failures from callers and mixes
queue capacity, closed lanes, rate limiting, and oversized frames.

### Option C: Attempt all receivers with non-blocking refusal reporting

Use non-blocking `try_push` with `PushPolicy::ReturnErrorIfFull` for broadcast
and disconnect fan-out, return the first error after attempting every live
receiver, and map each `PushError` to its distinct `OutboundError` variant.

| Topic                  | Option A | Option B | Option C |
| ---------------------- | -------- | -------- | -------- |
| Stalled peer isolation | Weak     | Strong   | Strong   |
| Failure visibility     | Strong   | Weak     | Strong   |
| Setup-lane progress    | Risk     | Safe     | Safe     |
| Distinct push outcomes | Partial  | Weak     | Strong   |

_Table 1: Comparison of outbound push and broadcast policies._

## Decision outcome / proposed direction

Adopt Option C. `WireframeOutboundMessaging::broadcast` iterates over every
active handle, using `try_push` with `PushPolicy::ReturnErrorIfFull`, continues
after a refusal, and returns the first error. Disconnect fan-out uses the same
non-blocking policy so cleanup completes synchronously and at most once. The
adapter maps `PushError` to `OutboundError::QueueFull`,
`OutboundError::QueueClosed`, `OutboundError::RateLimited`, and
`OutboundError::FrameTooLarge { size, max }`; a setup-held lane therefore
refuses immediately with `QueueFull`. Direct authenticated pushes continue to
await their selected priority lane.

## Goals and non-goals

- Goals:
  - Keep one slow receiver from blocking healthy receivers or disconnect
    notification.
  - Make push refusal causes visible without embedding payloads in logs.
  - Keep cleanup idempotent across teardown, panic unwinding, and runtime drop.
- Non-goals:
  - Changing Hotline transaction bytes or receiver-specific XOR encoding.
  - Adding a second session registry or a task-ID based outbound lookup.
  - Guaranteeing delivery to a full, closed, rate-limited, or oversized lane.

## Migration plan

1. Register the connection-owned outbound identity and weak compatibility entry
   during connection setup.
2. Route directed pushes, broadcasts, and disconnect notifications through the
   shared `SessionRegistry` and `WireframeOutboundMessaging`.
3. Exercise `QueueFull`, `QueueClosed`, `RateLimited`, `FrameTooLarge`, and
   setup-lane refusal, plus at-most-once cleanup, in the outbound and lifecycle
   suites.

## Known risks and limitations

- Broadcast returns only the first error; later refusals are attempted but not
  separately returned.
- Non-blocking fan-out reports refusal rather than retrying, so a caller that
  needs retry behaviour must schedule it outside the adapter.
- Setup-lane refusal is intentionally fail-fast; callers must not rely on
  pushes succeeding before setup completes.

## Architectural rationale

The policy keeps domain handlers independent of Wireframe queue mechanics,
confines scheduling and refusal semantics to the adapter, and aligns
cancellation-safe cleanup with the connection-owned state model. It prevents a
slow receiver from turning a best-effort notification into an unbounded wait.

See the [Design Document: Wireframe outbound push and broadcast policy][design].

[design]: ../design.md#wireframe-outbound-push-and-broadcast-policy
