//! Tests for fail-closed routing diagnostics.
//!
//! These cases verify that missing or invalid connection setup state emits a
//! structured debug event with the fixed error category, operation, transaction
//! identity and connection identifier, while preserving the existing error
//! reply and never logging raw frame payloads.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use rstest::rstest;
use tracing::Level;
use wireframe::{
    app::ConnectionView,
    middleware::{HandlerService, Service, ServiceRequest, Transform},
    session::ConnectionId,
};

use super::{
    super::{TransactionMiddleware, TransactionMiddlewareConfig, dispatch_spy},
    helpers::{build_frame, runtime},
    middleware_cases::SpyService,
};
use crate::{
    field_id::FieldId,
    transaction::parse_transaction,
    transaction_type::TransactionType,
    wireframe::{
        context::ConnectionState,
        router::WireframeRouter,
        test_helpers::tracing::RecordingSubscriber,
    },
};

#[rstest]
#[case::missing_state(false, "missing_connection_state")]
#[case::invalid_state(true, "invalid_connection_state")]
fn fail_closed_routing_logs_category_without_payload(
    #[case] include_invalid_state: bool,
    #[case] expected_category: &str,
) {
    let rt = runtime().expect("runtime");
    let middleware = TransactionMiddleware::new(TransactionMiddlewareConfig {
        router: WireframeRouter::new(),
        pool: crate::wireframe::test_helpers::dummy_pool(),
    });
    let calls = Arc::new(AtomicUsize::new(0));
    let service = HandlerService::from_service(0, SpyService::new(Arc::clone(&calls)));
    let wrapped = rt.block_on(middleware.transform(service));
    dispatch_spy::clear();
    let frame = build_frame(
        TransactionType::Login,
        4242,
        &[(FieldId::Login, b"alice"), (FieldId::Password, b"secret")],
    )
    .expect("login frame encodes");
    let state = ConnectionState::invalid();
    let view = ConnectionView::detached()
        .with_connection_id(ConnectionId::new(77))
        .with_peer_addr(Some(
            "127.0.0.1:12345".parse().expect("fixture peer address"),
        ))
        .with_state(&state);
    let request = if include_invalid_state {
        ServiceRequest::new(frame, None).with_connection(view)
    } else {
        ServiceRequest::new(frame, None)
    };
    let subscriber = RecordingSubscriber::default();
    let dispatch = tracing::Dispatch::new(subscriber.clone());
    let response = tracing::dispatcher::with_default(&dispatch, || {
        rt.block_on(wrapped.call(request))
            .expect("fail-closed middleware call must succeed")
    });
    let reply = parse_transaction(response.frame()).expect("reply parses");
    assert_eq!(reply.header.error, 3, "fail-closed error code");
    assert_eq!(reply.header.id, 4242, "reply keeps request id");
    assert_eq!(calls.load(Ordering::SeqCst), 0, "inner handler not called");
    assert!(dispatch_spy::take().is_empty(), "no dispatch recorded");
    let events = subscriber.take_events();
    let diagnostic = events
        .iter()
        .find(|event| event.level() == Level::DEBUG)
        .expect("fail-closed debug event");
    assert_eq!(
        diagnostic.field("operation"),
        Some("route_request"),
        "operation field"
    );
    assert_eq!(
        diagnostic.field("error_category"),
        Some(expected_category),
        "category field"
    );
    let expected_ty = u16::from(TransactionType::Login).to_string();
    assert_eq!(
        diagnostic.field("ty"),
        Some(expected_ty.as_str()),
        "transaction type"
    );
    assert_eq!(diagnostic.field("id"), Some("4242"), "transaction id");
    let expected_connection_id = if include_invalid_state {
        Some("77")
    } else {
        None
    };
    assert_eq!(
        diagnostic.field("connection_id"),
        expected_connection_id,
        "connection id is recorded only when the view supplies it"
    );
    assert!(
        !events.iter().any(|event| event.field("payload").is_some()),
        "raw frame payloads must not be logged"
    );
}
