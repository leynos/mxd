//! `SQLite`-only legacy-schema upgrade scenario for CTE path resolution.
//!
//! The scenario proves that news rows created before the 4.1.1 schema
//! alignment remain reachable through the bundle, category and article path
//! CTE helpers after migrations run. It reuses the schema-alignment fixture
//! `setup_sqlite_legacy_schema`, applies migrations, checks path listings and
//! inserted article IDs, and runs under the `sqlite` feature gate from
//! `cte_path_tests/mod.rs`.

#![cfg(feature = "sqlite")]

use diesel_async::AsyncConnection;
use test_util::AnyError;

use crate::db::{DbConnection, apply_migrations, list_article_titles, list_names_at_path};

/// Upgrade a pre-4.1.1 `SQLite` schema with seeded news data and verify that
/// the bundle/category and article path CTEs resolve rows created before the
/// upgrade.
///
/// # Errors
///
/// Propagates migration, query or assertion errors.
#[tokio::test]
async fn test_legacy_upgrade_preserves_cte_paths() -> Result<(), AnyError> {
    let mut conn = DbConnection::establish(":memory:").await?;
    crate::db::schema_alignment_tests::setup_sqlite_legacy_schema(&mut conn).await?;
    apply_migrations(&mut conn, "", None).await?;

    let names = list_names_at_path(&mut conn, Some("Bundle")).await?;
    anyhow::ensure!(
        names == vec!["Empty", "General"],
        "upgraded legacy category names should be reachable through the CTE path, got {names:?}"
    );
    let titles = list_article_titles(&mut conn, "/Bundle/General").await?;
    anyhow::ensure!(
        titles == vec!["First"],
        "upgraded legacy article should be reachable through the path CTE, got {titles:?}"
    );
    let inserted = crate::db::create_root_article(
        &mut conn,
        "Bundle/General",
        crate::db::CreateRootArticleParams {
            title: "After upgrade",
            flags: 0,
            data_flavor: "text/plain",
            data: "post-upgrade",
        },
    )
    .await?;
    anyhow::ensure!(
        inserted == 2,
        "new article should link after the legacy article, got id {inserted}"
    );
    let upgraded_titles = list_article_titles(&mut conn, "Bundle/General").await?;
    anyhow::ensure!(
        upgraded_titles == vec!["First", "After upgrade"],
        "post-upgrade article should participate in ordered listing, got {upgraded_titles:?}"
    );
    Ok(())
}
