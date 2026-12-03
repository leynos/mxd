//! Configuration inheritance through the `extends` key.
//!
//! `OrthoConfig` v0.12.0 resolves an `extends` chain iteratively and bounds it
//! to 64 files. These cases drive the application's derived loader, so they
//! prove the behaviour survives discovery and the mxd adapter rather than only
//! `OrthoConfig`'s file module. The child-process counterpart lives in
//! `tests/cli_contracts.rs`.

use std::{fmt::Write as _, path::PathBuf};

use anyhow::{Context, Result, anyhow};
use ortho_config::{MAX_EXTENDS_DEPTH, OrthoError};
use rstest::rstest;
use tempfile::TempDir;

use super::{discovery_environment, load_config, select_file, write_config};

/// The limit the operation contract documents, independent of the upstream
/// constant so a change to that constant cannot silently move the boundary.
const DOCUMENTED_MAX_EXTENDS_DEPTH: usize = 64;

/// Write a `depth`-file chain and return the entry file's path.
///
/// `link_0.toml` is the root ancestor; each later link extends the one before
/// it, and `config.toml` extends the last link. The root also sets `bind`, so
/// a test can prove ancestor values reach the application configuration.
fn write_chain(root: &TempDir, depth: usize) -> Result<PathBuf> {
    anyhow::ensure!(depth >= 1, "a chain contains at least the entry file");
    for index in 0..depth - 1 {
        let mut body = String::new();
        if index == 0 {
            body.push_str("bind = 'ancestor:5500'\n");
        }
        writeln!(body, "database = 'link-{index}.db'")?;
        if index > 0 {
            writeln!(body, "extends = 'link_{}.toml'", index - 1)?;
        }
        write_config(root, &format!("link_{index}.toml"), &body)?;
    }
    let entry = depth - 1;
    let mut body = String::new();
    writeln!(body, "database = 'link-{entry}.db'")?;
    if entry > 0 {
        writeln!(body, "extends = 'link_{}.toml'", entry - 1)?;
    }
    write_config(root, "config.toml", &body)
}

/// Load the chain rooted at `path` with discovery confined to `root`.
fn load_chain(
    root: &TempDir,
    path: &std::path::Path,
) -> ortho_config::OrthoResult<super::AppConfig> {
    load_config(["mxd"], select_file(discovery_environment(root), path))
}

/// The upstream constant still names the documented limit.
#[rstest]
fn documented_limit_matches_the_upstream_constant() {
    assert_eq!(
        MAX_EXTENDS_DEPTH, DOCUMENTED_MAX_EXTENDS_DEPTH,
        "the documented extends limit and MAX_EXTENDS_DEPTH must agree"
    );
}

/// Chains up to the limit load with the leaf winning and ancestors visible.
#[rstest]
#[case(2)]
#[case(8)]
#[case(DOCUMENTED_MAX_EXTENDS_DEPTH)]
fn chains_up_to_the_limit_layer_ancestor_values(#[case] depth: usize) -> Result<()> {
    let root = TempDir::new().context("create isolated config root")?;
    let path = write_chain(&root, depth)?;
    let cfg = load_chain(&root, &path).map_err(|error| anyhow!(error))?;
    anyhow::ensure!(
        cfg.database == format!("link-{}.db", depth - 1),
        "the leaf must win database for a {depth}-file chain, got {:?}",
        cfg.database
    );
    anyhow::ensure!(
        cfg.bind == "ancestor:5500",
        "the root ancestor's bind must reach the application, got {:?}",
        cfg.bind
    );
    Ok(())
}

/// A missing extended file fails the load and names both files.
#[rstest]
fn missing_extends_parent_fails_the_load() -> Result<()> {
    let root = TempDir::new().context("create isolated config root")?;
    let path = write_config(&root, "config.toml", "extends = 'missing.toml'\n")?;
    let error = load_chain(&root, &path).expect_err("a missing extends parent must fail");
    anyhow::ensure!(
        matches!(error.as_ref(), OrthoError::File { .. }),
        "a missing parent must report a file error, received {error}"
    );
    let diagnostic = error.to_string();
    anyhow::ensure!(diagnostic.contains("missing.toml"), "{diagnostic}");
    anyhow::ensure!(diagnostic.contains("config.toml"), "{diagnostic}");
    anyhow::ensure!(diagnostic.contains("does not exist"), "{diagnostic}");
    Ok(())
}

/// One file past the limit is refused with the dedicated error.
#[rstest]
fn chain_beyond_the_limit_is_refused() -> Result<()> {
    let root = TempDir::new().context("create isolated config root")?;
    let path = write_chain(&root, DOCUMENTED_MAX_EXTENDS_DEPTH + 1)?;
    let error = load_chain(&root, &path).expect_err("an over-deep chain must fail");
    let OrthoError::ExtendsDepthExceeded { limit, chain } = error.as_ref() else {
        return Err(anyhow!("expected ExtendsDepthExceeded, received {error}"));
    };
    anyhow::ensure!(
        *limit == DOCUMENTED_MAX_EXTENDS_DEPTH,
        "expected the documented limit {DOCUMENTED_MAX_EXTENDS_DEPTH}, received {limit}"
    );
    anyhow::ensure!(
        chain.contains("link_0.toml"),
        "the diagnostic must name the refused root ancestor: {chain}"
    );
    anyhow::ensure!(
        chain.contains("config.toml"),
        "the diagnostic must name the entry file: {chain}"
    );
    Ok(())
}
