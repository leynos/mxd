//! Route handlers for Hotline transaction routing.
//!
//! This module provides route handler functions that bridge incoming
//! `HotlineTransaction` frames to the domain `Command` dispatcher.
//! Each handler extracts the transaction from raw bytes, converts it to
//! a domain command, processes it, and returns the reply.
//!
//! # Architecture
//!
//! Route handlers follow a consistent pattern:
//!
//! 1. Parse raw bytes into `HotlineTransaction`
//! 2. Convert to domain `Transaction` via `From` impl
//! 3. Parse into `Command` via `Command::from_transaction()`
//! 4. Execute via `Command::process_with_outbound()` using routing context
//! 5. Convert reply `Transaction` to bytes
//!
//! # Registration
//!
//! Transaction processing is integrated through middleware registered on
//! the `WireframeApp`. The middleware intercepts all frames, processes them
//! through the domain command dispatcher, and writes the reply bytes.

use std::{convert::Infallible, net::SocketAddr};

use async_trait::async_trait;
use wireframe::{
    app::Envelope,
    middleware::{HandlerService, Service, ServiceRequest, ServiceResponse, Transform},
};

#[cfg(test)]
use crate::header_util::reply_header;
#[cfg(test)]
use crate::transaction::Transaction;
#[cfg(test)]
use crate::wireframe::codec::HotlineTransaction;
use crate::{
    db::DbPool,
    transaction::FrameHeader,
    wireframe::{
        context::ConnectionState,
        router::{RouteContext as RouterRouteContext, WireframeRouter},
        telemetry,
    },
};

pub(crate) mod reply_builder;

use reply_builder::ReplyBuilder;

/// Error code for internal server failures.
const ERR_INTERNAL: u32 = 3;

fn log_fail_closed(
    (ty, id): (Option<u16>, Option<u32>),
    connection_id: Option<wireframe::session::ConnectionId>,
    error_category: &'static str,
) {
    telemetry::record_route_fail_closed(error_category);
    let connection_numeric_id = connection_id.map(|connection| connection.as_u64());
    tracing::warn!(
        operation = "route_request",
        connection_id = connection_numeric_id,
        ty,
        id,
        error_category,
        "transaction routing failed closed"
    );
}

#[cfg(test)]
pub(crate) mod dispatch_spy {
    //! Captures dispatch details for transaction routing tests.

    use std::{cell::RefCell, net::SocketAddr};

    use crate::transaction::FrameHeader;

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(crate) struct DispatchRecord {
        pub(crate) peer: SocketAddr,
        pub(crate) ty: u16,
        pub(crate) id: u32,
    }

    thread_local! {
        static RECORDS: RefCell<Vec<DispatchRecord>> = const { RefCell::new(Vec::new()) };
    }

    pub(crate) fn record(peer: SocketAddr, header: &FrameHeader) {
        RECORDS.with(|records| {
            records.borrow_mut().push(DispatchRecord {
                peer,
                ty: header.ty,
                id: header.id,
            });
        });
    }

    pub(crate) fn take() -> Vec<DispatchRecord> {
        RECORDS.with(|records| std::mem::take(&mut *records.borrow_mut()))
    }

    pub(crate) fn clear() { RECORDS.with(|records| records.borrow_mut().clear()); }
}

/// Convert a transaction to raw bytes.
#[cfg(test)]
fn transaction_to_bytes(tx: &Transaction) -> Vec<u8> { tx.to_bytes() }

/// Build an error reply transaction from a header and error code.
#[cfg(test)]
fn error_transaction(header: &FrameHeader, error_code: u32) -> Transaction {
    Transaction {
        header: reply_header(header, error_code, 0),
        payload: Vec::new(),
    }
}

/// Handle transaction parse errors by returning an error reply.
pub(crate) fn handle_parse_error(
    peer: SocketAddr,
    frame: &[u8],
    e: impl std::fmt::Display,
) -> Vec<u8> {
    ReplyBuilder::from_frame(peer, frame).parse_error(e, ERR_INTERNAL)
}

/// Handle command parsing errors by returning an error reply.
pub(crate) fn handle_command_parse_error(
    peer: SocketAddr,
    header: &FrameHeader,
    e: impl std::fmt::Display,
) -> Vec<u8> {
    ReplyBuilder::from_header(peer, header).command_parse_error(e, ERR_INTERNAL)
}

/// Handle command processing errors by returning an error reply.
pub(crate) fn handle_process_error(
    peer: SocketAddr,
    header: &FrameHeader,
    e: impl std::fmt::Display,
) -> Vec<u8> {
    ReplyBuilder::from_header(peer, header).process_error(e, ERR_INTERNAL)
}

/// Build an error reply as a `HotlineTransaction`.
///
/// # Errors
///
/// Returns a [`TransactionError`] if the codec fails to create the transaction.
/// This is unexpected for empty payloads and would indicate a bug in the codec
/// implementation.
///
/// [`TransactionError`]: crate::transaction::TransactionError
#[cfg(test)]
fn error_reply(
    header: &FrameHeader,
    error_code: u32,
) -> Result<HotlineTransaction, crate::transaction::TransactionError> {
    let tx = error_transaction(header, error_code);
    HotlineTransaction::try_from(tx)
}

/// Middleware for processing Hotline transactions.
///
/// One instance is prepared once and shared by every connection. The
/// middleware reads the connection's setup value through
/// [`ServiceRequest::connection`] and routes with that connection's session,
/// peer, compatibility state and outbound identity. Missing or invalid setup
/// state fails closed without invoking the inner handler or domain commands.
#[derive(Clone)]
pub(crate) struct TransactionMiddleware {
    router: WireframeRouter,
    pool: DbPool,
}

/// Construction parameters for [`TransactionMiddleware`].
pub(crate) struct TransactionMiddlewareConfig {
    /// Stateless Wireframe router shared by all connections.
    pub(crate) router: WireframeRouter,
    /// Database connection pool.
    pub(crate) pool: DbPool,
}

impl TransactionMiddleware {
    /// Create a new transaction middleware with the given shared dependencies.
    #[must_use]
    pub(crate) fn new(config: TransactionMiddlewareConfig) -> Self {
        Self {
            router: config.router,
            pool: config.pool,
        }
    }
}

/// Inner service that processes transactions via [`WireframeRouter`].
struct TransactionHandler {
    inner: HandlerService<Envelope>,
    router: WireframeRouter,
    pool: DbPool,
}

impl TransactionHandler {
    async fn route_request(&self, req: &ServiceRequest<'_>) -> Result<Vec<u8>, Vec<u8>> {
        let connection = req.connection();
        let peer = connection.peer_addr();
        let connection_id = connection.connection_id();
        let Some(state) = connection.state::<ConnectionState>() else {
            return Err(Self::fail_closed(
                peer,
                connection_id,
                req.frame(),
                "missing_connection_state",
            ));
        };
        if !state.is_valid() {
            return Err(Self::fail_closed(
                peer,
                connection_id,
                req.frame(),
                "invalid_connection_state",
            ));
        }
        let Some(context) = state.context() else {
            return Err(Self::fail_closed(
                peer,
                connection_id,
                req.frame(),
                "missing_connection_context",
            ));
        };
        let Some(messaging) = state.messaging() else {
            return Err(Self::fail_closed(
                peer,
                connection_id,
                req.frame(),
                "missing_outbound_messaging",
            ));
        };
        let mut session_guard = state.session().lock().await;
        let reply_bytes = self
            .router
            .route(
                req.frame(),
                RouterRouteContext {
                    peer: context.peer,
                    pool: self.pool.clone(),
                    session: &mut session_guard,
                    messaging,
                    presence: context.presence.as_ref(),
                    presence_connection_id: state.outbound_id(),
                    xor: state.xor().as_ref(),
                    client: state.client().as_ref(),
                },
            )
            .await;
        Ok(reply_bytes)
    }

    fn fail_closed(
        peer: Option<SocketAddr>,
        connection_id: Option<wireframe::session::ConnectionId>,
        frame: &[u8],
        error_category: &'static str,
    ) -> Vec<u8> {
        let builder = peer.map_or_else(
            || ReplyBuilder::from_frame_unattributed(frame),
            |addr| ReplyBuilder::from_frame(addr, frame),
        );
        log_fail_closed(builder.header_ids(), connection_id, error_category);
        builder.parse_error("missing or invalid connection setup state", ERR_INTERNAL)
    }
}

#[async_trait]
impl Service for TransactionHandler {
    type Error = Infallible;

    async fn call(&self, req: ServiceRequest<'_>) -> Result<ServiceResponse, Self::Error> {
        let reply_bytes = match self.route_request(&req).await {
            Ok(bytes) => bytes,
            Err(error_bytes) => {
                return Ok(ServiceResponse::new(error_bytes, req.correlation_id()));
            }
        };

        // Call inner service to propagate through the chain, then replace the response frame
        let mut response = self.inner.call(req).await?;
        response.frame_mut().clear();
        response.frame_mut().extend_from_slice(&reply_bytes);
        Ok(response)
    }
}

#[async_trait]
impl Transform<HandlerService<Envelope>> for TransactionMiddleware {
    type Output = HandlerService<Envelope>;

    async fn transform(&self, service: HandlerService<Envelope>) -> Self::Output {
        let id = service.id();
        let wrapped = TransactionHandler {
            inner: service,
            router: self.router,
            pool: self.pool.clone(),
        };
        HandlerService::from_service(id, wrapped)
    }
}

#[cfg(test)]
mod tests;
