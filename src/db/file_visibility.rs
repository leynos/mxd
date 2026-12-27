//! One-statement visibility across migrated and legacy grants.

use diesel::{prelude::*, result::QueryResult, sql_types::Text};
use diesel_async::RunQueryDsl;
use tracing::debug;

use super::{
    DOWNLOAD_FILE_PERMISSION_CODE,
    DbConnection,
    PRINCIPAL_GROUP,
    PRINCIPAL_USER,
    RESOURCE_TYPE_FILE_NODE,
};
use crate::models::VisibleFileNode;

/// List the visible top-level file nodes for the selected user.
/// Visibility is granted by protocol privilege code `2` (*Download File*)
/// either directly to the user or indirectly via one of their groups.
///
/// # Errors
/// Returns any error produced by the database.
#[must_use = "handle the result"]
pub async fn list_visible_root_file_nodes_for_user(
    conn: &mut DbConnection,
    user_id: i32,
) -> QueryResult<Vec<VisibleFileNode>> {
    use crate::schema::{
        file_acl::dsl as acl,
        file_nodes::dsl as f,
        files::dsl as legacy,
        permissions::dsl as p,
        resource_permissions::dsl as rp,
        user_groups::dsl as ug,
    };

    let group_ids = ug::user_groups
        .filter(ug::user_id.eq(user_id))
        .select(ug::group_id);

    let modern = f::file_nodes
        .inner_join(
            rp::resource_permissions.on(rp::resource_type
                .eq(RESOURCE_TYPE_FILE_NODE)
                .and(rp::resource_id.eq(f::id))),
        )
        .inner_join(p::permissions.on(p::id.eq(rp::permission_id)))
        .filter(f::parent_id.is_null())
        .filter(p::code.eq(DOWNLOAD_FILE_PERMISSION_CODE))
        .filter(
            rp::principal_type
                .eq(PRINCIPAL_USER)
                .and(rp::principal_id.eq(user_id))
                .or(rp::principal_type
                    .eq(PRINCIPAL_GROUP)
                    .and(rp::principal_id.eq_any(group_ids))),
        )
        .select((
            (f::id, f::name, f::kind),
            diesel::dsl::sql::<diesel::sql_types::Bool>("FALSE"),
        ))
        .distinct();
    let older = legacy::files
        .inner_join(acl::file_acl.on(acl::file_id.eq(legacy::id)))
        .filter(acl::user_id.eq(user_id))
        .select((
            (legacy::id, legacy::name, diesel::dsl::sql::<Text>("'file'")),
            diesel::dsl::sql::<diesel::sql_types::Bool>("TRUE"),
        ));

    // Both branches see the same statement snapshot. Sort by Rust string
    // order on both engines, putting modern rows first within each key.
    let mut rows = modern
        .union_all(older)
        .load::<(VisibleFileNode, bool)>(conn)
        .await?;
    rows.sort_by(|(left, old_left), (right, old_right)| {
        left.name
            .cmp(&right.name)
            .then(left.kind.cmp(&right.kind))
            .then(old_left.cmp(old_right))
    });
    rows.dedup_by(|(next, legacy_next), (prior, legacy_prior)| {
        *legacy_next && !*legacy_prior && next.name == prior.name && next.kind == prior.kind
    });
    debug!(
        user_id,
        file_count = rows.len(),
        "visibility query completed"
    );
    Ok(rows.into_iter().map(|(node, _)| node).collect())
}
