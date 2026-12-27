//! Check cross-connection visibility on either side of the commit boundary.

use anyhow::{Context, Result, ensure};
use diesel::prelude::*;
use diesel_async::{AsyncConnection, RunQueryDsl};
use test_util::{build_test_db_async, setup_login_db};

use super::{
    RootFileNodeSpec,
    create_root_file_node_for_owner,
    create_test_user,
    seed_download_permission,
};
use crate::{
    db::{DbPool, grant_resource_permission, list_visible_root_file_nodes_for_user},
    models::NewResourcePermission,
    schema::resource_permissions::dsl as rp,
};

/// Run on a separate pooled connection while the writer still owns its transaction.
async fn observe(pool: DbPool, user: i32) -> Result<Vec<i32>> {
    tokio::task::spawn(async move {
        let mut reader = pool.get().await?;
        let rows = list_visible_root_file_nodes_for_user(&mut reader, user).await?;
        Ok(rows.into_iter().map(|row| row.id).collect())
    })
    .await?
}

#[tokio::test]
async fn listings_never_see_uncommitted_grants_or_deletions() -> Result<()> {
    let db = build_test_db_async(setup_login_db)
        .await?
        .context("no database backend")?;
    let pool = db.pool();
    let mut writer = pool.get().await?;
    let user = create_test_user(&mut writer, "observer").await?;
    let node = create_root_file_node_for_owner(
        &mut writer,
        user,
        RootFileNodeSpec {
            name: "grant.txt",
            object_key: "objects/grant.txt",
            size: 1,
        },
    )
    .await?;
    let permission_id = seed_download_permission(&mut writer).await?;
    let grant = NewResourcePermission {
        resource_type: "file_node",
        resource_id: node,
        principal_type: "user",
        principal_id: user,
        permission_id,
    };

    writer
        .transaction::<_, anyhow::Error, _>(async |conn| {
            ensure!(
                grant_resource_permission(conn, &grant).await?,
                "expected a fresh grant"
            );
            ensure!(
                observe(pool.clone(), user).await?.is_empty(),
                "uncommitted grant escaped"
            );
            Ok(())
        })
        .await?;
    ensure!(
        observe(pool.clone(), user).await? == [node],
        "committed grant missing"
    );

    writer
        .transaction::<_, anyhow::Error, _>(async |conn| {
            let deleted = diesel::delete(
                rp::resource_permissions
                    .filter(rp::resource_id.eq(node))
                    .filter(rp::principal_id.eq(user)),
            )
            .execute(conn)
            .await?;
            ensure!(deleted == 1, "expected one deletion, got {deleted}");
            ensure!(
                observe(pool.clone(), user).await? == [node],
                "uncommitted deletion escaped"
            );
            Ok(())
        })
        .await?;
    drop(writer);
    ensure!(
        observe(pool, user).await?.is_empty(),
        "committed deletion missing"
    );
    Ok(())
}
