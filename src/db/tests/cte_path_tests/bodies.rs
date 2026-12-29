//! Shared helpers and repeated CTE execution scenarios.
//!
//! The helper seeds a small news hierarchy used by both the news path and
//! repeated-query scenarios. SQLite and PostgreSQL adapters call these bodies
//! through real migrated connections.

use test_util::AnyError;

use crate::{
    db::{
        DbConnection,
        create_bundle,
        create_category,
        grant_resource_permission,
        list_names_at_path,
        tests::file_node_tests::seed_download_permission,
    },
    models::{NewBundle, NewCategory, NewResourcePermission},
};

/// Seed a root bundle and nested bundles/categories for path tests.
///
/// # Errors
///
/// Propagates any database error.
pub(crate) async fn seed_news_tree(conn: &mut DbConnection) -> Result<(), AnyError> {
    let root_bundle = create_bundle(
        conn,
        &NewBundle {
            parent_bundle_id: None,
            name: "Bundle",
            guid: None,
            created_at: None,
        },
    )
    .await?;
    let sub_bundle = create_bundle(
        conn,
        &NewBundle {
            parent_bundle_id: Some(root_bundle),
            name: "Sub",
            guid: None,
            created_at: None,
        },
    )
    .await?;
    let deep_bundle = create_bundle(
        conn,
        &NewBundle {
            parent_bundle_id: Some(sub_bundle),
            name: "Deep",
            guid: None,
            created_at: None,
        },
    )
    .await?;
    for (name, bundle_id) in [
        ("TopCategory", None),
        ("General", Some(root_bundle)),
        ("Inside", Some(sub_bundle)),
        ("DeepCategory", Some(deep_bundle)),
    ] {
        create_category(
            conn,
            &NewCategory {
                name,
                bundle_id,
                guid: None,
                add_sn: None,
                delete_sn: None,
                created_at: None,
            },
        )
        .await?;
    }
    create_category(
        conn,
        &NewCategory {
            name: "Another",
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

/// Seed a download permission grant for a root file node.
///
/// # Errors
///
/// Propagates any database error.
pub(crate) async fn grant_root_file_visibility(
    conn: &mut DbConnection,
    user_id: i32,
    file_node_id: i32,
) -> Result<(), AnyError> {
    let permission_id = seed_download_permission(conn).await?;
    grant_resource_permission(
        conn,
        &NewResourcePermission {
            resource_type: "file_node",
            resource_id: file_node_id,
            principal_type: "user",
            principal_id: user_id,
            permission_id,
        },
    )
    .await?;
    Ok(())
}

/// Verify repeated CTE query execution on one connection returns each query's
/// own rows, including mixed valid, absent and invalid path states.
///
/// # Errors
///
/// Propagates any database error or assertion failure.
pub(crate) async fn repeated_cte_query_same_connection_body(
    conn: &mut DbConnection,
) -> Result<(), AnyError> {
    seed_news_tree(conn).await?;
    for (path, expected) in [
        ("Bundle/Sub", vec!["Deep", "Inside"]),
        ("Bundle", vec!["Sub", "General"]),
        ("Bundle/Sub", vec!["Deep", "Inside"]),
        ("Bundle/Sub/Deep", vec!["DeepCategory"]),
    ] {
        let actual = list_names_at_path(conn, Some(path)).await?;
        anyhow::ensure!(
            actual == expected,
            "repeated path lookup for {path} should return its own rows, got {actual:?}"
        );
    }
    let repeated = list_names_at_path(conn, Some("Bundle/Sub")).await?;
    anyhow::ensure!(
        repeated == vec!["Deep", "Inside"],
        "first path should still resolve correctly after later queries, got {repeated:?}"
    );
    Ok(())
}
