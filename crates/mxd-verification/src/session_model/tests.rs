//! Model-checking tests for the session model.

use std::collections::BTreeSet;

use stateright::{Checker, HasDiscoveries};

use super::*;
use crate::session_model::properties::{
    CAN_COMPLETE_PRIVILEGED_OPERATION_NAME,
    CAN_DELIVER_OUT_OF_ORDER_NAME,
    CAN_REJECT_INSUFFICIENT_PRIVILEGE_NAME,
    CAN_REJECT_UNAUTHENTICATED_NAME,
};

const MIN_STATE_COUNT: usize = 10;
const TARGET_MAX_DEPTH: usize = 6;
const TARGET_STATE_COUNT: usize = 1500;

fn verify_bounded(model: SessionModel) -> impl stateright::Checker<SessionModel> {
    let reachability = reachability_property_names();
    model
        .checker()
        .target_max_depth(TARGET_MAX_DEPTH)
        .target_state_count(TARGET_STATE_COUNT)
        .finish_when(HasDiscoveries::AllOf(reachability))
        .spawn_bfs()
        .join()
}

fn reachability_property_names() -> BTreeSet<&'static str> {
    [
        CAN_REJECT_UNAUTHENTICATED_NAME,
        CAN_COMPLETE_PRIVILEGED_OPERATION_NAME,
        CAN_REJECT_INSUFFICIENT_PRIVILEGE_NAME,
        CAN_DELIVER_OUT_OF_ORDER_NAME,
    ]
    .into_iter()
    .collect()
}

#[test]
fn default_model_has_reasonable_config() {
    let model = SessionModel::default();
    assert_eq!(
        model.num_clients, 2,
        "default model has reasonable config: model.num_clients"
    );
    assert_eq!(
        model.max_queue_depth, 2,
        "default model has reasonable config: model.max_queue_depth"
    );
    assert_ne!(
        model.user_ids,
        Vec::<u32>::new(),
        "default model has reasonable config: model.user_ids"
    );
    assert_ne!(
        model.privilege_sets,
        Vec::<u64>::new(),
        "default model has reasonable config: model.privilege_sets"
    );
}

#[test]
fn minimal_model_has_single_client() {
    let model = SessionModel::minimal();
    assert_eq!(
        model.num_clients, 1,
        "minimal model has single client: model.num_clients"
    );
}

#[test]
fn with_clients_scales_user_ids() {
    let model = SessionModel::with_clients(3);
    assert_eq!(
        model.num_clients, 3,
        "with clients scales user ids: model.num_clients"
    );
    assert_eq!(
        model.user_ids.len(),
        3,
        "with clients scales user ids: model.user_ids.len()"
    );
}

#[test]
fn init_states_returns_single_state() {
    let model = SessionModel::default();
    let states = model.init_states();
    assert_eq!(
        states.len(),
        1,
        "init states returns single state: states.len()"
    );
    let state = states.first().expect("state exists");
    assert_eq!(
        state.num_clients(),
        model.num_clients,
        "init states returns single state: state.num_clients()"
    );
}

#[test]
fn actions_generated_for_initial_state() {
    let model = SessionModel::default();
    let state = SystemState::new(model.num_clients);
    let mut actions = Vec::new();
    model.actions(&state, &mut actions);

    // Should have login actions and send request actions
    // No logout or deliver actions (not authenticated, queues empty)
    assert_ne!(
        actions,
        Vec::<Action>::new(),
        "actions generated for initial state: actions"
    );
    assert!(
        actions.iter().any(|a| matches!(a, Action::Login { .. })),
        "actions generated for initial state"
    );
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, Action::SendRequest { .. })),
        "actions generated for initial state"
    );
    assert!(
        !actions.iter().any(|a| matches!(a, Action::Logout { .. })),
        "actions generated for initial state"
    );
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, Action::DeliverRequest { .. })),
        "actions generated for initial state"
    );
}

#[test]
fn properties_includes_safety_and_reachability() {
    let model = SessionModel::default();
    let props = model.properties();

    // Should have at least 3 safety + 4 reachability properties
    assert!(
        props.len() >= 7,
        "properties includes safety and reachability: expected props.len() >= 7"
    );

    // Check property names
    assert!(
        props.iter().any(|p| p.name.contains("authentication")),
        "properties includes safety and reachability"
    );
    assert!(
        props.iter().any(|p| p.name.contains("privileged")),
        "properties includes safety and reachability"
    );
    assert!(
        props.iter().any(|p| p.name.contains("reject")),
        "properties includes safety and reachability"
    );
}

#[test]
fn minimal_model_verifies_successfully() {
    let checker = verify_bounded(SessionModel::minimal());
    assert!(
        checker.unique_state_count() >= MIN_STATE_COUNT,
        "minimal model verifies successfully"
    );
}

#[test]
fn model_explores_multiple_states() {
    let checker = verify_bounded(SessionModel::default());
    assert!(
        checker.unique_state_count() >= MIN_STATE_COUNT,
        "Expected >= {MIN_STATE_COUNT} states, got {}",
        checker.unique_state_count()
    );
}
