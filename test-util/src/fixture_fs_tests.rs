//! Unit tests for the fixture filesystem helpers.

use rstest::rstest;
use tempfile::TempDir;

use super::*;

type Writer = fn(&Path, &[u8]) -> io::Result<()>;

#[rstest]
#[case::existing_directory(write_file, &["file.txt"])]
#[case::missing_parents(write_file_creating_parents, &["a", "b", "file.txt"])]
fn written_file_reads_back(#[case] writer: Writer, #[case] components: &[&str]) {
    let dir = TempDir::new().expect("temporary directory");
    let path = components
        .iter()
        .fold(dir.path().to_path_buf(), |acc, part| acc.join(part));

    writer(&path, b"hello").expect("write file");

    assert_eq!(
        read_to_string(&path).expect("read file"),
        "hello",
        "a written file should read back unchanged"
    );
}

#[test]
fn executables_carry_the_execute_bits() {
    let dir = TempDir::new().expect("temporary directory");
    let path = dir.path().join("script");

    write_executable(&path, b"#!/bin/sh\n").expect("write executable");

    let (parent, name) = open_parent(&path).expect("open parent");
    let mode = parent
        .metadata(name)
        .expect("metadata")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755, "the file should be mode 0755");
}

#[test]
fn a_path_without_a_file_name_is_rejected() {
    let error = write_file(Path::new("/"), b"x").expect_err("root has no file name");

    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidInput,
        "a path with no file name is invalid input"
    );
}

#[test]
fn relative_parents_missing_from_the_working_directory_are_created() {
    let dir = TempDir::new_in(".").expect("temporary directory in the working directory");
    let absolute = dir.path().join("new").join("sub").join("file.txt");
    let working_directory = std::env::current_dir().expect("working directory");
    let relative = absolute
        .strip_prefix(working_directory)
        .expect("the temporary directory is inside the working directory");

    write_file_creating_parents(relative, b"relative").expect("write relative file");

    assert_eq!(
        read_to_string(&absolute).expect("read file"),
        "relative",
        "a relative path with missing parents should be created in the working directory"
    );
}

#[test]
fn a_link_to_a_file_outside_its_directory_is_followed() {
    let dir = TempDir::new().expect("temporary directory");
    let shared = dir.path().join("shared");
    let links = dir.path().join("links");
    write_file_creating_parents(&shared.join("real.toml"), b"value = 1").expect("write target");
    write_file_creating_parents(&links.join("keep"), b"").expect("create link directory");
    let absolute_link = links.join("absolute.toml");
    let relative_link = links.join("relative.toml");
    std::os::unix::fs::symlink(shared.join("real.toml"), &absolute_link)
        .expect("create absolute link");
    std::os::unix::fs::symlink("../shared/real.toml", &relative_link)
        .expect("create relative link");

    assert_eq!(
        read_to_string(&absolute_link).expect("read through absolute link"),
        "value = 1",
        "an absolute link to another directory should be followed"
    );
    assert_eq!(
        read_to_string(&relative_link).expect("read through relative link"),
        "value = 1",
        "a relative link that leaves its directory should be followed"
    );

    let link_metadata =
        metadata(&absolute_link).expect("metadata through absolute link should succeed");
    assert!(
        link_metadata.is_file(),
        "metadata should follow the absolute link to the regular file"
    );
    assert_eq!(
        read_bytes(&relative_link).expect("bytes through relative link should succeed"),
        b"value = 1",
        "read_bytes should follow the relative link"
    );
}

#[rstest]
#[case::at_the_limit(40, true)]
#[case::beyond_the_limit(41, false)]
fn link_chains_are_followed_up_to_the_limit(#[case] links: usize, #[case] readable: bool) {
    let dir = TempDir::new().expect("temporary directory");
    write_file(&dir.path().join("link-0"), b"end").expect("write target");
    for index in 1..=links {
        std::os::unix::fs::symlink(
            format!("link-{}", index - 1),
            dir.path().join(format!("link-{index}")),
        )
        .expect("create link");
    }

    let outcome = read_to_string(&dir.path().join(format!("link-{links}")));

    assert_eq!(
        outcome.is_ok(),
        readable,
        "a chain of {links} links should be readable: {readable}"
    );
}

#[test]
fn a_missing_first_component_resolves_to_the_working_directory() {
    let existing = nearest_existing_ancestor(Path::new("no-such-top-level-dir/sub"))
        .expect("the working directory exists");

    assert_eq!(
        existing,
        Path::new("."),
        "a relative path with no existing component starts at the working directory"
    );
}

#[rstest]
#[case::wholly_missing_relative("no-such-top-level-dir/sub", ".", "no-such-top-level-dir/sub")]
#[case::working_directory_itself(".", ".", "")]
#[case::below_an_existing_directory("/tmp/a/b", "/tmp", "a/b")]
fn the_missing_suffix_is_what_lies_below_the_existing_ancestor(
    #[case] parent: &str,
    #[case] existing: &str,
    #[case] expected: &str,
) {
    let missing = missing_suffix(Path::new(parent), Path::new(existing))
        .expect("the existing ancestor is a prefix of the parent");

    assert_eq!(
        missing,
        Path::new(expected),
        "{parent} below {existing} should leave {expected} to create"
    );
}

#[test]
fn a_link_loop_is_reported() {
    let dir = TempDir::new().expect("temporary directory");
    let looped = dir.path().join("loop");
    std::os::unix::fs::symlink("loop", &looped).expect("create self link");

    let error = read_to_string(&looped).expect_err("a link loop cannot be read");

    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidInput,
        "a link loop is reported as invalid input"
    );
}

#[test]
fn binary_fixture_rejects_text_reads_without_losing_bytes() {
    let dir = TempDir::new().expect("temporary directory");
    let path = dir.path().join("binary");
    let bytes = [0xff, 0xfe];
    write_file(&path, &bytes).expect("write non-UTF-8 fixture");
    let error = read_to_string(&path).expect_err("invalid UTF-8 must fail");
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidData,
        "unexpected text error: {error}"
    );
    assert_eq!(
        read_bytes(&path).expect("read unchanged binary"),
        bytes,
        "text decoding changed the fixture"
    );
}

#[rstest]
#[case::empty(0, 0)]
#[case::exact(4, 4)]
#[case::excess(1024, 5)]
fn bounded_read_stops_after_probe(#[case] size: usize, #[case] consumed: u64) {
    let mut input = io::Cursor::new(vec![b'x'; size]);
    let result = read_bounded(&mut input, 4);
    assert_eq!(
        input.position(),
        consumed,
        "reader consumed beyond the needed bytes"
    );
    assert_eq!(
        result.is_ok(),
        size <= 4,
        "unexpected result for {size} bytes: {result:?}"
    );
}

#[test]
fn unrepresentable_probe_consumes_nothing() {
    let mut input = io::Cursor::new(b"x");
    let error = read_bounded(&mut input, u64::MAX).expect_err("probe would overflow");
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidInput,
        "expected invalid limit"
    );
    assert_eq!(
        input.position(),
        0,
        "invalid limit must fail before reading"
    );
}
