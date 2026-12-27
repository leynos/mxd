//! Execution policy for the validator harness.
//!
//! Local developer runs should stay informative when prerequisites such as
//! `hx` or a prebuilt server binary are absent. CI must fail closed instead of
//! silently skipping the validator path.

use std::env;

use thiserror::Error;

/// Environment variable that overrides whether validator prerequisites fail
/// closed.
pub const VALIDATOR_FAIL_CLOSED_ENV_VAR: &str = "MXD_VALIDATOR_FAIL_CLOSED";

/// Effective execution policy for validator prerequisite handling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ValidatorRunPolicy {
    /// Choose whether missing prerequisites fail the validator run.
    fail_closed: bool,
}

impl ValidatorRunPolicy {
    /// Load the effective policy from the environment.
    ///
    /// `MXD_VALIDATOR_FAIL_CLOSED` takes precedence when set. Otherwise common
    /// truthy `CI` values enable fail-closed behaviour.
    ///
    /// # Errors
    ///
    /// Returns an error if `MXD_VALIDATOR_FAIL_CLOSED` is present but is not a
    /// valid boolean string.
    pub fn load() -> Result<Self, ValidatorRunPolicyError> { Self::load_with_env(&RealEnv) }

    /// Return `true` when missing prerequisites should fail the run.
    #[must_use]
    pub const fn should_fail_closed(self) -> bool { self.fail_closed }

    /// Decide whether a prerequisite failure should skip or fail the test.
    #[must_use]
    pub fn prerequisite_resolution(
        self,
        prerequisite_message: impl Into<String>,
    ) -> PrerequisiteResolution {
        let message = prerequisite_message.into();
        if self.should_fail_closed() {
            PrerequisiteResolution::Fail(message)
        } else {
            PrerequisiteResolution::Skip(message)
        }
    }

    /// Prefer the explicit setting before interpreting common CI values.
    fn load_with_env(env_source: &impl EnvSource) -> Result<Self, ValidatorRunPolicyError> {
        if let Some(value) = env_source.var(VALIDATOR_FAIL_CLOSED_ENV_VAR) {
            return Ok(Self {
                fail_closed: parse_bool_env(VALIDATOR_FAIL_CLOSED_ENV_VAR, &value)?,
            });
        }

        Ok(Self {
            fail_closed: ci_env_enables_fail_closed(env_source.var("CI").as_deref()),
        })
    }
}

/// Result of evaluating how the harness should react to a missing prerequisite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrerequisiteResolution {
    /// Emit a skip message and return successfully.
    Skip(String),
    /// Fail the validator immediately.
    Fail(String),
}

/// Error raised when the execution policy environment is invalid.
#[derive(Debug, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum ValidatorRunPolicyError {
    /// An environment variable contained an invalid boolean string.
    #[error("environment variable {env_var} must be 'true' or 'false', got '{value}'")]
    InvalidBool {
        /// Environment variable name.
        env_var: &'static str,
        /// Invalid provided value.
        value: String,
    },
}

/// Read a named value at the process boundary or from a test map.
trait EnvSource {
    /// Return an optional string for one requested policy input.
    fn var(&self, key: &str) -> Option<String>;
}

/// Supply policy values from the current process environment.
struct RealEnv;

impl EnvSource for RealEnv {
    fn var(&self, key: &str) -> Option<String> { env::var(key).ok() }
}

/// Parse explicit fail-closed settings as boolean values.
fn parse_bool_env(env_var: &'static str, value: &str) -> Result<bool, ValidatorRunPolicyError> {
    value
        .parse::<bool>()
        .map_err(|_| ValidatorRunPolicyError::InvalidBool {
            env_var,
            value: value.to_owned(),
        })
}

/// Recognize common affirmative values used by CI providers.
fn ci_env_enables_fail_closed(value: Option<&str>) -> bool {
    matches!(
        value.map(str::trim).map(str::to_ascii_lowercase).as_deref(),
        Some("1" | "true" | "yes" | "on")
    )
}

#[cfg(test)]
mod tests {
    //! Unit tests for the validator flow policy.

    use std::collections::BTreeMap;

    use rstest::rstest;

    use super::*;

    #[derive(Debug, Default)]
    struct FakeEnv {
        values: BTreeMap<String, String>,
    }

    impl FakeEnv {
        fn with(mut self, key: &str, value: &str) -> Self {
            self.values.insert(key.to_owned(), value.to_owned());
            self
        }
    }

    impl EnvSource for FakeEnv {
        fn var(&self, key: &str) -> Option<String> { self.values.get(key).cloned() }
    }

    #[test]
    fn defaults_to_non_ci_skip_behaviour() {
        let policy = ValidatorRunPolicy::load_with_env(&FakeEnv::default()).expect("load policy");

        assert!(
            !policy.should_fail_closed(),
            "defaults to non ci skip behaviour: expected !policy.should_fail_closed()"
        );
    }

    #[test]
    fn ci_defaults_to_fail_closed() {
        let policy = ValidatorRunPolicy::load_with_env(&FakeEnv::default().with("CI", "true"))
            .expect("load policy");

        assert!(
            policy.should_fail_closed(),
            "ci defaults to fail closed: expected policy.should_fail_closed()"
        );
    }

    #[rstest]
    #[case("1")]
    #[case(" true ")]
    #[case("YES")]
    #[case("on")]
    fn common_truthy_ci_values_enable_fail_closed(#[case] value: &str) {
        let policy = ValidatorRunPolicy::load_with_env(&FakeEnv::default().with("CI", value))
            .expect("load policy");

        assert!(
            policy.should_fail_closed(),
            "common truthy ci values enable fail closed: expected policy.should_fail_closed()"
        );
    }

    #[test]
    fn explicit_override_beats_ci_detection() {
        let policy = ValidatorRunPolicy::load_with_env(
            &FakeEnv::default()
                .with("CI", "true")
                .with(VALIDATOR_FAIL_CLOSED_ENV_VAR, "false"),
        )
        .expect("load policy");

        assert!(
            !policy.should_fail_closed(),
            "explicit override beats ci detection: expected !policy.should_fail_closed()"
        );
    }

    #[test]
    fn invalid_override_is_reported() {
        let err = ValidatorRunPolicy::load_with_env(
            &FakeEnv::default().with(VALIDATOR_FAIL_CLOSED_ENV_VAR, "required"),
        )
        .expect_err("invalid override should fail");

        assert_eq!(
            err,
            ValidatorRunPolicyError::InvalidBool {
                env_var: VALIDATOR_FAIL_CLOSED_ENV_VAR,
                value: "required".to_owned(),
            },
            "invalid override is reported: err"
        );
    }

    #[test]
    fn prerequisite_resolution_reflects_policy() {
        let skip = ValidatorRunPolicy::default().prerequisite_resolution("missing hx");
        let fail = ValidatorRunPolicy { fail_closed: true }.prerequisite_resolution("missing hx");

        assert_eq!(
            skip,
            PrerequisiteResolution::Skip("missing hx".to_owned()),
            "prerequisite resolution reflects policy: skip"
        );
        assert_eq!(
            fail,
            PrerequisiteResolution::Fail("missing hx".to_owned()),
            "prerequisite resolution reflects policy: fail"
        );
    }
}
