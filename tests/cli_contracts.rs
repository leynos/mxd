//! Process-level checks for mxd CLI output and exit contracts.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result};
use cap_std::{ambient_authority, fs::Dir};
use rstest::rstest;
use tempfile::TempDir;

const GENERATED_MAN_PAGE: &str = include_str!(concat!(env!("OUT_DIR"), "/mxd.1"));

/// Run the built `mxd` binary with a clean environment.
fn run_mxd(
    args: &[&str],
    environment: &[(&str, &str)],
    current_dir: Option<&Path>,
) -> std::io::Result<std::process::Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mxd"));
    command
        .env_clear()
        .env("LC_ALL", "C")
        .args(args)
        .envs(environment.iter().copied());
    if let Some(directory) = current_dir {
        command.current_dir(directory);
    }
    command.output()
}

/// Write `contents` to `name` under `root`.
fn write_fixture(root: &TempDir, name: &str, contents: &str) -> Result<()> {
    let directory = Dir::open_ambient_dir(root.path(), ambient_authority())
        .context("open CLI fixture directory")?;
    directory
        .write(name, contents.as_bytes())
        .context("write CLI fixture")
}

/// Return the UTF-8 path of a fixture under `root`.
fn fixture_path(root: &TempDir, name: &str) -> Result<String> {
    root.path()
        .join(name)
        .into_os_string()
        .into_string()
        .map_err(|_| anyhow::anyhow!("temporary {name} path is not UTF-8"))
}

/// Write a `depth`-file `extends` chain and return the entry file's path.
///
/// `root_line` is written into the root ancestor, so a caller can place an
/// invalid inherited value there and prove the process loader followed the
/// chain before reporting a merge failure.
fn write_extends_chain(root: &TempDir, depth: usize, root_line: &str) -> Result<String> {
    anyhow::ensure!(depth >= 1, "a chain contains at least the entry file");
    for index in 0..depth - 1 {
        let mut body = String::new();
        if index == 0 {
            body.push_str(root_line);
        }
        writeln!(body, "database = 'link-{index}.db'")?;
        if index > 0 {
            writeln!(body, "extends = 'link_{}.toml'", index - 1)?;
        }
        write_fixture(root, &format!("link_{index}.toml"), &body)?;
    }
    let entry = depth - 1;
    let mut body = String::new();
    writeln!(body, "database = 'link-{entry}.db'")?;
    if entry > 0 {
        writeln!(body, "extends = 'link_{}.toml'", entry - 1)?;
    }
    write_fixture(root, "config.toml", &body)?;
    fixture_path(root, "config.toml")
}

/// Environment that confines discovery to directories under `root`.
fn isolated_discovery_environment(root: &TempDir) -> Result<Vec<(String, String)>> {
    let directory = Dir::open_ambient_dir(root.path(), ambient_authority())
        .context("open isolated discovery root")?;
    for path in ["home", "xdg-config-home", "xdg-config-dirs"] {
        directory
            .create_dir(path)
            .with_context(|| format!("create isolated discovery directory {path}"))?;
    }

    [
        ("HOME", "home"),
        ("XDG_CONFIG_HOME", "xdg-config-home"),
        ("XDG_CONFIG_DIRS", "xdg-config-dirs"),
    ]
    .into_iter()
    .map(|(key, name)| Ok((key.to_owned(), fixture_path(root, name)?)))
    .collect::<Result<Vec<_>>>()
}

/// Assert the failure exit status, an empty stdout, and each diagnostic.
fn assert_failure_contract(
    output: &std::process::Output,
    expected_status: i32,
    expected_diagnostics: &[&str],
) -> Result<()> {
    anyhow::ensure!(
        output.status.code() == Some(expected_status),
        "expected exit status {expected_status}, got {:?}",
        output.status.code()
    );
    anyhow::ensure!(output.stdout.is_empty(), "failed CLI writes to stdout");

    let stderr = String::from_utf8_lossy(&output.stderr);
    for diagnostic in expected_diagnostics {
        anyhow::ensure!(stderr.contains(diagnostic), "{stderr}");
    }

    Ok(())
}

/// `--help` writes usage to stdout, nothing to stderr, and exits 0.
#[rstest]
fn help_uses_stdout_and_exits_successfully() -> Result<()> {
    let output = run_mxd(&["--help"], &[], None)?;
    anyhow::ensure!(
        output.status.code() == Some(0),
        "help exits successfully, got {:?}",
        output.status.code()
    );
    anyhow::ensure!(output.stdout.windows(5).any(|w| w == b"Usage"));
    anyhow::ensure!(output.stdout.windows(4).any(|w| w == b"bind"));
    anyhow::ensure!(output.stderr.is_empty());
    Ok(())
}

#[derive(Clone, Copy, Debug)]
enum CliFailureScenario {
    UnknownSubcommand,
    InvalidValue,
    MissingEnvironmentConfig,
    MissingCliConfig,
    MalformedExplicitConfig,
    MalformedProjectDotfile,
    ScalarObjectEnvironmentConflict,
    InvalidInheritedValue,
    OverDeepExtendsChain,
}

struct CliFailureCase {
    arguments: Vec<String>,
    environment: Vec<(String, String)>,
    expected_status: i32,
    diagnostics: &'static [&'static str],
    current_dir: Option<PathBuf>,
}

impl CliFailureCase {
    /// Build a case from its arguments, environment, status, and diagnostics.
    fn new(
        arguments: &[&str],
        environment: Vec<(String, String)>,
        expected_status: i32,
        diagnostics: &'static [&'static str],
    ) -> Self {
        Self {
            arguments: arguments
                .iter()
                .map(|argument| (*argument).to_owned())
                .collect(),
            environment,
            expected_status,
            diagnostics,
            current_dir: None,
        }
    }

    /// Run the case from `path` so project dotfiles are discovered.
    fn in_directory(mut self, path: &Path) -> Self {
        self.current_dir = Some(path.to_path_buf());
        self
    }
}

/// Build the fixture and expectations for an `extends` failure scenario.
fn build_extends_failure_case(
    root: &TempDir,
    scenario: CliFailureScenario,
) -> Result<CliFailureCase> {
    match scenario {
        CliFailureScenario::InvalidInheritedValue => {
            let entry = write_extends_chain(root, 2, "argon2_m_cost = 'fast'\n")?;
            Ok(CliFailureCase::new(
                &[],
                vec![("MXD_CONFIG_PATH".to_owned(), entry)],
                1,
                &[
                    "load configuration",
                    r#"invalid type: string "fast", expected u32"#,
                ],
            ))
        }
        CliFailureScenario::OverDeepExtendsChain => {
            let entry = write_extends_chain(root, 65, "")?;
            Ok(CliFailureCase::new(
                &[],
                vec![("MXD_CONFIG_PATH".to_owned(), entry)],
                1,
                &[
                    "load configuration",
                    "extends chain exceeds the maximum depth",
                    "64 files",
                ],
            ))
        }
        _ => Err(anyhow::anyhow!("not an extends failure scenario")),
    }
}

/// Build the scalar/object environment conflict case.
fn build_scalar_object_conflict_case(root: &TempDir) -> Result<CliFailureCase> {
    let mut environment = isolated_discovery_environment(root)?;
    environment.extend([
        ("MXD_BIND".to_owned(), "127.0.0.1:5500".to_owned()),
        ("MXD_BIND__HOST".to_owned(), "127.0.0.1".to_owned()),
    ]);
    Ok(CliFailureCase::new(
        &[],
        environment,
        1,
        &["load configuration", "conflicts"],
    ))
}

/// Build the fixtures and expectations for `scenario`.
fn build_failure_case(root: &TempDir, scenario: CliFailureScenario) -> Result<CliFailureCase> {
    let case = match scenario {
        CliFailureScenario::UnknownSubcommand => CliFailureCase::new(
            &["not-a-command"],
            Vec::new(),
            2,
            &["unrecognized subcommand"],
        ),
        CliFailureScenario::InvalidValue => CliFailureCase::new(
            &["--argon2-m-cost", "not-a-number"],
            Vec::new(),
            2,
            &["invalid value"],
        ),
        CliFailureScenario::MissingEnvironmentConfig => CliFailureCase::new(
            &["--bind", "127.0.0.1:5500"],
            vec![(
                "MXD_CONFIG_PATH".to_owned(),
                fixture_path(root, "missing.toml")?,
            )],
            1,
            &["load configuration", "missing.toml"],
        ),
        CliFailureScenario::MissingCliConfig => CliFailureCase::new(
            &[
                "--config-path",
                &fixture_path(root, "missing.toml")?,
                "--bind",
                "127.0.0.1:5500",
            ],
            Vec::new(),
            1,
            &["load configuration", "missing.toml"],
        ),
        CliFailureScenario::MalformedExplicitConfig => {
            write_fixture(root, "malformed.toml", "bind = [")?;
            CliFailureCase::new(
                &["--bind", "127.0.0.1:5500"],
                vec![(
                    "MXD_CONFIG_PATH".to_owned(),
                    fixture_path(root, "malformed.toml")?,
                )],
                1,
                &["load configuration", "malformed.toml"],
            )
        }
        CliFailureScenario::MalformedProjectDotfile => {
            write_fixture(root, ".mxd.toml", "bind = [")?;
            CliFailureCase::new(
                &["--bind", "127.0.0.1:5500"],
                isolated_discovery_environment(root)?,
                1,
                &["load configuration", ".mxd.toml"],
            )
            .in_directory(root.path())
        }
        CliFailureScenario::ScalarObjectEnvironmentConflict => {
            return build_scalar_object_conflict_case(root);
        }
        CliFailureScenario::InvalidInheritedValue | CliFailureScenario::OverDeepExtendsChain => {
            return build_extends_failure_case(root, scenario);
        }
    };

    Ok(case)
}

#[rstest]
/// Each failure scenario keeps its exit status, streams, and diagnostics.
#[case::unknown_subcommand(CliFailureScenario::UnknownSubcommand)]
#[case::invalid_value(CliFailureScenario::InvalidValue)]
#[case::missing_environment_config(CliFailureScenario::MissingEnvironmentConfig)]
#[case::missing_cli_config(CliFailureScenario::MissingCliConfig)]
#[case::malformed_explicit_config(CliFailureScenario::MalformedExplicitConfig)]
#[case::malformed_project_dotfile(CliFailureScenario::MalformedProjectDotfile)]
#[case::scalar_object_environment_conflict(CliFailureScenario::ScalarObjectEnvironmentConflict)]
#[case::invalid_inherited_value(CliFailureScenario::InvalidInheritedValue)]
#[case::over_deep_extends_chain(CliFailureScenario::OverDeepExtendsChain)]
fn cli_failure_scenarios_preserve_exit_and_stream_contracts(
    #[case] scenario: CliFailureScenario,
) -> Result<()> {
    let root = TempDir::new().context("create CLI failure fixture root")?;
    let case = build_failure_case(&root, scenario)?;
    let argument_refs = case
        .arguments
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let environment_refs = case
        .environment
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect::<Vec<_>>();
    let output = run_mxd(
        &argument_refs,
        &environment_refs,
        case.current_dir.as_deref(),
    )?;

    assert_failure_contract(&output, case.expected_status, case.diagnostics)
}

#[path = "cli_contracts/argument_placement.rs"]
mod argument_placement;

/// The generated man page carries the shared options and subcommands.
#[rstest]
fn generated_man_page_keeps_shared_cli_options_and_subcommands() {
    assert!(
        GENERATED_MAN_PAGE.contains(r"\-\-bind"),
        "generated man page is missing the --bind option"
    );
    assert!(
        GENERATED_MAN_PAGE.contains(r"create\-user"),
        "generated man page is missing the create-user subcommand"
    );
}
