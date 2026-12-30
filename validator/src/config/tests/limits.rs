//! Exercise source byte admission before decoding validator configuration.

use super::*;

#[rstest]
#[case::below(CONFIG_LIMIT - 1)]
#[case::exact(CONFIG_LIMIT)]
#[case::over(CONFIG_LIMIT + 1)]
fn padded_config(temp_config_dir: TempDir, #[case] size: u64) {
    let mut contents = String::from("[validators]\nchat = true\n#");
    let length = usize::try_from(size).expect("fixture size fits usize");
    contents.extend(std::iter::repeat_n('x', length - contents.len()));
    let path = write_config(&temp_config_dir, &contents);
    let result = ValidatorConfig::load_from_sources(Some(&path), &FakeEnv::default());
    if size <= CONFIG_LIMIT {
        let config = result.expect("valid file within the budget");
        assert!(
            config.is_enabled(PendingValidator::Chat),
            "chat flag must survive padding"
        );
    } else {
        assert!(
            matches!(result, Err(ValidatorConfigError::ReadConfig { path: ref file, ref source })
                if file == &path && source.kind() == std::io::ErrorKind::FileTooLarge),
            "valid over-budget TOML must fail at admission: {result:?}"
        );
    }
}

#[rstest]
#[case::encoding(b"\xff", false)]
#[case::syntax(b"[validators", true)]
fn rejected_source(temp_config_dir: TempDir, #[case] bytes: &[u8], #[case] syntax: bool) {
    let path = config_path(&temp_config_dir);
    write_file(&path, bytes).expect("write malformed config");
    let error = ValidatorConfig::load_from_sources(Some(&path), &FakeEnv::default())
        .expect_err("malformed input must fail");
    match error {
        ValidatorConfigError::ParseConfig { path: file, .. } if syntax => {
            assert_eq!(file, path, "parser error must identify the input");
        }
        ValidatorConfigError::ReadConfig { path: file, source } if !syntax => {
            assert_eq!(file, path, "encoding error must identify the input");
            assert_eq!(
                source.kind(),
                std::io::ErrorKind::InvalidData,
                "expected invalid UTF-8"
            );
        }
        other => panic!("unexpected admission error: {other}"),
    }
}

#[rstest]
fn directory_read_fails(temp_config_dir: TempDir) {
    let path = temp_config_dir.path();
    let result = ValidatorConfig::load_from_sources(Some(path), &FakeEnv::default());
    assert!(
        matches!(result, Err(ValidatorConfigError::ReadConfig { path: ref file, .. }) if file == path),
        "directory must fail as a read of the selected path: {result:?}"
    );
}
