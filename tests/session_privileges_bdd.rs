//! Behavioural tests for session privilege enforcement.

use std::{
    cell::{Cell, RefCell},
    net::SocketAddr,
    sync::Arc,
};

use diesel::prelude::*;
use diesel_async::RunQueryDsl;
use mxd::{
    PresenceRegistry,
    commands::ERR_INSUFFICIENT_PRIVILEGES,
    connection_flags::ConnectionFlags,
    db::DbPool,
    field_id::FieldId,
    handler::Session,
    privileges::Privileges,
    schema::users::dsl as users_dsl,
    server::outbound::{NoopOutboundMessaging, OutboundConnectionId},
    transaction::{Transaction, parse_transaction},
    transaction_type::TransactionType,
    wireframe::{
        compat::XorCompatibility,
        compat_policy::ClientCompatibility,
        connection::HandshakeMetadata,
        router::{RouteContext, WireframeRouter},
        test_helpers::dummy_pool,
    },
};
use rstest::fixture;
use rstest_bdd_macros::{given, scenarios, then, when};
use test_util::{
    DatabaseUrl,
    SetupFn,
    TestDb,
    build_frame,
    build_test_db,
    setup_files_db,
    setup_news_db,
};
use tokio::runtime::Runtime;

struct PrivilegeWorld {
    runtime: Runtime,
    peer: SocketAddr,
    pool: RefCell<DbPool>,
    db_guard: RefCell<Option<TestDb>>,
    session: RefCell<Session>,
    reply: RefCell<Option<Result<Transaction, String>>>,
    router: WireframeRouter,
    presence: PresenceRegistry,
    skipped: Cell<bool>,
}

impl PrivilegeWorld {
    fn new() -> Self {
        let peer = match "127.0.0.1:12345".parse() {
            Ok(peer) => peer,
            Err(err) => panic!("failed to parse fixture peer address: {err}"),
        };
        let runtime = match Runtime::new() {
            Ok(runtime) => runtime,
            Err(err) => panic!("failed to create tokio runtime: {err}"),
        };
        let router = WireframeRouter::new(
            Arc::new(XorCompatibility::disabled()),
            Arc::new(ClientCompatibility::from_handshake(
                &HandshakeMetadata::default(),
            )),
        );
        Self {
            runtime,
            peer,
            pool: RefCell::new(dummy_pool()),
            db_guard: RefCell::new(None),
            session: RefCell::new(Session::default()),
            reply: RefCell::new(None),
            router,
            presence: PresenceRegistry::default(),
            skipped: Cell::new(false),
        }
    }

    const fn is_skipped(&self) -> bool { self.skipped.get() }

    fn setup_db(&self, setup: SetupFn) {
        if self.is_skipped() {
            return;
        }
        let db = match build_test_db(&self.runtime, setup) {
            Ok(Some(db)) => db,
            Ok(None) => {
                self.skipped.set(true);
                return;
            }
            // Database setup failures are unrecoverable in test context; panic
            // to abort the test immediately rather than masking the error.
            Err(err) => panic!("failed to set up database: {err}"),
        };
        self.pool.replace(db.pool());
        self.db_guard.replace(Some(db));
        self.session.replace(Session::default());
    }

    fn send(&self, ty: TransactionType, id: u32, params: &[(FieldId, &[u8])]) {
        if self.is_skipped() {
            return;
        }
        let frame = match build_frame(ty, id, params) {
            Ok(frame) => frame,
            Err(err) => {
                self.reply.borrow_mut().replace(Err(err.to_string()));
                return;
            }
        };
        let pool = self.pool.borrow().clone();
        let peer = self.peer;
        let mut session = self.session.borrow().clone();
        let messaging = NoopOutboundMessaging;
        let reply = self.runtime.block_on(self.router.route(
            &frame,
            RouteContext {
                peer,
                pool,
                session: &mut session,
                messaging: &messaging,
                presence: &self.presence,
                presence_connection_id: OutboundConnectionId::new(1),
            },
        ));
        self.session.replace(session);
        let outcome = parse_transaction(&reply).map_err(|err| err.to_string());
        self.reply.borrow_mut().replace(outcome);
    }

    fn with_reply<T>(&self, f: impl FnOnce(&Transaction) -> T) -> T {
        let reply_ref = self.reply.borrow();
        let Some(reply) = reply_ref.as_ref() else {
            panic!("no reply received");
        };
        let Ok(tx) = reply.as_ref() else {
            panic!("reply should be Ok");
        };
        f(tx)
    }

    /// Query the test user's ID from the database by username.
    ///
    /// # Panics
    ///
    /// Panics if the user does not exist; this indicates a test setup failure.
    fn get_test_user_id(&self, username: &str) -> i32 {
        let pool = self.pool.borrow().clone();
        let name = username.to_owned();
        self.runtime.block_on(async move {
            let mut conn = match pool.get().await {
                Ok(conn) => conn,
                Err(err) => panic!("pool connection should be available: {err}"),
            };
            match users_dsl::users
                .filter(users_dsl::username.eq(&name))
                .select(users_dsl::id)
                .first::<i32>(&mut conn)
                .await
            {
                Ok(user_id) => user_id,
                Err(err) => panic!("test user should exist in fixture db: {err}"),
            }
        })
    }
}

#[fixture]
fn world() -> PrivilegeWorld {
    let world = PrivilegeWorld::new();
    debug_assert!(!world.is_skipped(), "world starts active");
    world
}

/// Setup for tests requiring both users and news data.
fn setup_combined_db(db: DatabaseUrl) -> Result<(), test_util::AnyError> {
    setup_files_db(db.clone())?;
    setup_news_db(db)?;
    Ok(())
}

#[given("a routing context with user accounts and news data")]
fn given_context(world: &PrivilegeWorld) { world.setup_db(setup_combined_db); }

#[given("the session is not authenticated")]
fn given_unauthenticated(world: &PrivilegeWorld) {
    if world.is_skipped() {
        return;
    }
    // Session starts unauthenticated by default
    let session = world.session.borrow();
    assert!(
        session.user_id.is_none(),
        "given unauthenticated: expected session.user_id.is_none()"
    );
}

#[given("the session is authenticated but unprivileged")]
fn given_authenticated_but_unprivileged(world: &PrivilegeWorld) {
    if world.is_skipped() {
        return;
    }
    let user_id = world.get_test_user_id("alice");
    let mut session = Session::default();
    session.apply_login(user_id, "alice", Privileges::empty());
    session.connection_flags = ConnectionFlags::default();
    world.session.replace(session);
}

#[given("I send a login transaction for \"{username}\" with password \"{password}\"")]
fn given_login(world: &PrivilegeWorld, username: String, password: String) {
    world.send(
        TransactionType::Login,
        1,
        &[
            (FieldId::Login, username.as_bytes()),
            (FieldId::Password, password.as_bytes()),
        ],
    );
}

#[when("I request the file name list")]
fn when_file_list(world: &PrivilegeWorld) { world.send(TransactionType::GetFileNameList, 10, &[]); }

#[when("I request the news category list")]
fn when_news_categories(world: &PrivilegeWorld) {
    world.send(TransactionType::NewsCategoryNameList, 11, &[]);
}

#[expect(clippy::big_endian_bytes, reason = "network protocol")]
#[when("I post a news article titled \"{title}\" to \"{path}\"")]
fn when_post_article(world: &PrivilegeWorld, title: String, path: String) {
    let flags = 0i32.to_be_bytes();
    world.send(
        TransactionType::PostNewsArticle,
        12,
        &[
            (FieldId::NewsPath, path.as_bytes()),
            (FieldId::NewsTitle, title.as_bytes()),
            (FieldId::NewsArticleFlags, flags.as_ref()),
            (FieldId::NewsDataFlavor, b"text/plain"),
            (FieldId::NewsArticleData, b"test content"),
        ],
    );
}

#[then("the reply has error code {code}")]
fn then_error_code(world: &PrivilegeWorld, code: u32) {
    if world.is_skipped() {
        return;
    }
    world.with_reply(|tx| {
        assert_eq!(tx.header.error, code, "expected error code {code}");
    });
}

#[then("the reply has insufficient privileges error")]
fn then_insufficient_privileges_error(world: &PrivilegeWorld) {
    then_error_code(world, ERR_INSUFFICIENT_PRIVILEGES);
}

scenarios!(
    "tests/features/session_privileges.feature",
    fixtures = [world: PrivilegeWorld]
);
