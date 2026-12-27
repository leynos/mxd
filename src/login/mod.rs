//! Implementation of the login transaction.
//!
//! Validates user credentials against the database and updates session state
//! on success. Login attempts are logged by the command handler and rejected with appropriate error
//! codes when validation fails.

#![expect(clippy::big_endian_bytes, reason = "network protocol uses big-endian")]

mod admission;

use crate::{
    commands::CommandError,
    db::{DbPool, get_user_by_name},
    field_id::FieldId,
    header_util::reply_header,
    privileges::Privileges,
    transaction::{FrameHeader, Transaction, encode_params},
    users::verify_password,
};

/// Parameters for a login request containing credentials and protocol header.
#[derive(Debug)]
pub struct LoginRequest {
    /// Username for authentication.
    pub username: String,
    /// Password for authentication.
    pub password: String,
    /// Transaction frame header.
    pub header: FrameHeader,
}

/// Server-owned login dependencies and the observed transport peer.
pub(crate) struct LoginContext {
    pub(crate) peer: std::net::IpAddr,
    pub(crate) pool: DbPool,
    pub(crate) verifier: std::sync::Arc<argon2::Argon2<'static>>,
}

/// Check credentials without holding the connection during verification.
async fn authenticate(
    context: LoginContext,
    username: &str,
    password: String,
) -> Result<Option<(i32, String)>, CommandError> {
    let Some(permit) = admission::LOGINS.admit(context.peer) else {
        return Ok(None);
    };
    let account = {
        let mut conn = context.pool.get().await?;
        get_user_by_name(&mut conn, username).await?
    };
    let Some(user) = account else { return Ok(None) };
    let verified = admission::verify(permit, move || {
        verify_password(&context.verifier, &user.password, &password)
    })
    .await
    .map_err(|_| CommandError::Invariant("password worker failed"))?;
    Ok(verified.then_some((user.id, user.username)))
}

/// Reply identically to incorrect credentials and exhausted capacity.
///
/// # Errors
/// Returns an error for storage, worker or reply encoding failure.
#[must_use = "handle the result"]
pub(crate) async fn handle_login(
    session: &mut crate::handler::Session,
    context: LoginContext,
    req: LoginRequest,
) -> Result<Transaction, CommandError> {
    let identity = authenticate(context, &req.username, req.password).await?;
    let (error, payload) = if let Some((id, name)) = identity {
        // Apply the current server policy until account-level privilege
        // persistence exists.
        let privileges = Privileges::default_user() | Privileges::NO_AGREEMENT;
        session.apply_login(id, &name, privileges);
        let params = encode_params(&[(
            FieldId::Version,
            &crate::protocol::CLIENT_VERSION.to_be_bytes(),
        )])?;
        (0u32, params)
    } else {
        (1u32, Vec::new())
    };
    let reply = Transaction {
        header: reply_header(&req.header, error, payload.len()),
        payload,
    };
    Ok(reply)
}

#[cfg(test)]
mod tests {
    //! Behavioural coverage for login edge cases.

    use anyhow::anyhow;
    use test_util::{AnyError, DatabaseUrl, build_test_db, with_db};
    use tokio::runtime::Runtime;

    use super::{LoginRequest, handle_login};
    use crate::{
        db::create_user,
        handler::Session,
        models::NewUser,
        transaction::FrameHeader,
        transaction_type::TransactionType,
    };

    fn setup_user_with_invalid_hash(db: DatabaseUrl) -> Result<(), AnyError> {
        with_db(db, |conn| {
            Box::pin(async move {
                let new_user = NewUser {
                    username: "alice",
                    password: "not-a-valid-hash",
                };
                create_user(conn, &new_user).await?;
                Ok(())
            })
        })
    }

    #[test]
    fn handle_login_rejects_invalid_password_hashes() -> Result<(), AnyError> {
        let rt = Runtime::new()?;
        let Some(db) = build_test_db(&rt, setup_user_with_invalid_hash)? else {
            return Ok(());
        };
        let mut session = Session::default();
        let req = LoginRequest {
            username: "alice".to_string(),
            password: "secret".to_string(),
            header: FrameHeader {
                flags: 0,
                is_reply: 0,
                ty: TransactionType::Login.into(),
                id: 1,
                error: 0,
                total_size: 0,
                data_size: 0,
            },
        };

        let reply = rt.block_on(handle_login(
            &mut session,
            super::LoginContext {
                peer: std::net::Ipv4Addr::LOCALHOST.into(),
                pool: db.pool(),
                verifier: std::sync::Arc::new(argon2::Argon2::default()),
            },
            req,
        ))?;

        if reply.header.error != 1 {
            return Err(anyhow!(
                "expected error code 1 for invalid hash, got {}",
                reply.header.error
            ));
        }
        if session.user_id.is_some() {
            return Err(anyhow!("session should remain unauthenticated"));
        }
        if session.is_online() {
            return Err(anyhow!("session should not become online"));
        }
        Ok(())
    }
}
