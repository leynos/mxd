//! Expose Cargo's build identity to the UI test without depending on the
//! location of the outer test runner, which coverage tools can relocate.

use std::{
    env,
    io::{self, Write},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Let the contract test run this exact binary without starting a compiler.
    let script = env::current_exe()?;
    let path = script.to_str().ok_or("non-UTF-8 build script path")?;
    writeln!(io::stdout().lock(), "cargo::rustc-env=MXD_UI_SCRIPT={path}")?;
    let target = env::var("TARGET")?;
    let profile = env::var("PROFILE")?;
    let mut features: Vec<_> = env::vars_os()
        .filter_map(|(name, _)| name.into_string().ok())
        .filter(|name| name.starts_with("CARGO_FEATURE_"))
        .collect();
    features.sort_unstable();
    writeln!(
        io::stdout().lock(),
        "cargo::rustc-env=MXD_UI_BUILD={target}:{profile}:{}",
        features.join(",")
    )?;
    Ok(())
}
