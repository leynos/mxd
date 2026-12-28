//! Shared process-level tracing policy for the two server binaries.

use std::ffi::OsStr;

use anyhow::{Context, Result};
use tracing_subscriber::{
    filter::{LevelFilter, Targets},
    prelude::*,
};

/// Install the subscriber before constructing a runtime or dispatching a command.
pub(crate) fn initialize(level: Option<&OsStr>) -> Result<()> {
    let filter = match level {
        None => LevelFilter::WARN,
        Some(value) => value
            .to_str()
            .and_then(|text| text.parse::<LevelFilter>().ok())
            .context("invalid MXD_LOG_LEVEL")?,
    };
    // Only reviewed event targets may reach the production sink.
    let targets = Targets::new()
        .with_target("mxd::server::audit_report", filter)
        .with_target("mxd::migration", filter);
    let output = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_filter(targets);
    tracing::subscriber::set_global_default(tracing_subscriber::registry().with(output))
        .context("failed to install server tracing")
}

#[cfg(test)]
mod tests {
    //! Each binary test process owns its own global subscriber.

    use super::*;

    #[test]
    fn rejects_invalid_levels_and_repeated_installation() {
        let invalid = initialize(Some(OsStr::new("unsupported"))).expect_err("invalid level");
        assert_eq!(
            invalid.to_string(),
            "invalid MXD_LOG_LEVEL",
            "do not echo the input"
        );
        initialize(None).expect("first installation succeeds");
        let repeated = initialize(None).expect_err("global subscriber must be unique");
        assert_eq!(
            repeated.to_string(),
            "failed to install server tracing",
            "report initialization failure"
        );
    }
}
