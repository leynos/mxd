//! Unit tests for connection-level session handling.

use super::*;
use crate::wireframe::test_helpers::dummy_pool;

#[tokio::test]
async fn context_carries_shared_argon2_reference() {
    let pool = dummy_pool();
    let argon2 = Arc::new(Argon2::default());
    let peer: SocketAddr = "127.0.0.1:9001".parse().expect("loopback address");

    let ctx = Context::new(peer, pool, Arc::clone(&argon2));

    assert!(
        Arc::ptr_eq(&ctx.argon2, &argon2),
        "context carries shared argon2 reference"
    );
    assert_eq!(
        Arc::strong_count(&argon2),
        2,
        "context carries shared argon2 reference: Arc::strong_count(&argon2)"
    );
    assert_eq!(
        ctx.peer, peer,
        "context carries shared argon2 reference: ctx.peer"
    );
}

#[tokio::test]
async fn multiple_contexts_share_single_argon2_instance() {
    let pool = dummy_pool();
    let argon2 = Arc::new(Argon2::default());

    let ctx_a = Context::new(
        "127.0.0.1:9002".parse().expect("loopback"),
        pool.clone(),
        Arc::clone(&argon2),
    );
    let ctx_b = Context::new(
        "127.0.0.1:9003".parse().expect("loopback"),
        pool,
        Arc::clone(&argon2),
    );

    assert!(
        Arc::ptr_eq(&ctx_a.argon2, &argon2),
        "multiple contexts share single argon2 instance"
    );
    assert!(
        Arc::ptr_eq(&ctx_b.argon2, &argon2),
        "multiple contexts share single argon2 instance"
    );
    assert_eq!(
        Arc::strong_count(&argon2),
        3,
        "multiple contexts share single argon2 instance: Arc::strong_count(&argon2)"
    );

    drop(ctx_a);
    assert_eq!(
        Arc::strong_count(&argon2),
        2,
        "multiple contexts share single argon2 instance: Arc::strong_count(&argon2)"
    );
    drop(ctx_b);
    assert_eq!(
        Arc::strong_count(&argon2),
        1,
        "multiple contexts share single argon2 instance: Arc::strong_count(&argon2)"
    );
}

#[test]
fn session_default_is_unauthenticated() {
    let session = Session::default();
    assert!(
        !session.is_authenticated(),
        "session default is unauthenticated: expected !session.is_authenticated()"
    );
    assert!(
        session.privileges.is_empty(),
        "session default is unauthenticated: expected session.privileges.is_empty()"
    );
    assert_eq!(
        session.phase,
        SessionPhase::Unauthenticated,
        "session default is unauthenticated: session.phase"
    );
    assert_eq!(
        session.display_name, "",
        "session default is unauthenticated: session.display_name"
    );
    assert_eq!(
        session.icon_id, 0,
        "session default is unauthenticated: session.icon_id"
    );
    assert!(
        session.connection_flags.is_empty(),
        "session default is unauthenticated"
    );
    assert!(
        session.auto_response.is_none(),
        "session default is unauthenticated: expected session.auto_response.is_none()"
    );
}

#[test]
fn session_is_authenticated_with_user_id() {
    let session = Session {
        user_id: Some(42),
        ..Default::default()
    };
    assert!(
        session.is_authenticated(),
        "session is authenticated with user id: expected session.is_authenticated()"
    );
    assert!(
        !session.is_online(),
        "session is authenticated with user id: expected !session.is_online()"
    );
}

#[test]
fn session_has_privilege_returns_true_when_present() {
    let session = Session {
        user_id: Some(1),
        privileges: Privileges::DOWNLOAD_FILE,
        ..Default::default()
    };
    assert!(
        session.has_privilege(Privileges::DOWNLOAD_FILE),
        "session has privilege returns true when present"
    );
}

#[test]
fn session_has_privilege_returns_false_when_absent() {
    let session = Session {
        user_id: Some(1),
        privileges: Privileges::DOWNLOAD_FILE,
        ..Default::default()
    };
    assert!(
        !session.has_privilege(Privileges::UPLOAD_FILE),
        "session has privilege returns false when absent"
    );
}

#[test]
fn session_require_privilege_fails_when_unauthenticated() {
    let session = Session::default();
    let result = session.require_privilege(Privileges::DOWNLOAD_FILE);
    assert_eq!(
        result,
        Err(PrivilegeError::NotAuthenticated),
        "session require privilege fails when unauthenticated: result"
    );
}

#[test]
fn session_require_privilege_fails_when_missing_privilege() {
    let session = Session {
        user_id: Some(1),
        privileges: Privileges::READ_CHAT,
        ..Default::default()
    };
    let result = session.require_privilege(Privileges::DOWNLOAD_FILE);
    assert_eq!(
        result,
        Err(PrivilegeError::InsufficientPrivileges(
            Privileges::DOWNLOAD_FILE
        )),
        "session require privilege fails when missing privilege: result"
    );
}

#[test]
fn session_require_privilege_succeeds_when_present() {
    let session = Session {
        user_id: Some(1),
        privileges: Privileges::DOWNLOAD_FILE | Privileges::READ_CHAT,
        ..Default::default()
    };
    let result = session.require_privilege(Privileges::DOWNLOAD_FILE);
    assert!(
        result.is_ok(),
        "session require privilege succeeds when present: expected result.is_ok()"
    );
}

#[test]
fn session_require_authenticated_fails_when_unauthenticated() {
    let session = Session::default();
    let result = session.require_authenticated();
    assert_eq!(
        result,
        Err(PrivilegeError::NotAuthenticated),
        "session require authenticated fails when unauthenticated: result"
    );
}

#[test]
fn session_require_authenticated_succeeds_when_logged_in() {
    let session = Session {
        user_id: Some(1),
        ..Default::default()
    };
    let result = session.require_authenticated();
    assert!(
        result.is_ok(),
        "session require authenticated succeeds when logged in: expected result.is_ok()"
    );
}

#[test]
fn privilege_error_display_not_authenticated() {
    let err = PrivilegeError::NotAuthenticated;
    assert_eq!(
        err.to_string(),
        "authentication required",
        "privilege error display not authenticated: err.to_string()"
    );
}

#[test]
fn privilege_error_display_insufficient_privileges() {
    let err = PrivilegeError::InsufficientPrivileges(Privileges::DOWNLOAD_FILE);
    assert!(
        err.to_string().contains("insufficient privileges"),
        "privilege error display insufficient privileges"
    );
}
