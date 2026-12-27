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
    assert_eq!(
        visible_before_acl.len(),
        0,
        "legacy file acl visibility fallback body: visible_before_acl.len()"
    );

    diesel::insert_into(legacy_file_acl::file_acl)
        .values((
            legacy_file_acl::file_id.eq(file_id),
            legacy_file_acl::user_id.eq(frank.id),
        ))
        .execute(conn)
        .await?;

    let visible = list_visible_root_file_nodes_for_user(conn, frank.id).await?;
    assert_eq!(
        visible.len(),
        1,
        "legacy file acl visibility fallback body: visible.len()"
    );
    assert_eq!(
        visible[0].name, "legacy.txt",
        "legacy file acl visibility fallback body"
    );
    assert_eq!(
        visible[0].kind, "file",
        "legacy file acl visibility fallback body"
    );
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

    let node_id = create_modern_file_node(conn, merge_user.id).await?;
    let legacy_id = insert_legacy_file(conn).await?;
    let visible_before_grants = list_visible_root_file_nodes_for_user(conn, merge_user.id).await?;
    assert_eq!(
        visible_before_grants.len(),
        0,
        "visible root files merge body: visible_before_grants.len()"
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
        "visible root files merge body: visible_names"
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
