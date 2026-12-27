//! Connection-scoped state for the Wireframe adapter.
//!
//! The Wireframe runtime executes each accepted TCP connection inside its own
//! Tokio task. During the Hotline handshake we need to retain the negotiated
//! metadata (sub-protocol ID and sub-version) so later routing and
//! compatibility shims can branch on the client's capabilities. This module
//! keeps handshake metadata and peer information in Tokio task-local storage so
//! connection setup can seed the app factory with the negotiated context even
//! when Tokio migrates the task across worker threads. Wireframe's synchronous
//! app factory runs after the handshake future resolves, so this module also
//! mirrors the scoped value in a task-ID keyed registry for that hand-off.

#![expect(clippy::big_endian_bytes, reason = "network protocol uses big-endian")]

use std::{cell::RefCell, net::SocketAddr, sync::OnceLock};

use mxd_concurrency::context::ContextRegistry;
use tokio::task::{self, Id};

use crate::protocol::{Handshake, VERSION};

/// Handshake parameters captured from the Hotline preamble.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandshakeMetadata {
    /// Application-specific sub-protocol identifier.
    pub sub_protocol: u32,
    /// Protocol version negotiated during the handshake.
    pub version: u16,
    /// Application-defined sub-version negotiated during the handshake.
    pub sub_version: u16,
}

impl Default for HandshakeMetadata {
    fn default() -> Self {
        Self {
            sub_protocol: 0,
            version: VERSION,
            sub_version: 0,
        }
    }
}

impl HandshakeMetadata {
    /// Return the four-byte sub-protocol tag in network byte order.
    #[must_use]
    pub const fn sub_protocol_tag(&self) -> [u8; 4] { self.sub_protocol.to_be_bytes() }
}

impl From<Handshake> for HandshakeMetadata {
    fn from(value: Handshake) -> Self {
        Self {
            sub_protocol: value.sub_protocol,
            version: value.version,
            sub_version: value.sub_version,
        }
    }
}

impl From<&Handshake> for HandshakeMetadata {
    fn from(value: &Handshake) -> Self {
        Self {
            sub_protocol: value.sub_protocol,
            version: value.version,
            sub_version: value.sub_version,
        }
    }
}

/// Connection-scoped handshake and peer metadata.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectionContext {
    handshake: HandshakeMetadata,
    peer: Option<SocketAddr>,
}

impl ConnectionContext {
    /// Create a connection context from handshake metadata.
    #[must_use]
    pub const fn new(handshake: HandshakeMetadata) -> Self {
        Self {
            handshake,
            peer: None,
        }
    }

    /// Return the handshake metadata.
    #[must_use]
    pub const fn handshake(&self) -> &HandshakeMetadata { &self.handshake }

    /// Return the peer address, if known.
    #[must_use]
    pub const fn peer(&self) -> Option<SocketAddr> { self.peer }

    /// Attach a peer address to the context.
    #[must_use]
    pub const fn with_peer(mut self, peer: SocketAddr) -> Self {
        self.peer = Some(peer);
        self
    }

    /// Consume the context and return the handshake metadata and peer address.
    #[must_use]
    pub const fn into_parts(self) -> (HandshakeMetadata, Option<SocketAddr>) {
        (self.handshake, self.peer)
    }
}

tokio::task_local! {
    static CONNECTION_CONTEXT: RefCell<Option<ConnectionContext>>;
}

/// The process-wide registry every connection task mirrors its context into.
///
/// The registry's logic is `mxd_concurrency::context::ContextRegistry`, which
/// the Loom models in that crate check with concurrent connection tasks.
fn registry() -> &'static ContextRegistry<Id, ConnectionContext> {
    static CONNECTION_CONTEXT_REGISTRY: OnceLock<ContextRegistry<Id, ConnectionContext>> =
        OnceLock::new();
    CONNECTION_CONTEXT_REGISTRY.get_or_init(ContextRegistry::default)
}

fn current_task_id() -> Option<Id> { task::try_id() }

fn store_registry_context(context: &ConnectionContext) {
    if let Some(task_id) = current_task_id() {
        registry().store(task_id, context.clone());
    }
}

fn registry_context() -> Option<ConnectionContext> {
    let task_id = current_task_id()?;
    registry().get(&task_id)
}

fn take_registry_context() -> Option<ConnectionContext> {
    let task_id = current_task_id()?;
    registry().take(&task_id)
}

/// Scope connection context metadata for the current Tokio task.
///
/// The returned future installs a task-local slot before the first poll and
/// keeps it available for the lifetime of the scoped future.
pub async fn scope_current_context<F>(context: Option<ConnectionContext>, future: F) -> F::Output
where
    F: std::future::Future,
{
    if let Some(seed_context) = context.as_ref() {
        store_registry_context(seed_context);
    }
    CONNECTION_CONTEXT
        .scope(RefCell::new(context), future)
        .await
}

/// Store connection context metadata for the current Tokio task.
///
/// When the current code is already running inside a scoped connection task,
/// the task-local slot is updated immediately. The value is also mirrored into
/// a task-ID keyed registry so synchronous app-factory code in the same Tokio
/// task can still consume it after the handshake future completes.
pub fn store_current_context(context: ConnectionContext) {
    store_registry_context(&context);
    _ = CONNECTION_CONTEXT.try_with(|cell| {
        let _previous_context = cell.borrow_mut().replace(context);
    });
}

/// Retrieve connection context metadata for the current Tokio task, if present.
///
/// Returns `None` if no metadata has been stored for this task.
#[must_use]
pub fn current_context() -> Option<ConnectionContext> {
    CONNECTION_CONTEXT
        .try_with(|cell| cell.borrow().clone())
        .ok()
        .flatten()
        .or_else(registry_context)
}

/// Take the connection context entry for the current Tokio task.
#[must_use]
pub fn take_current_context() -> Option<ConnectionContext> {
    let from_task_local = CONNECTION_CONTEXT
        .try_with(|cell| cell.borrow_mut().take())
        .ok()
        .flatten();
    from_task_local.map_or_else(take_registry_context, |context| {
        let _ = take_registry_context();
        Some(context)
    })
}

/// Report whether a stored connection context entry is visible to this task.
#[must_use]
pub fn has_current_context() -> bool { current_context().is_some() }

#[cfg(test)]
mod tests {
    //! Tests for this module.
    use rstest::rstest;
    use serial_test::serial;
    use tokio::{runtime::Builder, sync::Barrier, task};

    use super::*;

    fn metadata(sub_protocol: u32, sub_version: u16) -> HandshakeMetadata {
        HandshakeMetadata {
            sub_protocol,
            version: VERSION,
            sub_version,
        }
    }

    fn registry_count_for_metadata(metadata: &[HandshakeMetadata]) -> usize {
        registry().count(|context| metadata.contains(context.handshake()))
    }

    #[rstest]
    #[tokio::test]
    async fn stores_and_reads_metadata_in_task() {
        let meta = metadata(u32::from_be_bytes(*b"CHAT"), 7);
        let context = ConnectionContext::new(meta.clone());
        scope_current_context(None, async {
            store_current_context(context.clone());
            assert_eq!(
                current_context(),
                Some(context.clone()),
                "stores and reads metadata in task: current_context()"
            );
            assert_eq!(
                context.handshake().sub_protocol_tag(),
                *b"CHAT",
                "stores and reads metadata in task"
            );
            let _ = take_current_context();
            assert!(
                current_context().is_none(),
                "stores and reads metadata in task: expected current_context().is_none()"
            );
            assert!(
                !has_current_context(),
                "stores and reads metadata in task: expected !has_current_context()"
            );
        })
        .await;
    }

    #[rstest]
    #[tokio::test]
    async fn isolates_metadata_between_tasks() {
        let first = task::spawn(async {
            let meta = metadata(1, 1);
            let context = ConnectionContext::new(meta.clone());
            scope_current_context(None, async move {
                store_current_context(context.clone());
                let seen = current_context();
                let _ = take_current_context();
                seen
            })
            .await
        });

        let second = task::spawn(async {
            let meta = metadata(2, 2);
            let context = ConnectionContext::new(meta.clone());
            scope_current_context(None, async move {
                store_current_context(context.clone());
                let seen = current_context();
                let _ = take_current_context();
                seen
            })
            .await
        });

        let (first_seen, second_seen) = tokio::join!(first, second);
        assert_eq!(
            first_seen
                .expect("first task panicked")
                .map(|context| context.handshake),
            Some(metadata(1, 1)),
            "isolates metadata between tasks"
        );
        assert_eq!(
            second_seen
                .expect("second task panicked")
                .map(|context| context.handshake),
            Some(metadata(2, 2)),
            "isolates metadata between tasks"
        );
        assert!(
            !has_current_context(),
            "isolates metadata between tasks: expected !has_current_context()"
        );
    }

    #[rstest]
    fn preserves_context_across_await_on_multi_worker_runtime() {
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("build multi-worker runtime");
        let barrier = std::sync::Arc::new(Barrier::new(2));

        runtime.block_on(async {
            let meta = metadata(u32::from_be_bytes(*b"CHAT"), 9);
            let context = ConnectionContext::new(meta.clone());
            let task_barrier = barrier.clone();

            let seen = task::spawn(async move {
                scope_current_context(Some(context.clone()), async move {
                    task_barrier.wait().await;
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                    take_current_context()
                })
                .await
            });

            barrier.wait().await;
            assert_eq!(
                seen.await.expect("context task panicked"),
                Some(ConnectionContext::new(meta)),
                "preserves context across await on multi worker runtime"
            );
        });
    }

    #[rstest]
    #[tokio::test]
    async fn scopes_context_for_post_handshake_handoff() {
        let context = ConnectionContext::new(metadata(u32::from_be_bytes(*b"CHAT"), 5));
        let scoped_context = context.clone();

        let handed_off = task::spawn(async move {
            scope_current_context(Some(scoped_context), async {}).await;
            take_current_context()
        })
        .await
        .expect("handoff task panicked");

        assert_eq!(
            handed_off,
            Some(context),
            "scopes context for post handshake handoff: handed_off"
        );
    }

    #[rstest]
    #[tokio::test]
    #[serial]
    async fn reports_registry_entry_count() {
        let tracked_metadata = [metadata(0xfeed_0001, 1), metadata(0xfeed_0002, 2)];
        let first = ConnectionContext::new(tracked_metadata[0].clone());
        let second = ConnectionContext::new(tracked_metadata[1].clone());
        let registered_barrier = std::sync::Arc::new(Barrier::new(3));
        let release_barrier = std::sync::Arc::new(Barrier::new(3));

        let first_registered_barrier = registered_barrier.clone();
        let first_release_barrier = release_barrier.clone();
        let first_task = task::spawn(async move {
            scope_current_context(None, async move {
                store_current_context(first);
                first_registered_barrier.wait().await;
                first_release_barrier.wait().await;
                let _ = take_current_context();
            })
            .await;
        });

        let second_registered_barrier = registered_barrier.clone();
        let second_release_barrier = release_barrier.clone();
        let second_task = task::spawn(async move {
            scope_current_context(None, async move {
                store_current_context(second);
                second_registered_barrier.wait().await;
                second_release_barrier.wait().await;
                let _ = take_current_context();
            })
            .await;
        });

        registered_barrier.wait().await;
        assert_eq!(
            registry_count_for_metadata(&tracked_metadata),
            2,
            "reports registry entry count"
        );
        release_barrier.wait().await;

        first_task.await.expect("first task panicked");
        second_task.await.expect("second task panicked");
        assert_eq!(
            registry_count_for_metadata(&tracked_metadata),
            0,
            "reports registry entry count"
        );
    }
}
