//! News bundle, category and article CTE path scenarios.
//!
//! These scenarios cover recursive bundle/category lookup, root and empty
//! database behaviour, article path transactions and rollback semantics.

use diesel::prelude::*;
use diesel_async::RunQueryDsl;
use test_util::AnyError;

use super::bodies::seed_news_tree;
use crate::{
    db::{
        CreateRootArticleParams,
        DbConnection,
        PathLookupError,
        create_category,
        create_root_article,
        get_article,
        list_article_titles,
        list_names_at_path,
    },
    models::NewCategory,
};

async fn find_category_id(
    conn: &mut DbConnection,
    category_name: &str,
    root_bundle_name: Option<&str>,
) -> Result<i32, AnyError> {
    use crate::schema::{news_bundles::dsl as b, news_categories::dsl as c};
    let query = c::news_categories
        .select(c::id)
        .filter(c::name.eq(category_name));
    let id = match root_bundle_name {
        Some(bundle_name) => {
            let bundle_id = b::news_bundles
                .filter(b::parent_bundle_id.is_null())
                .filter(b::name.eq(bundle_name))
                .select(b::id)
                .first::<i32>(conn)
                .await?;
            query
                .filter(c::bundle_id.eq(bundle_id))
                .first::<i32>(conn)
                .await?
        }
        None => {
            query
                .filter(c::bundle_id.is_null())
                .first::<i32>(conn)
                .await?
        }
    };
    Ok(id)
}

async fn assert_path_listings(conn: &mut DbConnection) -> Result<(), AnyError> {
    let root = list_names_at_path(conn, None).await?;
    anyhow::ensure!(
        root == vec!["Bundle", "Another", "TopCategory"],
        "root listing should list bundles then root categories, got {root:?}"
    );
    let explicit_root = list_names_at_path(conn, Some("/")).await?;
    anyhow::ensure!(
        explicit_root == root,
        "explicit root slash should match the root listing, got {explicit_root:?}"
    );
    let bundle = list_names_at_path(conn, Some("Bundle")).await?;
    anyhow::ensure!(
        bundle == vec!["Sub", "General"],
        "bundle listing should include nested bundles before categories, got {bundle:?}"
    );
    let nested = list_names_at_path(conn, Some("/Bundle/Sub/")).await?;
    anyhow::ensure!(
        nested == vec!["Deep", "Inside"],
        "trailing slashes should be ignored and preserve branch scoping, got {nested:?}"
    );
    let deep = list_names_at_path(conn, Some("Bundle/Sub/Deep")).await?;
    anyhow::ensure!(
        deep == vec!["DeepCategory"],
        "deep bundle path should resolve the deep category, got {deep:?}"
    );
    Ok(())
}

async fn assert_article_paths(
    conn: &mut DbConnection,
    nested_category_id: i32,
) -> Result<(), AnyError> {
    let nested_article = create_root_article(
        conn,
        "/Bundle/General",
        CreateRootArticleParams {
            title: "Nested",
            flags: 0,
            data_flavor: "text/plain",
            data: "nested body",
        },
    )
    .await?;
    anyhow::ensure!(
        nested_article == 1,
        "nested category path should resolve through the bundle chain, got id {nested_article}"
    );
    let nested_titles = list_article_titles(conn, "Bundle/General").await?;
    anyhow::ensure!(
        nested_titles == vec!["Nested"],
        "article title lookup should use the nested category path, got {nested_titles:?}"
    );
    let root_article = create_root_article(
        conn,
        "TopCategory",
        CreateRootArticleParams {
            title: "Root",
            flags: 0,
            data_flavor: "text/plain",
            data: "root body",
        },
    )
    .await?;
    anyhow::ensure!(
        root_article == 2,
        "root category path should resolve independently of nested bundles, got id {root_article}"
    );
    let root_titles = list_article_titles(conn, "/TopCategory/").await?;
    anyhow::ensure!(
        root_titles == vec!["Root"],
        "root category path should ignore boundary slashes, got {root_titles:?}"
    );
    let category_id = get_article(conn, "Bundle/General", 1)
        .await?
        .map(|article| article.category_id);
    anyhow::ensure!(
        category_id == Some(nested_category_id),
        "article lookup should resolve to the nested category ID, got {category_id:?}"
    );
    assert_invalid_path_errors(conn).await
}

async fn assert_invalid_path_errors(conn: &mut DbConnection) -> Result<(), AnyError> {
    let missing_bundle = list_names_at_path(conn, Some("Bundle/Unknown")).await;
    anyhow::ensure!(
        matches!(&missing_bundle, Err(PathLookupError::InvalidPath)),
        "missing nested bundle should be rejected as invalid path, got {missing_bundle:?}"
    );
    let missing_deep = list_names_at_path(conn, Some("Bundle/Sub/Deep/Extra")).await;
    anyhow::ensure!(
        matches!(&missing_deep, Err(PathLookupError::InvalidPath)),
        "path longer than the tree should terminate and be rejected, got {missing_deep:?}"
    );
    let empty_segment = list_names_at_path(conn, Some("Bundle//Sub")).await;
    anyhow::ensure!(
        matches!(&empty_segment, Err(PathLookupError::InvalidPath)),
        "path with an empty interior segment should be rejected, got {empty_segment:?}"
    );
    let missing_article = get_article(conn, "/Missing", 1).await;
    anyhow::ensure!(
        matches!(&missing_article, Err(PathLookupError::InvalidPath)),
        "article lookup should reject a missing category path, got {missing_article:?}"
    );
    Ok(())
}

/// Exercise bundle/category path resolution from root through multiple depths.
///
/// # Errors
///
/// Propagates any database error or assertion failure.
pub(crate) async fn bundle_category_path_matrix_body(
    conn: &mut DbConnection,
) -> Result<(), AnyError> {
    seed_news_tree(conn).await?;
    let nested_category_id = find_category_id(conn, "General", Some("Bundle")).await?;
    assert_path_listings(conn).await?;
    assert_article_paths(conn, nested_category_id).await
}

/// Verify an empty migrated database resolves root paths without inventing rows.
///
/// # Errors
///
/// Propagates any database error or assertion failure.
pub(crate) async fn empty_database_root_lookup_body(
    conn: &mut DbConnection,
) -> Result<(), AnyError> {
    let root = list_names_at_path(conn, None).await?;
    anyhow::ensure!(
        root.is_empty(),
        "empty database should have no root names, got {root:?}"
    );
    let explicit_root = list_names_at_path(conn, Some("/")).await?;
    anyhow::ensure!(
        explicit_root.is_empty(),
        "empty database should have no names at the explicit root, got {explicit_root:?}"
    );
    let missing = list_names_at_path(conn, Some("Missing")).await;
    anyhow::ensure!(
        matches!(&missing, Err(PathLookupError::InvalidPath)),
        "an empty database should reject a non-root path, got {missing:?}"
    );
    let created = create_root_article(
        conn,
        "/Missing",
        CreateRootArticleParams {
            title: "Ghost",
            flags: 0,
            data_flavor: "text/plain",
            data: "ghost",
        },
    )
    .await;
    anyhow::ensure!(
        matches!(&created, Err(PathLookupError::InvalidPath)),
        "creating an article at a missing path should fail, got {created:?}"
    );
    let articles = crate::schema::news_articles::dsl::news_articles
        .count()
        .get_result::<i64>(conn)
        .await?;
    anyhow::ensure!(
        articles == 0,
        "failed article creation should not insert a row, got {articles}"
    );
    Ok(())
}

/// Verify `create_root_article` rolls back when its path lookup fails and
/// leaves the connection usable for a subsequent valid transaction.
///
/// # Errors
///
/// Propagates any database error or assertion failure.
pub(crate) async fn article_transaction_rollback_body(
    conn: &mut DbConnection,
) -> Result<(), AnyError> {
    create_category(
        conn,
        &NewCategory {
            name: "General",
            bundle_id: None,
            guid: None,
            add_sn: None,
            delete_sn: None,
            created_at: None,
        },
    )
    .await?;

    let failed = create_root_article(
        conn,
        "/missing",
        CreateRootArticleParams {
            title: "Rolled back",
            flags: 0,
            data_flavor: "text/plain",
            data: "should not persist",
        },
    )
    .await;
    anyhow::ensure!(
        matches!(&failed, Err(PathLookupError::InvalidPath)),
        "invalid article path should return InvalidPath, got {failed:?}"
    );
    let article_count = crate::schema::news_articles::dsl::news_articles
        .count()
        .get_result::<i64>(conn)
        .await?;
    anyhow::ensure!(
        article_count == 0,
        "invalid article path should not leave an inserted row, got {article_count}"
    );

    let inserted = create_root_article(
        conn,
        "/General",
        CreateRootArticleParams {
            title: "After rollback",
            flags: 0,
            data_flavor: "text/plain",
            data: "persisted",
        },
    )
    .await?;
    anyhow::ensure!(
        inserted == 1,
        "valid transaction should get the next ID, got {inserted}"
    );
    let titles = list_article_titles(conn, "/General").await?;
    anyhow::ensure!(
        titles == vec!["After rollback"],
        "connection should remain usable after rollback, got {titles:?}"
    );
    Ok(())
}

/// Verify article lookup returns None for an absent article ID and that a
/// nested article is not returned from a sibling category.
///
/// # Errors
///
/// Propagates any database error or assertion failure.
pub(crate) async fn article_lookup_negative_controls_body(
    conn: &mut DbConnection,
) -> Result<(), AnyError> {
    seed_news_tree(conn).await?;
    let inserted = create_root_article(
        conn,
        "/Bundle/General",
        CreateRootArticleParams {
            title: "Nested",
            flags: 0,
            data_flavor: "text/plain",
            data: "nested body",
        },
    )
    .await?;
    let found_title = get_article(conn, "/Bundle/General", inserted)
        .await?
        .map(|article| article.title);
    anyhow::ensure!(
        found_title.as_deref() == Some("Nested"),
        "existing article should be returned from its category path, got {found_title:?}"
    );
    let absent = get_article(conn, "/Bundle/General", inserted + 100).await?;
    anyhow::ensure!(
        absent.is_none(),
        "absent article ID should resolve to None, got {absent:?}"
    );
    let sibling = get_article(conn, "/TopCategory", inserted).await?;
    anyhow::ensure!(
        sibling.is_none(),
        "article from nested category should not leak into root category, got {sibling:?}"
    );
    Ok(())
}
