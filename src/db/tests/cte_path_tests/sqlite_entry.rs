//! `SQLite` wrappers for shared CTE path scenarios.
//!
//! Each wrapper adapts a shared scenario body from the parent module to a
//! fresh migrated in-memory database, alongside the SQLite path property.

#![cfg(feature = "sqlite")]

use std::{future::Future, pin::Pin};

use test_util::AnyError;

use super::{
    super::migrated_conn,
    article_lookup_negative_controls_body,
    article_transaction_rollback_body,
    bundle_category_path_matrix_body,
    empty_database_file_paths_body,
    empty_database_root_lookup_body,
    file_node_path_matrix_body,
    repeated_cte_query_same_connection_body,
};

type ScenarioFuture<'conn> = Pin<Box<dyn Future<Output = Result<(), AnyError>> + 'conn>>;
type ScenarioBody = for<'conn> fn(&'conn mut crate::db::DbConnection) -> ScenarioFuture<'conn>;

macro_rules! scenario_body {
    ($adapter:ident, $body:path) => {
        fn $adapter(conn: &mut crate::db::DbConnection) -> ScenarioFuture<'_> {
            Box::pin($body(conn))
        }
    };
}

scenario_body!(
    bundle_category_path_matrix,
    bundle_category_path_matrix_body
);
scenario_body!(empty_database_root_lookup, empty_database_root_lookup_body);
scenario_body!(file_node_path_matrix, file_node_path_matrix_body);
scenario_body!(
    article_transaction_rollback,
    article_transaction_rollback_body
);
scenario_body!(
    repeated_cte_query_same_connection,
    repeated_cte_query_same_connection_body
);
scenario_body!(empty_database_file_paths, empty_database_file_paths_body);
scenario_body!(
    article_lookup_negative_controls,
    article_lookup_negative_controls_body
);

/// Run the generated path property against an in-memory SQLite database.
#[test]
fn test_cte_path_property_sqlite() -> Result<(), AnyError> {
    use diesel_async::AsyncConnection;
    use tokio::runtime::Builder;

    use super::path_property::run_path_property;

    let runtime = Builder::new_current_thread().enable_all().build()?;
    let conn = runtime.block_on(async {
        let mut conn = crate::db::DbConnection::establish(":memory:").await?;
        crate::db::apply_migrations(&mut conn, "", None).await?;
        Ok::<_, AnyError>(conn)
    })?;
    run_path_property(&runtime, conn)
}

#[rstest::rstest]
#[case::bundle_category_paths(bundle_category_path_matrix)]
#[case::empty_database_root_lookup(empty_database_root_lookup)]
#[case::file_node_paths(file_node_path_matrix)]
#[case::article_transaction_rollback(article_transaction_rollback)]
#[case::repeated_cte_queries(repeated_cte_query_same_connection)]
#[case::empty_database_file_paths(empty_database_file_paths)]
#[case::article_lookup_negative_controls(article_lookup_negative_controls)]
#[tokio::test]
async fn test_cte_path_shared_scenario(
    #[future] migrated_conn: Result<crate::db::DbConnection, AnyError>,
    #[case] body: ScenarioBody,
) -> Result<(), AnyError> {
    let mut conn = migrated_conn.await?;
    body(&mut conn).await
}
