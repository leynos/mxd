//! Property tests for CTE-backed news and file-node path resolution.
//!
//! Generated paths use the fixed scenario segment alphabet plus empty and
//! unknown segments and depths beyond the seeded trees. Each path is checked
//! against a small in-memory model of the fixture tree so valid listings and
//! invalid-path errors are compared with the same expectations.

use std::cell::Cell;

use proptest::{prelude::*, test_runner::RngSeed};
use test_util::AnyError;
use tokio::runtime::Runtime;

use super::{
    bodies::seed_news_tree,
    file_paths::{SeededFileTree, seed_file_tree},
};
use crate::db::{
    DbConnection,
    FileNodeLookupError,
    PathLookupError,
    list_names_at_path,
    resolve_file_node_path,
};

/// Segment alphabet shared by the path generators.
const SEGMENT_ALPHABET: &[&str] = &[
    "Bundle",
    "Sub",
    "Deep",
    "TopCategory",
    "General",
    "Inside",
    "DeepCategory",
    "Another",
    "Docs",
    "Nested",
    "guide.txt",
    "guide-link",
    "Missing",
    "Extra",
    "",
];

const PATH_PROPERTY_CASES: u32 = 64;
const PATH_PROPERTY_SEED: u64 = 0x905;

/// Expected news listing for a generated path.
#[derive(Debug)]
enum NewsExpectation {
    Invalid,
    Names(Vec<&'static str>),
}

/// Expected file-node result for a generated path.
#[derive(Debug)]
enum FileExpectation {
    Invalid,
    Absent,
    Node(&'static str, i32),
}

fn segment_strategy() -> impl Strategy<Value = &'static str> {
    prop::sample::select(SEGMENT_ALPHABET)
}

fn path_strategy() -> impl Strategy<Value = String> {
    (
        prop::collection::vec(segment_strategy(), 0..=7),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(segments, leading, trailing)| {
            let body = segments.join("/");
            match (leading, trailing) {
                (false, false) => body,
                (true, false) => format!("/{body}"),
                (false, true) => format!("{body}/"),
                (true, true) => format!("/{body}/"),
            }
        })
}

fn parse_segments(path: &str) -> Result<Vec<&str>, ()> {
    let trimmed = path.trim_matches('/');
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let segments: Vec<&str> = trimmed.split('/').collect();
    if segments.iter().any(|segment| segment.is_empty()) {
        return Err(());
    }
    Ok(segments)
}

fn news_expectation(parsed: &Result<Vec<&str>, ()>) -> NewsExpectation {
    let Ok(segments) = parsed else {
        return NewsExpectation::Invalid;
    };
    match segments.as_slice() {
        [] => NewsExpectation::Names(vec!["Bundle", "Another", "TopCategory"]),
        ["Bundle"] => NewsExpectation::Names(vec!["Sub", "General"]),
        ["Bundle", "Sub"] => NewsExpectation::Names(vec!["Deep", "Inside"]),
        ["Bundle", "Sub", "Deep"] => NewsExpectation::Names(vec!["DeepCategory"]),
        _ => NewsExpectation::Invalid,
    }
}

fn file_expectation(parsed: &Result<Vec<&str>, ()>, tree: &SeededFileTree) -> FileExpectation {
    let Ok(segments) = parsed else {
        return FileExpectation::Invalid;
    };
    match segments.as_slice() {
        ["Docs"] => FileExpectation::Node("Docs", tree.folder),
        ["Docs", "Nested"] => FileExpectation::Node("Nested", tree.subfolder),
        ["Docs", "Nested", "guide.txt"] => FileExpectation::Node("guide.txt", tree.file),
        ["guide-link"] => FileExpectation::Node("guide-link", tree.alias),
        _ => FileExpectation::Absent,
    }
}

fn path_config() -> ProptestConfig {
    ProptestConfig {
        cases: PATH_PROPERTY_CASES,
        rng_seed: RngSeed::Fixed(PATH_PROPERTY_SEED),
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

fn check_news_path(
    path: &str,
    expected: &NewsExpectation,
    actual: &Result<Vec<String>, PathLookupError>,
) -> Result<(), String> {
    let is_match = match (expected, actual) {
        (NewsExpectation::Names(names), Ok(actual_names)) => actual_names == names,
        (NewsExpectation::Invalid, Err(PathLookupError::InvalidPath)) => true,
        _ => false,
    };
    if is_match {
        return Ok(());
    }
    let message = match expected {
        NewsExpectation::Names(_) => {
            format!("valid news path {path:?} should list {expected:?}, got {actual:?}")
        }
        NewsExpectation::Invalid => {
            format!("invalid news path {path:?} should return InvalidPath, got {actual:?}")
        }
    };
    Err(message)
}

fn check_file_path(
    path: &str,
    expected: &FileExpectation,
    actual: &Result<Option<crate::models::FileNode>, FileNodeLookupError>,
) -> Result<(), String> {
    let is_match = match (expected, actual) {
        (FileExpectation::Node(name, id), Ok(Some(node))) => node.name == *name && node.id == *id,
        // Paths under `Docs` are valid even when absent, while invalid paths
        // must raise the lookup error rather than resolve to `None`.
        (FileExpectation::Absent, Ok(None))
        | (FileExpectation::Invalid, Err(FileNodeLookupError::InvalidPath)) => true,
        _ => false,
    };
    if is_match {
        return Ok(());
    }
    let message = match expected {
        FileExpectation::Node(..) => {
            format!("valid file path {path:?} should resolve {expected:?}, got {actual:?}")
        }
        FileExpectation::Absent => {
            format!("absent or root file path {path:?} should resolve to None, got {actual:?}")
        }
        FileExpectation::Invalid => {
            format!("invalid file path {path:?} should return InvalidPath, got {actual:?}")
        }
    };
    Err(message)
}

async fn check_path_against_models(
    conn: &mut DbConnection,
    path: &str,
    tree: &SeededFileTree,
) -> Result<(), String> {
    let parsed = parse_segments(path);
    let news_expected = news_expectation(&parsed);
    let file_expected = file_expectation(&parsed, tree);
    let news_actual = list_names_at_path(conn, Some(path)).await;
    check_news_path(path, &news_expected, &news_actual)?;
    let file_actual = resolve_file_node_path(conn, path).await;
    check_file_path(path, &file_expected, &file_actual)
}

/// Run the generated path property against a seeded migrated connection.
///
/// # Errors
///
/// Returns any query error converted into a property failure.
pub(super) fn run_path_property(runtime: &Runtime, mut conn: DbConnection) -> Result<(), AnyError> {
    let tree = runtime.block_on(async {
        seed_news_tree(&mut conn).await?;
        seed_file_tree(&mut conn).await
    })?;
    let conn_cell = Cell::new(Some(conn));
    proptest!(path_config(), |(path in path_strategy())| {
        let Some(mut case_conn) = conn_cell.take() else {
            return Err(TestCaseError::fail("property connection missing"));
        };
        let outcome = runtime.block_on(check_path_against_models(&mut case_conn, &path, &tree));
        conn_cell.set(Some(case_conn));
        if let Err(message) = outcome {
            return Err(TestCaseError::fail(message));
        }
    });
    Ok(())
}
