//! Scalar/object environment conflicts at the configuration boundary.
//!
//! `OrthoConfig` v0.12.0 deep-merges nested environment keys. A key set both as
//! a scalar and as an object is therefore rejected rather than resolved by
//! whichever variable the platform enumerates last.

use anyhow::{Context, Result};
use ortho_config::OrthoError;
use rstest::rstest;
use tempfile::TempDir;

use super::{isolated_environment, load_config};

/// `MXD_BIND` and `MXD_BIND__HOST` describe `bind` as both a string and an
/// object, so the load must fail and name the conflict.
#[rstest]
fn scalar_and_object_environment_keys_conflict() -> Result<()> {
    let root = TempDir::new().context("create isolated config root")?;
    let environment = isolated_environment(&root)?
        .with_var("MXD_BIND", "127.0.0.1:5500")
        .with_var("MXD_BIND__HOST", "127.0.0.1");
    let error = load_config(["mxd"], environment)
        .expect_err("a scalar/object environment conflict must fail");
    anyhow::ensure!(
        matches!(
            error.as_ref(),
            OrthoError::Merge { .. } | OrthoError::Gathering(_) | OrthoError::Aggregate(_)
        ),
        "conflicts remain gathering or merge errors, received {error}"
    );
    let diagnostic = error.to_string();
    anyhow::ensure!(diagnostic.contains("conflicts"), "{diagnostic}");
    anyhow::ensure!(
        diagnostic.contains("object") && diagnostic.contains("string"),
        "{diagnostic}"
    );
    Ok(())
}
