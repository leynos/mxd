//! Unit tests for the session-model state transitions.

use rstest::rstest;

use super::*;

#[test]
fn model_session_defaults_unauthenticated() {
    let session = ModelSession::default();
    assert!(
        !session.is_authenticated(),
        "model session defaults unauthenticated: expected !session.is_authenticated()"
    );
    assert!(
        !session.has_privilege(DOWNLOAD_FILE),
        "model session defaults unauthenticated"
    );
}

#[test]
fn authenticated_session_is_authenticated() {
    let session = ModelSession {
        user_id: Some(1),
        privileges: DOWNLOAD_FILE | NEWS_READ_ARTICLE,
    };
    assert!(
        session.is_authenticated(),
        "authenticated session is authenticated: expected session.is_authenticated()"
    );
}

#[test]
fn authenticated_session_has_granted_privileges() {
    let session = ModelSession {
        user_id: Some(1),
        privileges: DOWNLOAD_FILE | NEWS_READ_ARTICLE,
    };
    assert!(
        session.has_privilege(DOWNLOAD_FILE),
        "authenticated session has granted privileges"
    );
    assert!(
        session.has_privilege(NEWS_READ_ARTICLE),
        "authenticated session has granted privileges"
    );
}

#[test]
fn authenticated_session_lacks_ungranted_privileges() {
    let session = ModelSession {
        user_id: Some(1),
        privileges: DOWNLOAD_FILE | NEWS_READ_ARTICLE,
    };
    assert!(
        !session.has_privilege(NEWS_POST_ARTICLE),
        "authenticated session lacks ungranted privileges"
    );
}

#[test]
fn unauthenticated_session_has_no_privileges() {
    let session = ModelSession {
        user_id: None,
        privileges: DOWNLOAD_FILE, // Even with bits set, no auth means no privs
    };
    assert!(
        !session.has_privilege(DOWNLOAD_FILE),
        "unauthenticated session has no privileges"
    );
}

#[rstest]
#[case(RequestType::Ping, NO_PRIVILEGES)]
#[case(RequestType::GetUserInfo, NO_PRIVILEGES)]
#[case(RequestType::GetClientInfo, GET_CLIENT_INFO)]
#[case(RequestType::GetFileList, DOWNLOAD_FILE)]
#[case(RequestType::GetNewsCategories, NEWS_READ_ARTICLE)]
#[case(RequestType::PostNewsArticle, NEWS_POST_ARTICLE)]
fn request_type_privilege_requirements(#[case] request: RequestType, #[case] expected: u64) {
    assert_eq!(
        request.required_privilege(),
        expected,
        "request type privilege requirements: request.required_privilege()"
    );
}

#[rstest]
#[case(RequestType::Ping, false)]
#[case(RequestType::GetUserInfo, true)]
#[case(RequestType::GetClientInfo, true)]
#[case(RequestType::GetFileList, true)]
#[case(RequestType::GetNewsCategories, true)]
#[case(RequestType::PostNewsArticle, true)]
fn request_type_auth_requirements(#[case] request: RequestType, #[case] expected: bool) {
    assert_eq!(
        request.requires_authentication(),
        expected,
        "request type auth requirements: request.requires_authentication()"
    );
}

#[rstest]
#[case(RequestType::Ping, false)]
#[case(RequestType::GetUserInfo, false)]
#[case(RequestType::GetClientInfo, true)]
#[case(RequestType::GetFileList, true)]
#[case(RequestType::GetNewsCategories, true)]
#[case(RequestType::PostNewsArticle, true)]
fn request_type_privilege_classification(#[case] request: RequestType, #[case] expected: bool) {
    assert_eq!(
        request.is_privileged(),
        expected,
        "request type privilege classification: request.is_privileged()"
    );
}

#[test]
fn system_state_creates_correct_number_of_clients() {
    let state = SystemState::new(3);
    assert_eq!(
        state.num_clients(),
        3,
        "system state creates correct number of clients: state.num_clients()"
    );
}

#[test]
fn system_state_initializes_collections() {
    let state = SystemState::new(3);
    assert_eq!(
        state.sessions.len(),
        3,
        "system state initializes collections: state.sessions.len()"
    );
    assert_eq!(
        state.queues.len(),
        3,
        "system state initializes collections: state.queues.len()"
    );
    assert_eq!(
        state.effects,
        Vec::<Effect>::new(),
        "system state initializes collections: state.effects"
    );
}

#[test]
fn system_state_clients_start_unauthenticated() {
    let state = SystemState::new(3);
    for session in &state.sessions {
        assert!(
            !session.is_authenticated(),
            "system state clients start unauthenticated: expected !session.is_authenticated()"
        );
    }
}

#[test]
fn effect_client_extraction() {
    let effect = Effect::Authenticated {
        client: 2,
        user_id: 42,
    };
    assert_eq!(
        effect.client(),
        2,
        "effect client extraction: effect.client()"
    );

    let rejection = Effect::RejectedUnauthenticated {
        client: 1,
        request: RequestType::GetFileList,
    };
    assert_eq!(
        rejection.client(),
        1,
        "effect client extraction: rejection.client()"
    );
}
