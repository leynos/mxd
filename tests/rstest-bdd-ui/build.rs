//! Expose Cargo's build identity to the UI test without depending on the
//! location of the outer test runner, which coverage tools can relocate.

#[cfg(not(test))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{env, io::Write};
    let names = env::vars_os().filter_map(|(name, _)| name.into_string().ok());
    let line = directive(env::var("TARGET"), env::var("PROFILE"), names)?;
    writeln!(std::io::stdout().lock(), "{line}")?;
    Ok(())
}

pub(crate) fn directive(
    target: Result<String, std::env::VarError>,
    profile: Result<String, std::env::VarError>,
    names: impl Iterator<Item = String>,
) -> Result<String, std::env::VarError> {
    let mut features: Vec<_> = names
        .filter(|name| name.starts_with("CARGO_FEATURE_"))
        .collect();
    features.sort_unstable();
    Ok(format!(
        "cargo::rustc-env=MXD_UI_BUILD={}:{}:{}",
        target?,
        profile?,
        features.join(",")
    ))
}
