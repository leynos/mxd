//! Environment-key interactions at the configuration boundary.
//!
//! `OrthoConfig` v0.12.0 deep-merges nested environment keys. A key set both
//! as a scalar and as an object is therefore rejected rather than resolved by
//! whichever variable the platform enumerates last. Sibling fields under one
//! subcommand namespace must still coexist.

use std::sync::Arc;

use anyhow::{Context, Result};
use ortho_config::{
    MapEnv,
    OrthoError,
    SubcommandFileContext,
    load_and_merge_subcommand_for_with_sources_at,
};
use rstest::rstest;
use tempfile::TempDir;

use super::{CreateUserArgs, discovery_environment, isolated_environment, load_config};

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

/// Sibling environment variables under one subcommand namespace coexist.
///
/// The selected-subcommand provider strips `MXD_CMDS_CREATE_USER_` and then
/// reads these as two flat sibling fields, so the injected loader must retain
/// both rather than letting one replace the other. Double-underscore nested
/// merging is covered by `scalar_and_object_environment_keys_conflict`, and
/// the process-backed provider is covered by
/// `environment_siblings_create_a_user_without_cli_values`.
#[rstest]
fn subcommand_environment_siblings_merge_together() -> Result<()> {
    let root = TempDir::new().context("create isolated config root")?;
    let discovery = discovery_environment(&root);
    let files = SubcommandFileContext::new(root.path(), &discovery);
    let environment = Arc::new(
        MapEnv::new()
            .with_var("MXD_CMDS_CREATE_USER_USERNAME", "environment-user")
            .with_var("MXD_CMDS_CREATE_USER_PASSWORD", "environment-password"),
    );
    let merged = load_and_merge_subcommand_for_with_sources_at::<CreateUserArgs>(
        &CreateUserArgs::default(),
        files,
        environment,
    )?;
    anyhow::ensure!(
        merged.username.as_deref() == Some("environment-user"),
        "sibling environment username was {:?}",
        merged.username
    );
    anyhow::ensure!(
        merged.password.as_deref() == Some("environment-password"),
        "sibling environment password was not retained"
    );
    Ok(())
}
