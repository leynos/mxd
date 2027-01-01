//! Translate effective file visibility into the domain projection.

use super::{DbConnection, list_visible_root_file_nodes_for_user};
use crate::authorization::{
    AuthorizationError,
    AuthorizationPolicy,
    PermissionCode,
    PrincipalTarget,
    RootVisibility,
    VisibleRoot,
};

pub(super) const PRINCIPAL_USER: &str = principal_label(PrincipalTarget::User);
pub(super) const PRINCIPAL_GROUP: &str = principal_label(PrincipalTarget::Group);
pub(super) const DOWNLOAD_FILE_PERMISSION_CODE: i32 = AuthorizationPolicy::REQUIRED as i32;

/// These labels belong to the relational schema, not the protocol.
const fn principal_label(target: PrincipalTarget) -> &'static str {
    match target {
        PrincipalTarget::User => "user",
        PrincipalTarget::Group => "group",
    }
}

impl RootVisibility for DbConnection {
    async fn roots_for_user(
        &mut self,
        user_id: i32,
        permission: PermissionCode,
    ) -> Result<Vec<VisibleRoot>, AuthorizationError> {
        let rows = match permission {
            PermissionCode::DownloadFile => {
                list_visible_root_file_nodes_for_user(self, user_id).await
            }
        }
        .map_err(|error| AuthorizationError::Lookup(Box::new(error)))?;
        Ok(rows
            .into_iter()
            .map(|row| VisibleRoot { name: row.name })
            .collect())
    }
}
