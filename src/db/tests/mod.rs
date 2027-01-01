//! `SQLite` and `Postgres` database test entry points.
//!
//! This module keeps the public test surface for database behaviour while
//! gating backend-specific cases with `#[cfg(feature = "sqlite")]` or
//! `#[cfg(feature = "postgres")]`. Shared file-node scenarios and the
//! embedded-Postgres harness live in `file_node_tests` so heavier,
//! platform-specific setup stays isolated from the main test list.

#[cfg(feature = "sqlite")]
use diesel_async::AsyncConnection;
#[cfg(feature = "sqlite")]
use rstest::{fixture, rstest};
#[cfg(feature = "sqlite")]
use test_util::AnyError;

#[cfg(any(feature = "sqlite", feature = "postgres"))]
mod cte_path_tests;
#[cfg(any(feature = "sqlite", feature = "postgres"))]
mod file_node_tests;
#[cfg(feature = "sqlite")]
mod permission_tests;
#[cfg(feature = "postgres")]
mod permission_tests_postgres;
#[cfg(feature = "postgres")]
mod postgres_file_node_tests;
#[cfg(feature = "sqlite")]
mod sqlite_file_node_tests;

#[cfg(feature = "sqlite")]
use super::*;
#[cfg(feature = "sqlite")]
use crate::models::{NewBundle, NewCategory, NewUser};

/// Rstest fixture that provides a migrated in-memory `SQLite` `DbConnection`.
///
/// Creates a `:memory:` `SQLite` database, runs all pending migrations via
/// [`apply_migrations`], and returns the live connection. Intended for use as a
/// `#[future]` argument in async rstest cases that require a fully migrated
/// database.
///
/// # Errors
///
/// Returns an error if the in-memory connection cannot be established or if
/// any migration fails.
#[cfg(feature = "sqlite")]
#[fixture]
async fn migrated_conn() -> Result<DbConnection, AnyError> {
    let mut conn = DbConnection::establish(":memory:").await?;
    apply_migrations(&mut conn, "", None).await?;
    Ok(conn)
}

#[cfg(feature = "sqlite")]
#[rstest]
#[tokio::test]
async fn test_create_and_get_user(#[future] migrated_conn: Result<DbConnection, AnyError>) {
    let mut conn = migrated_conn
        .await
        .expect("failed to create migrated test database");
    let new_user = NewUser {
        username: "alice",
        password: "hash",
    };
    create_user(&mut conn, &new_user)
        .await
        .expect("failed to create user");
    let fetched = get_user_by_name(&mut conn, "alice")
        .await
        .expect("lookup failed")
        .expect("user not found");
    assert_eq!(fetched.username, "alice");
    assert_eq!(fetched.password, "hash");
}

// basic smoke test for migrations and insertion
#[cfg(feature = "sqlite")]
#[rstest]
#[tokio::test]
async fn test_create_bundle_and_category(#[future] migrated_conn: Result<DbConnection, AnyError>) {
    let mut conn = migrated_conn
        .await
        .expect("failed to create migrated test database");
    let bun = NewBundle {
        parent_bundle_id: None,
        name: "Bundle",
    };
    let _ = create_bundle(&mut conn, &bun)
        .await
        .expect("failed to create bundle");
    let cat = NewCategory {
        name: "General",
        bundle_id: None,
    };
    create_category(&mut conn, &cat)
        .await
        .expect("failed to create category");
    let _names = list_names_at_path(&mut conn, None)
        .await
        .expect("failed to list names");
}

#[cfg(feature = "sqlite")]
async fn seed_root_category(conn: &mut DbConnection, name: &'static str) -> Result<(), AnyError> {
    let cat = NewCategory {
        name,
        bundle_id: None,
    };
    create_category(conn, &cat).await?;
    Ok(())
}

#[cfg(feature = "sqlite")]
#[rstest]
#[tokio::test]
async fn test_list_names_invalid_path(#[future] migrated_conn: Result<DbConnection, AnyError>) {
    let mut conn = migrated_conn
        .await
        .expect("failed to create migrated test database");
    // Ensure we have at least one bundle to differentiate root vs invalid lookups.
    let bun = NewBundle {
        parent_bundle_id: None,
        name: "RootBundle",
    };
    create_bundle(&mut conn, &bun)
        .await
        .expect("failed to create bundle");
    let err = list_names_at_path(&mut conn, Some("/missing"))
        .await
        .expect_err("expected invalid path error");
    assert!(matches!(err, PathLookupError::InvalidPath));
}

#[cfg(feature = "sqlite")]
#[rstest]
#[tokio::test]
async fn test_create_root_article_round_trip(
    #[future] migrated_conn: Result<DbConnection, AnyError>,
) {
    let mut conn = migrated_conn
        .await
        .expect("failed to create migrated test database");
    seed_root_category(&mut conn, "General")
        .await
        .expect("failed to seed category");
    let title = "Root Article".to_string();
    let data = "Hello, world!".to_string();
    let params = CreateRootArticleParams {
        title: &title,
        flags: 0,
        data_flavor: "text/plain",
        data: &data,
    };
    let article_id = create_root_article(&mut conn, "/General", params)
        .await
        .expect("failed to create article");
    let fetched = get_article(&mut conn, "/General", article_id)
        .await
        .expect("lookup failed")
        .expect("article missing");
    assert_eq!(fetched.id, article_id);
    assert_eq!(fetched.title, title);
    let titles = list_article_titles(&mut conn, "/General")
        .await
        .expect("failed to list titles");
    assert_eq!(titles, vec![title]);
}

#[cfg(feature = "sqlite")]
#[rstest]
#[tokio::test]
async fn test_create_root_article_links_previous_sibling(
    #[future] migrated_conn: Result<DbConnection, AnyError>,
) {
    let mut conn = migrated_conn
        .await
        .expect("failed to create migrated test database");
    seed_root_category(&mut conn, "General")
        .await
        .expect("failed to seed category");
    let first_params = CreateRootArticleParams {
        title: "First",
        flags: 0,
        data_flavor: "text/plain",
        data: "first body",
    };
    let first_id = create_root_article(&mut conn, "/General", first_params)
        .await
        .expect("failed to create first article");
    let second_params = CreateRootArticleParams {
        title: "Second",
        flags: 0,
        data_flavor: "text/plain",
        data: "second body",
    };
    let second_id = create_root_article(&mut conn, "/General", second_params)
        .await
        .expect("failed to create second article");
    let first = get_article(&mut conn, "/General", first_id)
        .await
        .expect("lookup failed")
        .expect("first article missing");
    let second = get_article(&mut conn, "/General", second_id)
        .await
        .expect("lookup failed")
        .expect("second article missing");
    assert_eq!(first.next_article_id, Some(second_id));
    assert_eq!(second.prev_article_id, Some(first_id));
    assert_eq!(second.next_article_id, None);
}

#[cfg(feature = "sqlite")]
#[rstest]
#[tokio::test]
async fn test_create_root_article_invalid_path(
    #[future] migrated_conn: Result<DbConnection, AnyError>,
) {
    let mut conn = migrated_conn
        .await
        .expect("failed to create migrated test database");
    let params = CreateRootArticleParams {
        title: "Ghost",
        flags: 0,
        data_flavor: "text/plain",
        data: "ghost",
    };
    let err = create_root_article(&mut conn, "/missing", params)
        .await
        .expect_err("expected invalid path failure");
    assert!(matches!(err, PathLookupError::InvalidPath));
}

#[cfg(feature = "sqlite")]
mod news_metadata {
    //! Round-trip explicit import metadata and database-generated defaults.
    use diesel::prelude::*;
    use diesel_async::RunQueryDsl;
    use rstest::rstest;
    use test_util::AnyError;

    use crate::{
        db::{
            DbConnection,
            news_rows::{BundleRow, CategoryRow, NewCategoryRow},
            tests::migrated_conn,
        },
        models::{Bundle, Category, NewBundle, NewCategory},
        schema::{news_bundles, news_categories},
    };

    #[rstest]
    #[tokio::test]
    async fn explicit_and_default_metadata(
        #[future] migrated_conn: Result<DbConnection, AnyError>,
    ) -> Result<(), AnyError> {
        let mut conn = migrated_conn.await?;
        let bundle = NewBundle {
            name: "Archive",
            parent_bundle_id: None,
        };
        let id = crate::db::create_bundle(&mut conn, &bundle).await?;
        let stored = news_bundles::table
            .find(id)
            .first::<BundleRow>(&mut conn)
            .await?;
        assert!(
            stored.created_at.is_some() && stored.guid.is_some(),
            "database defaults missing"
        );
        assert_eq!(
            Bundle::from(stored).name,
            bundle.name,
            "bundle projection changed"
        );
        let category = NewCategory {
            name: "Imports",
            bundle_id: Some(id),
        };
        let row = NewCategoryRow {
            guid: Some("import-guid".to_owned()),
            add_sn: Some(7),
            delete_sn: Some(2),
            ..NewCategoryRow::from(&category)
        };
        diesel::insert_into(news_categories::table)
            .values(row)
            .execute(&mut conn)
            .await?;
        let saved = news_categories::table
            .filter(news_categories::name.eq(category.name))
            .first::<CategoryRow>(&mut conn)
            .await?;
        assert_eq!(
            (saved.guid.as_deref(), saved.add_sn, saved.delete_sn),
            (Some("import-guid"), Some(7), Some(2)),
            "import metadata changed"
        );
        let domain = Category::from(saved);
        assert_eq!(
            (domain.name.as_str(), domain.bundle_id),
            ("Imports", Some(id)),
            "category projection changed"
        );
        Ok(())
    }
}
