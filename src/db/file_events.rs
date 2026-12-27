//! Report file access decisions without recording names, paths or query errors.

use diesel::result::QueryResult;
use tracing::{Span, debug, error, field, warn};

use super::{DbConnection, FileNodeLookupError, files};
use crate::models::{FileNode, VisibleFileNode};

/// List directly or indirectly permitted roots in display order.
///
/// # Errors
/// Returns the original query error when visibility cannot be established.
#[tracing::instrument(target="mxd::acl", level="debug",skip(conn),fields(node_count=field::Empty))]
pub async fn list_visible_root_file_nodes_for_user(
    conn: &mut DbConnection,
    user_id: i32,
) -> QueryResult<Vec<VisibleFileNode>> {
    let rows = files::list_visible_root_file_nodes_for_user(conn, user_id)
        .await
        .inspect_err(
            |_| error!(target:"mxd::acl",operation="list",user_id,"visibility query failed"),
        )?;
    Span::current().record("node_count", rows.len());
    debug!(target:"mxd::acl",operation="list",user_id,node_count=rows.len(),"visibility query completed");
    Ok(rows)
}

/// Resolve a path independently of user visibility.
///
/// # Errors
/// Returns the original validation, serialization or database error.
#[tracing::instrument(target="mxd::acl",level="debug",skip_all,fields(path_depth=field::Empty))]
pub async fn resolve_file_node_path(
    conn: &mut DbConnection,
    path: &str,
) -> Result<Option<FileNode>, FileNodeLookupError> {
    let trimmed = path.trim_matches('/');
    let path_depth = if trimmed.is_empty() {
        0
    } else {
        trimmed.split('/').count()
    };
    Span::current().record("path_depth", path_depth);
    let result = files::resolve_file_node_path(conn, path).await;
    match &result {
        Ok(node) => {
            debug!(target:"mxd::acl",operation="resolve",path_depth,resolved=node.is_some(),"path lookup complete");
        }
        Err(FileNodeLookupError::InvalidPath) => {
            warn!(target:"mxd::acl",operation="resolve",path_depth,"invalid file path");
        }
        Err(_) => error!(target:"mxd::acl",operation="resolve",path_depth,"path lookup failed"),
    }
    result
}
