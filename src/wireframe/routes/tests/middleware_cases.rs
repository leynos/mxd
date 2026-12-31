//! Integration tests for `TransactionMiddleware` routing.

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use async_trait::async_trait;
use rstest::rstest;
use serial_test::serial;
use test_util::{AnyError, DatabaseUrl, build_test_db, setup_files_db, setup_news_db};
use tokio::runtime::Runtime;
use wireframe::{
    app::ConnectionView,
    middleware::{HandlerService, Service, ServiceRequest, ServiceResponse, Transform},
    session::{ConnectionId, SessionRegistry},
};

use super::{
    super::{TransactionMiddleware, TransactionMiddlewareConfig, dispatch_spy},
    helpers::{build_frame, runtime},
};
use crate::{
    db::DbPool,
    field_id::FieldId,
    presence::PresenceRegistry,
    transaction::parse_transaction,
    transaction_type::TransactionType,
    wireframe::{
        codec::HotlineFrame,
        context::{ConnectionRegistries, ConnectionState, ConnectionStateFactory},
        preamble::HotlinePreamble,
        protocol::ConnectionCompatBridge,
        router::WireframeRouter,
        test_helpers::preamble_bytes,
    },
};

/// Build the wrapped middleware service, peer address, and call counter.
fn setup_middleware_test(
    rt: &Runtime,
    pool: DbPool,
) -> (
    impl Service<Error: Into<AnyError>>,
    SocketAddr,
    Arc<AtomicUsize>,
    ConnectionState,
) {
    let peer: SocketAddr = match "127.0.0.1:12345".parse() {
        Ok(peer) => peer,
        Err(err) => panic!("failed to parse fixture peer address: {err}"),
    };
    let presence = Arc::new(PresenceRegistry::default());
    let router = WireframeRouter::new();
    let middleware = TransactionMiddleware::new(TransactionMiddlewareConfig {
        router,
        pool: pool.clone(),
    });
    let factory = ConnectionStateFactory::new(
        pool,
        Arc::new(argon2::Argon2::default()),
        presence,
        ConnectionRegistries::new(
            Arc::new(SessionRegistry::<HotlineFrame>::new()),
            Arc::new(ConnectionCompatBridge::new()),
        ),
    );
    let preamble = HotlinePreamble::try_from(preamble_bytes(
        *crate::protocol::PROTOCOL_ID,
        *b"CHAT",
        crate::protocol::VERSION,
        0,
    ))
    .expect("valid preamble");
    let view = ConnectionView::detached()
        .with_connection_id(ConnectionId::new(1))
        .with_peer_addr(Some(peer))
        .with_preamble(preamble);
    let state = factory.build(&view);

    let calls = Arc::new(AtomicUsize::new(0));
    let spy = SpyService::new(Arc::clone(&calls));
    let service = HandlerService::from_service(0, spy);
    let wrapped = rt.block_on(middleware.transform(service));
    (wrapped, peer, calls, state)
}

/// Route each test case through the middleware and assert success.
#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
fn execute_test_cases(
    rt: &Runtime,
    wrapped: &impl Service<Error: Into<AnyError>>,
    state: &ConnectionState,
) -> Result<(), AnyError> {
    dispatch_spy::clear();
    let cases = build_middleware_cases();
    for case in &cases {
        let params: Vec<(FieldId, &[u8])> = case
            .params
            .iter()
            .map(|(field_id, data)| (*field_id, data.as_slice()))
            .collect();
        let frame = build_frame(case.ty, case.id, &params)?;
        let view = ConnectionView::detached().with_state(state);
        let request = ServiceRequest::new(frame, None).with_connection(view);
        let response = rt.block_on(wrapped.call(request)).map_err(Into::into)?;
        let reply = parse_transaction(response.frame())?;
        assert_eq!(reply.header.error, 0, "case {} failed", case.label);
        assert_eq!(
            reply.header.ty,
            u16::from(case.ty),
            "case {} reply ty mismatch",
            case.label
        );
        assert_eq!(
            reply.header.id, case.id,
            "case {} reply id mismatch",
            case.label
        );
    }
    Ok(())
}

/// Verify dispatch spy records match the expected test cases.
fn verify_dispatch_records(peer: SocketAddr, calls: &Arc<AtomicUsize>) {
    let cases = build_middleware_cases();
    let records = dispatch_spy::take();
    let records_by_id = records_by_id(records, cases.len());
    for case in &cases {
        let Some(record) = records_by_id.get(&case.id) else {
            panic!("missing dispatch record for case {}", case.label);
        };
        assert_record_matches_case(record, case, peer);
    }
    assert_eq!(
        calls.load(Ordering::SeqCst),
        cases.len(),
        "dispatch spy must record one call per case"
    );
}

fn records_by_id(
    records: Vec<dispatch_spy::DispatchRecord>,
    expected_count: usize,
) -> HashMap<u32, dispatch_spy::DispatchRecord> {
    assert_eq!(
        records.len(),
        expected_count,
        "unexpected number of dispatch records"
    );
    let mut records_by_id = HashMap::new();
    for record in records {
        let record_id = record.id;
        let replaced = records_by_id.insert(record_id, record);
        assert!(
            replaced.is_none(),
            "duplicate dispatch record for id {record_id}"
        );
    }
    assert_eq!(
        records_by_id.len(),
        expected_count,
        "deduplicated dispatch records must match the expected count"
    );
    records_by_id
}

fn assert_record_matches_case(
    record: &dispatch_spy::DispatchRecord,
    case: &MiddlewareCase,
    peer: SocketAddr,
) {
    assert_eq!(record.peer, peer, "case {} peer mismatch", case.label);
    assert_eq!(
        record.ty,
        u16::from(case.ty),
        "case {} ty mismatch",
        case.label
    );
    assert_eq!(record.id, case.id, "case {} id mismatch", case.label);
}

#[rstest]
#[serial]
fn transaction_middleware_routes_known_types() -> Result<(), AnyError> {
    let rt = runtime()?;
    let Some(test_db) = build_test_db(&rt, setup_full_db)? else {
        return Ok(());
    };

    let (wrapped, peer, calls, state) = setup_middleware_test(&rt, test_db.pool());
    execute_test_cases(&rt, &wrapped, &state)?;
    verify_dispatch_records(peer, &calls);
    Ok(())
}

struct MiddlewareCase {
    label: &'static str,
    ty: TransactionType,
    id: u32,
    params: Vec<(FieldId, Vec<u8>)>,
}

fn build_middleware_cases() -> Vec<MiddlewareCase> {
    let article_id = 1i32.to_be_bytes().to_vec();
    let flags = 0i32.to_be_bytes().to_vec();
    vec![
        MiddlewareCase {
            label: "login",
            ty: TransactionType::Login,
            id: 901_001,
            params: vec![
                (FieldId::Login, b"alice".to_vec()),
                (FieldId::Password, b"secret".to_vec()),
            ],
        },
        MiddlewareCase {
            label: "file_list",
            ty: TransactionType::GetFileNameList,
            id: 901_002,
            params: Vec::new(),
        },
        MiddlewareCase {
            label: "news_category_list",
            ty: TransactionType::NewsCategoryNameList,
            id: 901_003,
            params: Vec::new(),
        },
        MiddlewareCase {
            label: "news_article_list",
            ty: TransactionType::NewsArticleNameList,
            id: 901_004,
            params: vec![(FieldId::NewsPath, b"General".to_vec())],
        },
        MiddlewareCase {
            label: "news_article_data",
            ty: TransactionType::NewsArticleData,
            id: 901_005,
            params: vec![
                (FieldId::NewsPath, b"General".to_vec()),
                (FieldId::NewsArticleId, article_id),
            ],
        },
        MiddlewareCase {
            label: "post_news_article",
            ty: TransactionType::PostNewsArticle,
            id: 901_006,
            params: vec![
                (FieldId::NewsPath, b"General".to_vec()),
                (FieldId::NewsTitle, b"Third".to_vec()),
                (FieldId::NewsArticleFlags, flags),
                (FieldId::NewsDataFlavor, b"text/plain".to_vec()),
                (FieldId::NewsArticleData, b"hello".to_vec()),
            ],
        },
    ]
}

fn setup_full_db(db: DatabaseUrl) -> Result<(), AnyError> {
    setup_files_db(db.clone())?;
    setup_news_db(db)?;
    Ok(())
}

pub(super) struct SpyService {
    calls: Arc<AtomicUsize>,
}

impl SpyService {
    pub(super) fn new(calls: Arc<AtomicUsize>) -> Self { Self { calls } }
}

#[async_trait]
impl Service for SpyService {
    type Error = std::convert::Infallible;

    async fn call(&self, req: ServiceRequest<'_>) -> Result<ServiceResponse, Self::Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(ServiceResponse::new(
            req.frame().to_vec(),
            req.correlation_id(),
        ))
    }
}

#[rstest]
#[case::missing_state(4242, false)]
#[case::invalid_state(4343, true)]
fn transaction_middleware_fails_closed_for_missing_or_invalid_state(
    #[case] request_id: u32,
    #[case] include_invalid_state: bool,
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
        request_id,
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
    let response = rt
        .block_on(wrapped.call(request))
        .expect("fail-closed middleware call must succeed");
    let reply = parse_transaction(response.frame()).expect("reply parses");
    let reason = if include_invalid_state {
        "invalid connection state"
    } else {
        "missing setup state"
    };

    assert_eq!(
        reply.header.error, 3,
        "{reason} must return the internal error code"
    );
    assert_eq!(
        reply.header.id, request_id,
        "{reason} reply must preserve the request transaction id"
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "{reason} must not invoke the inner route handler"
    );
    assert!(
        dispatch_spy::take().is_empty(),
        "{reason} must not record a domain dispatch"
    );
}
