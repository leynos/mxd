//! File listing policy independent of storage and transport representations.
//! Session privilege and resource visibility are both required.

use crate::privileges::Privileges;

/// Protocol privilege position in the permission catalogue.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i32)]
pub(crate) enum PermissionCode {
    /// Downloading and listing share the same protocol privilege.
    DownloadFile = 2,
}

/// A grant can match the requesting account directly or via membership.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PrincipalTarget {
    User,
    Group,
}

/// Root projection consumed by the name-list command.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct VisibleRoot {
    pub(crate) name: String,
}

/// A failed repository lookup must never be treated as an empty listing.
#[derive(Debug, thiserror::Error)]
pub enum AuthorizationError {
    /// The repository could not establish the visible set.
    #[error("file visibility lookup failed")]
    Lookup(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// Repository port for already authenticated users. Implementations include
/// both direct and inherited grants and return the effective ordered set.
pub(crate) trait RootVisibility {
    fn roots_for_user(
        &mut self,
        user_id: i32,
        permission: PermissionCode,
    ) -> impl Future<Output = Result<Vec<VisibleRoot>, AuthorizationError>> + Send;
}

/// Keep the command gate and the resource query on the same permission.
pub(crate) struct AuthorizationPolicy;

impl AuthorizationPolicy {
    pub(crate) const REQUIRED: PermissionCode = PermissionCode::DownloadFile;

    pub(crate) const fn listing_privilege() -> Privileges {
        match Self::REQUIRED {
            PermissionCode::DownloadFile => Privileges::DOWNLOAD_FILE,
        }
    }

    pub(crate) async fn visible_roots(
        repository: &mut impl RootVisibility,
        user_id: i32,
    ) -> Result<Vec<VisibleRoot>, AuthorizationError> {
        repository.roots_for_user(user_id, Self::REQUIRED).await
    }
}

#[cfg(test)]
mod tests {
    //! A storage failure and an empty effective grant set are distinct.

    use super::*;

    struct Grants;

    impl RootVisibility for Grants {
        fn roots_for_user(
            &mut self,
            user_id: i32,
            permission: PermissionCode,
        ) -> impl Future<Output = Result<Vec<VisibleRoot>, AuthorizationError>> + Send {
            assert_eq!(
                permission,
                PermissionCode::DownloadFile,
                "wrong catalogue permission"
            );
            std::future::ready(match user_id {
                1 => Ok(vec![VisibleRoot {
                    name: "shared".into(),
                }]),
                2 => Ok(Vec::new()),
                _ => Err(AuthorizationError::Lookup(Box::new(std::io::Error::other(
                    "offline",
                )))),
            })
        }
    }

    #[tokio::test]
    async fn policy_preserves_effective_visibility_and_failure() {
        let privilege = AuthorizationPolicy::listing_privilege();
        assert_eq!(
            privilege.bits().trailing_zeros(),
            2,
            "catalogue bit must match download"
        );
        let roots = AuthorizationPolicy::visible_roots(&mut Grants, 1)
            .await
            .expect("granted lookup");
        assert!(
            matches!(roots.as_slice(), [root] if root.name=="shared"),
            "missing permitted root"
        );
        assert!(
            AuthorizationPolicy::visible_roots(&mut Grants, 2)
                .await
                .expect("ungranted lookup")
                .is_empty(),
            "unexpected grant"
        );
        assert!(
            matches!(
                AuthorizationPolicy::visible_roots(&mut Grants, 3).await,
                Err(AuthorizationError::Lookup(_))
            ),
            "failure became an empty listing"
        );
    }
}
