//! Observe successful, redundant and failed operations through repository calls.

use anyhow::{Result, ensure};
use rstest::rstest;
use tracing::{Level, instrument::WithSubscriber};

use super::{
    RootFileNodeSpec,
    create_root_file_node_for_owner,
    create_test_user,
    seed_download_permission,
};
use crate::{
    db::{
        DbConnection,
        grant_resource_permission,
        list_visible_root_file_nodes_for_user,
        resolve_file_node_path,
        tests::migrated_conn,
    },
    models::NewResourcePermission,
    wireframe::test_helpers::tracing::RecordingSubscriber,
};

#[rstest]
#[tokio::test]
async fn access_events_exclude_paths_and_database_errors(
    #[future] migrated_conn: Result<DbConnection>,
) -> Result<()> {
    let mut conn = migrated_conn.await?;
    let user = create_test_user(&mut conn, "reader").await?;
    let node = create_root_file_node_for_owner(
        &mut conn,
        user,
        RootFileNodeSpec {
            name: "private",
            object_key: "objects/private",
            size: 1,
        },
    )
    .await?;
    let permission_id = seed_download_permission(&mut conn).await?;
    let mut grant = NewResourcePermission {
        resource_type: "file_node",
        resource_id: node,
        principal_type: "user",
        principal_id: user,
        permission_id,
    };
    let capture = RecordingSubscriber::default();
    async {
        ensure!(
            grant_resource_permission(&mut conn, &grant).await?,
            "missing insert"
        );
        ensure!(
            !grant_resource_permission(&mut conn, &grant).await?,
            "duplicate inserted"
        );
        ensure!(
            list_visible_root_file_nodes_for_user(&mut conn, user)
                .await?
                .len()
                == 1,
            "missing root"
        );
        ensure!(
            resolve_file_node_path(&mut conn, "private//file")
                .await
                .is_err(),
            "invalid path accepted"
        );
        grant.principal_id = -1;
        ensure!(
            grant_resource_permission(&mut conn, &grant).await.is_err(),
            "unknown principal accepted"
        );
        Ok::<(), anyhow::Error>(())
    }
    .with_subscriber(capture.clone())
    .await?;
    check_events(&capture)
}

/// Check levels and fields independently of the database fixture.
fn check_events(capture: &RecordingSubscriber) -> Result<()> {
    let events = capture.take_events();
    let access: Vec<_> = events
        .iter()
        .filter(|event| event.field("operation").is_some())
        .collect();
    ensure!(
        access.len() == 4,
        "expected one event per decision and no duplicate: {access:?}"
    );
    let levels: Vec<_> = access.iter().map(|event| event.level()).collect();
    ensure!(
        levels == [Level::INFO, Level::DEBUG, Level::WARN, Level::ERROR],
        "unexpected levels: {levels:?}"
    );
    ensure!(
        access.iter().any(|e| e.field("node_count") == Some("1")),
        "missing count"
    );
    ensure!(
        access.iter().any(|e| e.field("path_depth") == Some("3")),
        "missing depth"
    );
    ensure!(
        !format!("{access:?}").contains("private")
            && access.iter().all(|e| e.field("error").is_none()),
        "unsafe diagnostics"
    );
    Ok(())
}
