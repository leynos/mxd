//! Tests for optional configuration file formats.

use anyhow::Result;
#[cfg(any(feature = "json5", feature = "yaml"))]
use ortho_config::OrthoError;
use rstest::rstest;
use tempfile::TempDir;

use super::*;

/// JSON5 syntax loads when the `json5` feature is enabled.
#[cfg(feature = "json5")]
#[rstest]
fn json5_config_is_loaded_by_ortho_config() -> Result<()> {
    let root = TempDir::new()?;
    let path = write_config(&root, "config.json5", "{ bind: 'json5.example:5500' }")?;
    let cfg = load_config(["mxd"], select_file(isolated_environment(&root)?, &path))?;
    ensure_equal!(cfg.bind.as_str(), "json5.example:5500", "JSON5 bind")?;
    Ok(())
}

/// Malformed JSON5 reports a file error naming the selected path.
#[cfg(feature = "json5")]
#[rstest]
fn malformed_json5_reports_a_file_error() -> Result<()> {
    let root = TempDir::new()?;
    let path = write_config(&root, "malformed.json5", "{ bind: ")?;
    let error = load_config(["mxd"], select_file(isolated_environment(&root)?, &path))
        .expect_err("malformed JSON5 must fail");
    let OrthoError::File {
        path: error_path, ..
    } = error.as_ref()
    else {
        return Err(anyhow::anyhow!(
            "malformed JSON5 must report a file error, received {error}"
        ));
    };
    anyhow::ensure!(
        error_path.is_absolute() && error_path == &path,
        "expected selected path {path:?}, received {error_path:?}"
    );
    let diagnostic = error.to_string();
    anyhow::ensure!(diagnostic.contains("malformed.json5"), "{diagnostic}");
    Ok(())
}

/// `yes`, `no`, `on`, and `off` remain YAML 1.2 strings.
#[cfg(feature = "yaml")]
#[rstest]
#[case::yes("yes")]
#[case::no("no")]
#[case::on("on")]
#[case::off("off")]
fn yaml_uses_yaml_12_string_scalars(#[case] scalar: &str) -> Result<()> {
    let root = TempDir::new()?;
    let path = write_config(&root, "config.yaml", &format!("bind: {scalar}\n"))?;
    let cfg = load_config(["mxd"], select_file(isolated_environment(&root)?, &path))?;
    ensure_equal!(cfg.bind.as_str(), scalar, "YAML 1.2 string bind")?;
    Ok(())
}

/// `true` and `false` decode as YAML 1.2 booleans.
#[cfg(feature = "yaml")]
#[rstest]
#[case::true_literal("true", true)]
#[case::false_literal("false", false)]
fn yaml_uses_yaml_12_boolean_scalars(#[case] scalar: &str, #[case] expected: bool) -> Result<()> {
    let root = TempDir::new()?;
    let path = write_config(&root, "config.yaml", &format!("bind: {scalar}\n"))?;
    let chain = ortho_config::load_config_file_as_chain(&path)?
        .ok_or_else(|| anyhow::anyhow!("selected YAML file was not loaded"))?;
    let (value, _) = chain
        .values
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("selected YAML file had no layer"))?;
    ensure_equal!(
        value.get("bind"),
        Some(&serde_json::Value::Bool(expected)),
        "YAML 1.2 boolean scalar",
    )?;
    Ok(())
}

/// Duplicate YAML keys fail as a file error with the offending key and file
/// named.
///
/// v0.12.0 reports malformed JSON5 and YAML files as `OrthoError::File`, with
/// the path attached, instead of as `OrthoError::Merge`. This matches
/// `load_first` and the existing TOML contract.
#[cfg(feature = "yaml")]
#[rstest]
fn yaml_duplicate_keys_are_rejected() -> Result<()> {
    let root = TempDir::new()?;
    let path = write_config(&root, "duplicate.yaml", "bind: first\nbind: second\n")?;
    let error = load_config(["mxd"], select_file(isolated_environment(&root)?, &path))
        .err()
        .ok_or_else(|| anyhow::anyhow!("duplicate YAML keys must fail"))?;
    let OrthoError::File {
        path: error_path, ..
    } = error.as_ref()
    else {
        return Err(anyhow::anyhow!(
            "malformed YAML must report a file error, received {error}"
        ));
    };
    anyhow::ensure!(
        error_path.is_absolute() && error_path == &path,
        "expected selected path {path:?}, received {error_path:?}"
    );
    let diagnostic = error.to_string();
    anyhow::ensure!(
        diagnostic.contains("duplicate mapping key: bind"),
        "{diagnostic}"
    );
    anyhow::ensure!(diagnostic.contains("duplicate.yaml"), "{diagnostic}");
    Ok(())
}
