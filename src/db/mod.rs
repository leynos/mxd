//! Manage database connections and domain queries.
//!
//! This module tree exposes helpers for creating pooled Diesel connections,
//! running embedded migrations, auditing backend capabilities, and executing
//! application queries grouped by domain concerns.

mod articles;
mod audit;
mod bundles;
mod categories;
mod connection;
mod file_events;
mod file_path;
mod files;
mod insert;
mod migrations;
mod paths;

/// Fail the next `SQLite` capability audit from a test in another module.
///
/// Re-exported rather than reached through `db::audit::test_seam` because
/// `audit` is a private module, so an entry point that calls
/// [`audit_sqlite_features`] can drive its own failure path without widening
/// the audit's own public surface. Compiled only for tests.
#[cfg(all(test, feature = "sqlite"))]
pub(crate) use self::audit::test_seam::{fail_next_audit, inject_failure as inject_audit_failure};
/// The capabilities the `SQLite` audit probes, exposed for boundary tests.
///
/// A boundary's own tests need to name a capability to assert which one the
/// emitted event reported; `Capability` is otherwise private to the audit
/// module. Everything here is crate-internal and test-only, so the audit's
/// public surface stays the two `audit_*_features` functions.
#[cfg(all(test, feature = "sqlite"))]
pub(crate) use self::audit::{TestCapability, probe_failure_for_tests};

#[cfg(test)]
mod schema_alignment_tests;

#[cfg(test)]
mod tests;

mod users;

#[cfg(feature = "postgres")]
pub use self::audit::audit_postgres_features;
#[cfg(feature = "sqlite")]
pub use self::audit::{SqliteAuditError, audit_sqlite_features};
pub use self::{
    articles::{CreateRootArticleParams, create_root_article, get_article, list_article_titles},
    bundles::{create_bundle, list_names_at_path},
    categories::create_category,
    connection::{Backend, DbConnection, DbPool, MIGRATIONS, establish_pool},
    file_events::{list_visible_root_file_nodes_for_user, resolve_file_node_path},
    files::{
        FileNodeLookupError,
        add_user_to_group,
        create_file_node,
        create_group,
        download_file_permission,
        get_file_node,
        grant_resource_permission,
        list_child_file_nodes,
        resolve_alias_target,
        seed_permission,
    },
    migrations::{apply_migrations, run_migrations},
    paths::PathLookupError,
    users::{create_user, get_user_by_id, get_user_by_name},
};
