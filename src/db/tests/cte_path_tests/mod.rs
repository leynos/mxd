//! Cross-backend CTE path tests and backend adapters.
//!
//! Shared scenario bodies run against migrated `SQLite` and embedded
//! `PostgreSQL` connections. News and file-node scenarios are split into
//! focused modules so each remains within the repository file-size limit.

mod article_transaction;
mod bodies;
mod file_paths;
mod news_paths;
mod path_property;
#[cfg(feature = "sqlite")]
mod sqlite_entry;
#[cfg(feature = "sqlite")]
mod upgrade;

pub(crate) use self::{
    article_transaction::article_transaction_rollback_body,
    bodies::repeated_cte_query_same_connection_body,
    file_paths::{empty_database_file_paths_body, file_node_path_matrix_body},
    news_paths::{
        article_lookup_negative_controls_body,
        bundle_category_path_matrix_body,
        empty_database_root_lookup_body,
    },
};

#[cfg(feature = "postgres")]
mod postgres_entry {
    //! `PostgreSQL` wrappers for shared CTE path scenarios.

    use super::{
        article_lookup_negative_controls_body,
        article_transaction_rollback_body,
        bundle_category_path_matrix_body,
        empty_database_file_paths_body,
        empty_database_root_lookup_body,
        file_node_path_matrix_body,
        repeated_cte_query_same_connection_body,
    };
    use crate::db::tests::file_node_tests::with_embedded_pg;

    macro_rules! run_pg_cte_scenario {
        ($name:ident, $body:path, $expectation:literal) => {
            /// Run the shared `PostgreSQL` CTE scenario.
            #[tokio::test]
            async fn $name() {
                with_embedded_pg(|conn| Box::pin($body(conn)))
                    .await
                    .expect($expectation);
            }
        };
    }

    run_pg_cte_scenario!(
        test_bundle_category_paths_postgres,
        bundle_category_path_matrix_body,
        "bundle and category path resolution should pass on Postgres"
    );
    run_pg_cte_scenario!(
        test_empty_database_root_lookup_postgres,
        empty_database_root_lookup_body,
        "empty database root lookup should pass on Postgres"
    );
    run_pg_cte_scenario!(
        test_file_node_paths_postgres,
        file_node_path_matrix_body,
        "file-node path resolution should pass on Postgres"
    );
    run_pg_cte_scenario!(
        test_article_transaction_rollback_postgres,
        article_transaction_rollback_body,
        "article rollback should pass on Postgres"
    );
    run_pg_cte_scenario!(
        test_empty_database_file_paths_postgres,
        empty_database_file_paths_body,
        "empty database file paths should pass on Postgres"
    );
    run_pg_cte_scenario!(
        test_article_lookup_negative_controls_postgres,
        article_lookup_negative_controls_body,
        "article lookup negative controls should pass on Postgres"
    );
    run_pg_cte_scenario!(
        test_repeated_cte_queries_postgres,
        repeated_cte_query_same_connection_body,
        "repeated CTE queries should pass on Postgres"
    );

    /// Run the generated path property against an embedded PostgreSQL database.
    #[test]
    fn test_cte_path_property_postgres() -> Result<(), test_util::AnyError> {
        use diesel_async::AsyncConnection;
        use test_util::postgres::PostgresTestDb;
        use tokio::runtime::Builder;

        use super::path_property::run_path_property;

        let db = PostgresTestDb::new_from_template()?;
        let runtime = Builder::new_current_thread().enable_all().build()?;
        let conn = runtime.block_on(async {
            crate::db::run_migrations(db.url.as_ref(), None)
                .await
                .map_err(test_util::AnyError::from)?;
            crate::db::DbConnection::establish(db.url.as_ref())
                .await
                .map_err(test_util::AnyError::from)
        })?;
        run_path_property(&runtime, conn)
    }
}
