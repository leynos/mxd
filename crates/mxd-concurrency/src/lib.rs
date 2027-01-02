//! Shared-state kernels of the mxd server, model-checked with Loom.
//!
//! The server keeps one piece of state that concurrent connection tasks
//! mutate: the presence table behind `mxd::presence::PresenceRegistry`. Its
//! logic lives here, in a crate with no dependencies, so that it builds under
//! `--cfg loom`. The `mxd` crate itself cannot: Tokio compiles its networking
//! out in that configuration.
//!
//! Production calls this kernel, and the Loom models in `tests/` call the same
//! kernel, so a model exercises the code the server runs rather than a copy of
//! it. What stays in `mxd` is the environment around it: protocol ordering of
//! peer lists and snapshots, and protocol error mapping. See
//! `docs/verification-strategy.md` for the boundary and the bounds.

pub mod presence;
mod sync;
