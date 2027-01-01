//! Password hashing and verification utilities.
//!
//! Functions in this module provide a thin wrapper around the `argon2` crate
//! to hash and verify user passwords for authentication purposes.

use argon2::{
    Argon2,
    password_hash::{
        Error,
        PasswordHash,
        PasswordHasher,
        PasswordVerifier,
        SaltString,
        rand_core::OsRng,
    },
};

/// Hash a password using the provided Argon2 instance.
///
/// # Errors
/// Returns any error produced by the underlying hashing implementation.
#[must_use = "handle the result"]
pub fn hash_password(argon2: &Argon2, pw: &str) -> Result<String, Error> {
    let salt = SaltString::generate(&mut OsRng);
    Ok(argon2.hash_password(pw.as_bytes(), &salt)?.to_string())
}

/// Verify a password against a stored Argon2 hash.
///
/// Returns `true` if the password matches the hash, `false` otherwise.
/// Invalid or unparsable hashes yield `false` without panicking.
pub(crate) fn verify_password(argon2: &Argon2<'_>, hash: &str, pw: &str) -> bool {
    let Ok(parsed_hash) = PasswordHash::new(hash) else {
        return false;
    };
    argon2.verify_password(pw.as_bytes(), &parsed_hash).is_ok()
}

#[cfg(test)]
mod tests {
    //! Tests for this module.
    use argon2::Argon2;
    use rstest::{fixture, rstest};

    use super::{hash_password, verify_password};

    #[fixture]
    #[rustfmt::skip]
    fn argon2_instance() -> Argon2<'static> { let argon2 = Argon2::default(); std::hint::black_box(&argon2); argon2 }

    #[rstest]
    #[case("secret", "secret", true)]
    #[case("secret", "not-secret", false)]
    fn test_verify_password_matches_expected(
        argon2_instance: Argon2<'static>,
        #[case] plain: &str,
        #[case] candidate: &str,
        #[case] expected: bool,
    ) {
        let hashed = hash_password(&argon2_instance, plain).expect("hash password");
        assert_eq!(
            verify_password(&argon2_instance, &hashed, candidate),
            expected,
            "password match"
        );
    }

    #[test]
    fn test_verify_password_rejects_invalid_hash() {
        assert!(
            !verify_password(&Argon2::default(), "not-a-hash", "secret"),
            "malformed hash must fail"
        );
    }

    #[test]
    fn verification_uses_the_supplied_instance() {
        let configured = Argon2::new_with_secret(
            b"fixture",
            argon2::Algorithm::default(),
            argon2::Version::default(),
            argon2::Params::default(),
        )
        .expect("fixture verifier");
        let hash = hash_password(&configured, "fixture password").expect("fixture hash");
        assert!(
            verify_password(&configured, &hash, "fixture password"),
            "configured verification"
        );
        assert!(
            !verify_password(&Argon2::default(), &hash, "fixture password"),
            "fixture must distinguish the default"
        );
    }
}
