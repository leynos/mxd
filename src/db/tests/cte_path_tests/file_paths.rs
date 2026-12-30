//! File-node path, alias and visibility CTE scenarios.
//!
//! The scenario resolves a nested folder/file tree and checks missing, root,
//! invalid and alias outcomes through the production file-node API.

use test_util::AnyError;

use super::bodies::grant_root_file_visibility;
use crate::{
    db::{
        DbConnection,
        FileNodeLookupError,
        create_file_node,
        list_child_file_nodes,
        list_visible_root_file_nodes_for_user,
        resolve_alias_target,
        resolve_file_node_path,
        tests::file_node_tests::create_test_user,
    },
    models::{FileNodeKind, NewFileNode},
};

pub(super) struct SeededFileTree {
    pub(super) owner: i32,
    pub(super) folder: i32,
    pub(super) subfolder: i32,
    pub(super) file: i32,
    pub(super) alias: i32,
}

/// Verify file-node path, alias, child and invalid-path behaviour.
///
/// # Errors
///
/// Propagates any database error or assertion failure.
pub(crate) async fn file_node_path_matrix_body(conn: &mut DbConnection) -> Result<(), AnyError> {
    let tree = seed_file_tree(conn).await?;
    assert_path_outcomes(conn, &tree).await?;
    assert_child_and_alias_outcomes(conn, &tree).await?;
    grant_root_file_visibility(conn, tree.owner, tree.file).await?;
    let visible = list_visible_root_file_nodes_for_user(conn, tree.owner).await?;
    anyhow::ensure!(
        visible.is_empty(),
        "nested file should not become a root-visible node, got {visible:?}"
    );
    grant_root_file_visibility(conn, tree.owner, tree.alias).await?;
    let positive = list_visible_root_file_nodes_for_user(conn, tree.owner).await?;
    anyhow::ensure!(
        positive.len() == 1
            && positive.first().is_some_and(
                |node| node.name == "guide-link" && node.kind == FileNodeKind::Alias.as_str()
            ),
        "a root-level grant should expose the alias visible node, got {positive:?}"
    );
    Ok(())
}

struct FileNodeSpec<'a> {
    kind: FileNodeKind,
    name: &'a str,
    parent_id: Option<i32>,
    alias_target_id: Option<i32>,
    object_key: Option<&'a str>,
    size: Option<i64>,
}

impl<'a> FileNodeSpec<'a> {
    fn new(kind: FileNodeKind, name: &'a str, parent_id: Option<i32>) -> Self {
        Self {
            kind,
            name,
            parent_id,
            alias_target_id: None,
            object_key: None,
            size: None,
        }
    }
}

async fn create_seeded_file_node(
    conn: &mut DbConnection,
    creator_id: i32,
    spec: &FileNodeSpec<'_>,
) -> Result<i32, AnyError> {
    create_file_node(
        conn,
        &NewFileNode {
            kind: spec.kind.as_str(),
            name: spec.name,
            parent_id: spec.parent_id,
            alias_target_id: spec.alias_target_id,
            object_key: spec.object_key,
            size: spec.size,
            comment: None,
            is_dropbox: false,
            creator_id,
        },
    )
    .await
    .map_err(AnyError::from)
}

pub(super) async fn seed_file_tree(conn: &mut DbConnection) -> Result<SeededFileTree, AnyError> {
    let owner = create_test_user(conn, "cte-file-user").await?;
    let folder = create_seeded_file_node(
        conn,
        owner,
        &FileNodeSpec::new(FileNodeKind::Folder, "Docs", None),
    )
    .await?;
    let subfolder = create_seeded_file_node(
        conn,
        owner,
        &FileNodeSpec::new(FileNodeKind::Folder, "Nested", Some(folder)),
    )
    .await?;
    let mut file_spec = FileNodeSpec::new(FileNodeKind::File, "guide.txt", Some(subfolder));
    file_spec.object_key = Some("objects/guide.txt");
    file_spec.size = Some(42);
    let file = create_seeded_file_node(conn, owner, &file_spec).await?;
    let mut alias_spec = FileNodeSpec::new(FileNodeKind::Alias, "guide-link", None);
    alias_spec.alias_target_id = Some(file);
    let alias = create_seeded_file_node(conn, owner, &alias_spec).await?;
    Ok(SeededFileTree {
        owner,
        folder,
        subfolder,
        file,
        alias,
    })
}

async fn assert_path_outcomes(
    conn: &mut DbConnection,
    tree: &SeededFileTree,
) -> Result<(), AnyError> {
    let nested = resolve_file_node_path(conn, "/Docs/Nested/guide.txt")
        .await?
        .map(|node| node.id);
    anyhow::ensure!(
        nested == Some(tree.file),
        "nested file path should resolve the terminal node, got {nested:?}"
    );
    let trailing = resolve_file_node_path(conn, "Docs/Nested/guide.txt/")
        .await?
        .map(|node| node.id);
    anyhow::ensure!(
        trailing == Some(tree.file),
        "trailing slash should not change file path resolution, got {trailing:?}"
    );
    let root = resolve_file_node_path(conn, "/").await?.map(|node| node.id);
    anyhow::ensure!(
        root.is_none(),
        "root path should resolve as absent file node, got {root:?}"
    );
    let missing = resolve_file_node_path(conn, "/Docs/missing.txt")
        .await?
        .map(|node| node.id);
    anyhow::ensure!(
        missing.is_none(),
        "missing terminal file should resolve to None, got {missing:?}"
    );
    let beyond_terminal = resolve_file_node_path(conn, "/Docs/Nested/guide.txt/extra")
        .await?
        .map(|node| node.id);
    anyhow::ensure!(
        beyond_terminal.is_none(),
        "path longer than the file tree should terminate as None, got {beyond_terminal:?}"
    );
    let invalid = resolve_file_node_path(conn, "/Docs//guide.txt").await;
    anyhow::ensure!(
        matches!(&invalid, Err(FileNodeLookupError::InvalidPath)),
        "empty interior path segment should be rejected, got {invalid:?}"
    );
    Ok(())
}

async fn assert_child_and_alias_outcomes(
    conn: &mut DbConnection,
    tree: &SeededFileTree,
) -> Result<(), AnyError> {
    let children = list_child_file_nodes(conn, Some(tree.folder))
        .await?
        .into_iter()
        .map(|node| node.name)
        .collect::<Vec<_>>();
    anyhow::ensure!(
        children == vec!["Nested"],
        "folder child listing should return the nested folder, got {children:?}"
    );
    let alias = resolve_alias_target(conn, tree.alias)
        .await?
        .map(|node| node.id);
    anyhow::ensure!(
        alias == Some(tree.file),
        "alias should resolve to its target file, got {alias:?}"
    );
    Ok(())
}

/// Verify an empty database covers root, missing and invalid file paths
/// without invoking the path CTE for an absent table state.
///
/// # Errors
///
/// Propagates any database error or assertion failure.
pub(crate) async fn empty_database_file_paths_body(
    conn: &mut DbConnection,
) -> Result<(), AnyError> {
    let root = resolve_file_node_path(conn, "/").await?.map(|node| node.id);
    anyhow::ensure!(
        root.is_none(),
        "root path should be absent in an empty database, got {root:?}"
    );
    let missing = resolve_file_node_path(conn, "/missing/path")
        .await?
        .map(|node| node.id);
    anyhow::ensure!(
        missing.is_none(),
        "missing path should resolve to None in an empty database, got {missing:?}"
    );
    let invalid = resolve_file_node_path(conn, "/Docs//file.txt").await;
    anyhow::ensure!(
        matches!(&invalid, Err(FileNodeLookupError::InvalidPath)),
        "invalid interior segment should be rejected in an empty database, got {invalid:?}"
    );
    let children = list_child_file_nodes(conn, None).await?;
    anyhow::ensure!(
        children.is_empty(),
        "empty database should have no root file nodes, got {children:?}"
    );
    Ok(())
}
