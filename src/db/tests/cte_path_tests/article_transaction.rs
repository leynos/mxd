//! Article path transaction scenarios.
//!
//! The rollback scenario installs a backend trigger that rejects the link
//! update performed after the new article insert, proving that a failure after
//! the insert rolls back both the article row and the link update.

use diesel::QueryDsl;
use diesel_async::{RunQueryDsl, SimpleAsyncConnection};
use test_util::AnyError;

use crate::{
    db::{
        CreateRootArticleParams,
        DbConnection,
        PathLookupError,
        create_category,
        create_root_article,
        get_article,
        list_article_titles,
    },
    models::NewCategory,
};

#[cfg(feature = "sqlite")]
const INSTALL_TRIGGER_SQL: &str = concat!(
    "CREATE TRIGGER force_article_link_failure ",
    "BEFORE UPDATE OF next_article_id ON news_articles ",
    "WHEN NEW.next_article_id IS NOT NULL ",
    "BEGIN SELECT RAISE(ABORT, 'forced link failure'); END"
);

#[cfg(feature = "sqlite")]
const DROP_TRIGGER_SQL: &str = "DROP TRIGGER force_article_link_failure";

#[cfg(feature = "postgres")]
const INSTALL_TRIGGER_SQL: &str = concat!(
    "CREATE OR REPLACE FUNCTION force_article_link_failure() RETURNS trigger AS $$ ",
    "BEGIN RAISE EXCEPTION 'forced link failure'; END; $$ LANGUAGE plpgsql; ",
    "CREATE TRIGGER force_article_link_failure ",
    "BEFORE UPDATE OF next_article_id ON news_articles ",
    "FOR EACH ROW WHEN (NEW.next_article_id IS NOT NULL) ",
    "EXECUTE FUNCTION force_article_link_failure()"
);

#[cfg(feature = "postgres")]
const DROP_TRIGGER_SQL: &str = "DROP TRIGGER force_article_link_failure ON news_articles; DROP \
                                FUNCTION force_article_link_failure()";

fn article_params(title: &'static str) -> CreateRootArticleParams<'static> {
    CreateRootArticleParams {
        title,
        flags: 0,
        data_flavor: "text/plain",
        data: "body",
    }
}

/// Verify `create_root_article` rejects a missing path, rolls back an insert
/// when the post-insert link update fails, and remains usable afterwards.
///
/// # Errors
///
/// Propagates any database error or assertion failure.
pub(crate) async fn article_transaction_rollback_body(
    conn: &mut DbConnection,
) -> Result<(), AnyError> {
    create_general_category(conn).await?;
    assert_missing_path_rejected(conn).await?;
    let first = create_root_article(conn, "/General", article_params("First")).await?;
    assert_forced_link_failure_rolls_back(conn, first).await?;
    assert_retry_links_articles(conn, first).await
}

async fn create_general_category(conn: &mut DbConnection) -> Result<(), AnyError> {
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
    Ok(())
}

async fn assert_missing_path_rejected(conn: &mut DbConnection) -> Result<(), AnyError> {
    let failed = create_root_article(conn, "/missing", article_params("Rolled back")).await;
    anyhow::ensure!(
        matches!(&failed, Err(PathLookupError::InvalidPath)),
        "invalid article path should return InvalidPath, got {failed:?}"
    );
    ensure_article_count(conn, 0).await
}

async fn assert_forced_link_failure_rolls_back(
    conn: &mut DbConnection,
    first: i32,
) -> Result<(), AnyError> {
    conn.batch_execute(INSTALL_TRIGGER_SQL).await?;
    let failed_link = create_root_article(conn, "/General", article_params("Forced failure")).await;
    anyhow::ensure!(
        matches!(&failed_link, Err(PathLookupError::Diesel(_))),
        "post-insert link failure should surface as a Diesel error, got {failed_link:?}"
    );
    ensure_article_count(conn, 1).await?;
    let first_article = get_article(conn, "/General", first).await?;
    anyhow::ensure!(
        first_article
            .as_ref()
            .is_some_and(|article| article.next_article_id.is_none()),
        "rolled-back link update should leave the first article unlinked, got {first_article:?}"
    );
    conn.batch_execute(DROP_TRIGGER_SQL).await?;
    Ok(())
}

async fn assert_retry_links_articles(conn: &mut DbConnection, first: i32) -> Result<(), AnyError> {
    let inserted = create_root_article(conn, "/General", article_params("After rollback")).await?;
    anyhow::ensure!(
        inserted != first,
        "the new article should get its own identifier, got {inserted}"
    );
    ensure_article_count(conn, 2).await?;
    let titles = list_article_titles(conn, "/General").await?;
    anyhow::ensure!(
        titles.len() == 2 && titles.iter().any(|title| title == "After rollback"),
        "connection should remain usable after rollback, got {titles:?}"
    );
    let first_after = get_article(conn, "/General", first).await?;
    anyhow::ensure!(
        first_after
            .as_ref()
            .is_some_and(|article| article.next_article_id == Some(inserted)),
        "successful retry should link the first article to the new one, got {first_after:?}"
    );
    let inserted_article = get_article(conn, "/General", inserted).await?;
    anyhow::ensure!(
        inserted_article
            .as_ref()
            .is_some_and(|article| article.prev_article_id == Some(first)),
        "new article should point back to the first article, got {inserted_article:?}"
    );
    Ok(())
}

async fn ensure_article_count(conn: &mut DbConnection, expected: i64) -> Result<(), AnyError> {
    let article_count = crate::schema::news_articles::dsl::news_articles
        .count()
        .get_result::<i64>(conn)
        .await?;
    anyhow::ensure!(
        article_count == expected,
        "expected {expected} article rows, got {article_count}"
    );
    Ok(())
}
