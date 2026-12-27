//! Serial behaviour of the context registry.

use super::*;

/// Each task sees and removes only its own context.
#[test]
fn keeps_contexts_apart_by_task() {
    let registry = ContextRegistry::default();
    registry.store(1, "chat");
    registry.store(2, "files");

    assert_eq!(
        registry.take(&1),
        Some("chat"),
        "keeps contexts apart by task: registry.take(&1)"
    );
    assert_eq!(
        registry.get(&1),
        None,
        "keeps contexts apart by task: registry.get(&1)"
    );
    assert_eq!(
        registry.get(&2),
        Some("files"),
        "keeps contexts apart by task: registry.get(&2)"
    );
    assert_eq!(registry.count(|_| true), 1, "keeps contexts apart by task");
}

/// Storing again for the same task replaces its context.
#[test]
fn replaces_a_task_s_context() {
    let registry = ContextRegistry::default();
    registry.store(1, "chat");
    registry.store(1, "files");
    assert_eq!(
        registry.get(&1),
        Some("files"),
        "replaces a task's context: registry.get(&1)"
    );
    assert_eq!(registry.count(|_| true), 1, "replaces a task's context");
}
