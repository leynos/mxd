//! Check normalization against the original components and visibility against
//! a finite grant model on each real backend.

use anyhow::ensure;
use proptest::prelude::*;
use test_util::AnyError;

use super::{
    RootFileNodeSpec,
    create_root_file_node_for_owner,
    create_test_user,
    seed_download_permission,
};
use crate::{
    db::{
        DbConnection,
        FileNodeLookupError,
        add_user_to_group,
        create_group,
        file_path::prepare_path,
        grant_resource_permission,
        list_visible_root_file_nodes_for_user,
        seed_permission,
    },
    models::{NewGroup, NewPermission, NewResourcePermission, NewUserGroup},
};

proptest! {
    #[test]
    fn path_components_round_trip(
        parts in prop::collection::vec("[^/]{1,24}", 1..16),
        leading in 0..5usize, trailing in 0..5usize,
    ) {
        let path = format!("{}{}{}", "/".repeat(leading),parts.join("/"),"/".repeat(trailing));
        let (json,count) = prepare_path(&path)?.ok_or_else(|| TestCaseError::fail("missing path"))?;
        let decoded: Vec<String> = serde_json::from_str(&json)?;
        prop_assert_eq!(count, parts.len());
        prop_assert_eq!(decoded, parts);
    }

    #[test]
    fn empty_interior_is_never_collapsed(
        left in "[^/]{1,64}", right in "[^/]{1,64}", gap in 2..32usize,
    ) {
        let path = format!("{left}{}{right}", "/".repeat(gap));
        prop_assert!(matches!(prepare_path(&path),Err(FileNodeLookupError::InvalidPath)));
    }
}

#[test]
fn long_unicode_segment_remains_one_json_value() -> Result<(), AnyError> {
    let path = "Ø雪🦀".repeat(16_384);
    let Some((json, count)) = prepare_path(&path)? else {
        anyhow::bail!("missing path")
    };
    ensure!(count == 1, "Unicode characters changed depth");
    ensure!(
        serde_json::from_str::<Vec<String>>(&json)? == [path],
        "segment truncated"
    );
    Ok(())
}

/// Materialize a subset of the six candidate grants for one test node.
async fn install_grants(
    conn: &mut DbConnection,
    node: i32,
    mask: u32,
    grants: &[(&str, i32, i32)],
) -> Result<(), AnyError> {
    for (index, (principal_type, principal_id, permission_id)) in grants.iter().copied().enumerate()
    {
        if mask & (1 << index) != 0 {
            let grant = NewResourcePermission {
                resource_type: "file_node",
                resource_id: node,
                principal_type,
                principal_id,
                permission_id,
            };
            ensure!(
                grant_resource_permission(conn, &grant).await?,
                "grant {index} missing for {mask}"
            );
        }
    }
    Ok(())
}

/// The first two cases permit access. The rest select a different
/// principal or a different permission to exercise both filters.
async fn grant_choices(
    conn: &mut DbConnection,
    reader: i32,
    owner: i32,
) -> Result<[(&'static str, i32, i32); 6], AnyError> {
    let member = create_group(conn, &NewGroup { name: "member" }).await?;
    let outside = create_group(conn, &NewGroup { name: "outside" }).await?;
    ensure!(
        add_user_to_group(
            conn,
            &NewUserGroup {
                user_id: reader,
                group_id: member
            }
        )
        .await?,
        "missing membership"
    );
    let download = seed_download_permission(conn).await?;
    let unrelated = seed_permission(
        conn,
        &NewPermission {
            code: 99,
            name: "other_permission",
            description: "Unrelated",
        },
    )
    .await?;
    Ok([
        ("user", reader, download),
        ("group", member, download),
        ("user", owner, download),
        ("group", outside, download),
        ("user", reader, unrelated),
        ("group", member, unrelated),
    ])
}

/// Each bit selects an independent grant. Only a direct download or a
/// download through a group the reader belongs to may add the root.
async fn visibility(conn: &mut DbConnection) -> Result<(), AnyError> {
    let reader = create_test_user(conn, "reader").await?;
    let owner = create_test_user(conn, "owner").await?;
    let grants = grant_choices(conn, reader, owner).await?;
    let mut expected = Vec::new();
    for mask in 0_u32..64 {
        let name = format!("node-{mask:02}");
        let node = create_root_file_node_for_owner(
            conn,
            owner,
            RootFileNodeSpec {
                name: &name,
                object_key: &name,
                size: 1,
            },
        )
        .await?;
        install_grants(conn, node, mask, &grants).await?;
        if mask & 3 != 0 {
            expected.push((node, name));
        }
    }
    let visible = list_visible_root_file_nodes_for_user(conn, reader).await?;
    let actual: Vec<_> = visible.into_iter().map(|row| (row.id, row.name)).collect();
    ensure!(
        actual == expected,
        "visible roots differ from grant model: {actual:?}"
    );
    Ok(())
}

#[cfg(feature = "sqlite")]
use crate::db::tests::migrated_conn;

#[cfg(feature = "sqlite")]
#[rstest::rstest]
#[tokio::test]
async fn sqlite_visibility_model(
    #[future] migrated_conn: Result<DbConnection, AnyError>,
) -> Result<(), AnyError> {
    let mut conn = migrated_conn.await?;
    visibility(&mut conn).await
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn postgres_visibility_model() -> Result<(), AnyError> {
    super::with_embedded_pg(|conn| Box::pin(visibility(conn))).await
}
