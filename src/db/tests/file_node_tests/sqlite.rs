//! Legacy file-node test bodies and `SQLite` entry points.

use diesel::prelude::*;
use diesel_async::RunQueryDsl;
#[cfg(feature = "sqlite")]
use rstest::rstest;
use test_util::AnyError;

#[cfg(feature = "sqlite")]
use super::super::{audit_sqlite_features, migrated_conn};
#[cfg(feature = "sqlite")]
use crate::db::establish_pool;
use crate::{
    db::{
        DbConnection,
        create_file_node,
        create_user,
        get_user_by_name,
        grant_resource_permission,
        list_visible_root_file_nodes_for_user,
        seed_permission,
    },
    models::{FileNodeKind, NewFileNode, NewResourcePermission, NewUser},
    schema::{file_acl::dsl as legacy_file_acl, files::dsl as legacy_files},
};

/// Verify that legacy `files`/`file_acl` rows surface through
/// `list_visible_root_file_nodes_for_user` during the backfill window.
///
/// Inserts a record into the legacy `files` table, confirms no visibility,
/// then inserts a matching `file_acl` row and asserts the file becomes visible
/// with `kind = "file"`.
///
/// # Errors
///
/// Propagates any database error encountered during the scenario.
#[cfg(feature = "sqlite")]
pub(crate) async fn legacy_file_acl_visibility_fallback_body(
    conn: &mut DbConnection,
) -> Result<(), AnyError> {
    create_user(
        conn,
        &NewUser {
            username: "frank",
            password: "hash",
        },
    )
    .await?;
    let frank = get_user_by_name(conn, "frank")
        .await?
        .ok_or_else(|| anyhow::anyhow!("user missing"))?;

    diesel::insert_into(legacy_files::files)
        .values((
            legacy_files::name.eq("legacy.txt"),
            legacy_files::object_key.eq("objects/legacy.txt"),
            legacy_files::size.eq(99_i64),
        ))
        .execute(conn)
        .await?;
    let file_id = legacy_files::files
        .filter(legacy_files::name.eq("legacy.txt"))
        .select(legacy_files::id)
        .first::<i32>(conn)
        .await?;
    let visible_before_acl = list_visible_root_file_nodes_for_user(conn, frank.id).await?;
    assert_eq!(visible_before_acl.len(), 0);

    diesel::insert_into(legacy_file_acl::file_acl)
        .values((
            legacy_file_acl::file_id.eq(file_id),
            legacy_file_acl::user_id.eq(frank.id),
        ))
        .execute(conn)
        .await?;

    let visible = list_visible_root_file_nodes_for_user(conn, frank.id).await?;
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].name, "legacy.txt");
    assert_eq!(visible[0].kind, "file");
    Ok(())
}

/// Create the root `modern.txt` file node owned by `creator_id`.
async fn create_modern_file_node(
    conn: &mut DbConnection,
    creator_id: i32,
) -> Result<i32, AnyError> {
    let node_id = create_file_node(
        conn,
        &NewFileNode {
            kind: FileNodeKind::File.as_str(),
            name: "modern.txt",
            parent_id: None,
            alias_target_id: None,
            object_key: Some("objects/modern.txt"),
            size: Some(11),
            comment: None,
            is_dropbox: false,
            creator_id,
        },
    )
    .await?;
    Ok(node_id)
}

/// Insert the legacy `legacy.txt` row into `files` and return its id.
async fn insert_legacy_file(conn: &mut DbConnection) -> Result<i32, AnyError> {
    diesel::insert_into(legacy_files::files)
        .values((
            legacy_files::name.eq("legacy.txt"),
            legacy_files::object_key.eq("objects/legacy.txt"),
            legacy_files::size.eq(7_i64),
        ))
        .execute(conn)
        .await?;
    let legacy_id = legacy_files::files
        .filter(legacy_files::name.eq("legacy.txt"))
        .select(legacy_files::id)
        .first::<i32>(conn)
        .await?;
    Ok(legacy_id)
}

/// Verify that modern `file_nodes` and legacy `files` rows are merged and
/// deduplicated correctly in `list_visible_root_file_nodes_for_user`.
///
/// Seeds one modern `file_node` with a download permission and one legacy
/// `files`/`file_acl` pair for the same user, then asserts both names appear
/// in the result in order.
///
/// # Errors
///
/// Propagates any database error encountered during the scenario.
pub(crate) async fn visible_root_files_merge_body(conn: &mut DbConnection) -> Result<(), AnyError> {
    create_user(
        conn,
        &NewUser {
            username: "merge-user",
            password: "hash",
        },
    )
    .await?;
    let merge_user = get_user_by_name(conn, "merge-user")
        .await?
        .ok_or_else(|| anyhow::anyhow!("merge-user missing"))?;

    let (node_id, legacy_id) = distinct_source_ids(conn, merge_user.id).await?;
    let visible_before_grants = list_visible_root_file_nodes_for_user(conn, merge_user.id).await?;
    assert!(
        visible_before_grants.is_empty(),
        "ungranted roots must be hidden"
    );

    grant_modern_and_legacy_access(conn, merge_user.id, node_id, legacy_id).await?;

    let visible = list_visible_root_file_nodes_for_user(conn, merge_user.id).await?;
    let visible_names = visible
        .into_iter()
        .map(|node| node.name)
        .collect::<Vec<_>>();
    assert_eq!(
        visible_names,
        vec!["legacy.txt", "modern.txt"],
        "distinct names must be ordered"
    );
    verify_collision(conn, merge_user.id, node_id, legacy_id).await
}

/// Offset the legacy sequence to make the source of a merged row observable.
async fn distinct_source_ids(
    conn: &mut DbConnection,
    user_id: i32,
) -> Result<(i32, i32), AnyError> {
    let node_id = create_modern_file_node(conn, user_id).await?;
    diesel::insert_into(legacy_files::files)
        .values((
            legacy_files::name.eq("hidden.txt"),
            legacy_files::object_key.eq("objects/hidden.txt"),
            legacy_files::size.eq(0_i64),
        ))
        .execute(conn)
        .await?;
    let legacy_id = insert_legacy_file(conn).await?;
    anyhow::ensure!(
        node_id != legacy_id,
        "collision fixture must distinguish source IDs"
    );
    Ok((node_id, legacy_id))
}

/// Identical names must preserve the modern identity in a single query.
async fn verify_collision(
    conn: &mut DbConnection,
    user_id: i32,
    node_id: i32,
    legacy_id: i32,
) -> Result<(), AnyError> {
    // Make the keys collide but keep IDs distinct so the winning source is observable.
    diesel::update(legacy_files::files.find(legacy_id))
        .set(legacy_files::name.eq("modern.txt"))
        .execute(conn)
        .await?;
    check_query_counts(conn, user_id).await?;
    let merged = list_visible_root_file_nodes_for_user(conn, user_id).await?;
    anyhow::ensure!(
        matches!(merged.as_slice(), [node] if node.id == node_id && node.name == "modern.txt"),
        "expected one modern row: {merged:?}"
    );
    Ok(())
}

/// Grant `user_id` download access to the modern node and a legacy `file_acl`
/// row for the legacy file.
async fn grant_modern_and_legacy_access(
    conn: &mut DbConnection,
    user_id: i32,
    node_id: i32,
    legacy_id: i32,
) -> Result<(), AnyError> {
    let permission_id = seed_permission(conn, &crate::db::download_file_permission()).await?;
    grant_resource_permission(
        conn,
        &NewResourcePermission {
            resource_type: "file_node",
            resource_id: node_id,
            principal_type: "user",
            principal_id: user_id,
            permission_id,
        },
    )
    .await?;
    diesel::insert_into(legacy_file_acl::file_acl)
        .values((
            legacy_file_acl::file_id.eq(legacy_id),
            legacy_file_acl::user_id.eq(user_id),
        ))
        .execute(conn)
        .await?;
    Ok(())
}

#[cfg(feature = "sqlite")]
#[rstest]
#[tokio::test]
async fn test_legacy_file_acl_visibility_fallback(
    #[future] migrated_conn: Result<DbConnection, AnyError>,
) -> Result<(), AnyError> {
    let mut conn = migrated_conn
        .await
        .expect("failed to create migrated test database");
    legacy_file_acl_visibility_fallback_body(&mut conn).await
}

#[cfg(feature = "sqlite")]
#[rstest]
#[tokio::test]
async fn test_visible_root_files_merge_legacy_and_file_node_sources(
    #[future] migrated_conn: Result<DbConnection, AnyError>,
) -> Result<(), AnyError> {
    let mut conn = migrated_conn
        .await
        .expect("failed to create migrated test database");
    visible_root_files_merge_body(&mut conn).await
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn test_establish_pool_returns_pool() {
    let pool = establish_pool(":memory:")
        .await
        .expect("pool creation failed");
    pool.get().await.expect("pool should yield connection");
}

#[cfg(feature = "sqlite")]
#[rstest]
#[tokio::test]
async fn test_audit_features(#[future] migrated_conn: Result<DbConnection, AnyError>) {
    let mut conn = migrated_conn
        .await
        .expect("failed to create migrated test database");
    audit_sqlite_features(&mut conn)
        .await
        .expect("sqlite feature audit failed");
}

/// Count statements rather than timing the shared test host.
async fn check_query_counts(conn: &mut DbConnection, user_id: i32) -> Result<(), AnyError> {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use diesel::connection::InstrumentationEvent;
    use diesel_async::AsyncConnection;

    let queries = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&queries);
    conn.set_instrumentation(move |event: InstrumentationEvent<'_>| {
        if matches!(event, InstrumentationEvent::StartQuery { .. }) {
            observed.fetch_add(1, Ordering::Relaxed);
        }
    });
    let _visible = list_visible_root_file_nodes_for_user(conn, user_id).await?;
    assert_eq!(
        queries.swap(0, Ordering::Relaxed),
        1,
        "root listing must use a single statement"
    );
    let resolved = crate::db::resolve_file_node_path(conn, "modern.txt").await?;
    assert!(resolved.is_some(), "expected an existing path");
    assert_eq!(
        queries.swap(0, Ordering::Relaxed),
        2,
        "resolve with one CTE and one lookup"
    );
    let absent = crate::db::resolve_file_node_path(conn, &"/absent".repeat(256)).await?;
    assert!(absent.is_none(), "unexpected deep path match");
    assert_eq!(
        queries.as_ref().load(Ordering::Relaxed),
        1,
        "missing path must not query per segment"
    );
    Ok(())
}
