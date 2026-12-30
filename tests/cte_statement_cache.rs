//! Focused regression tests for the `diesel-cte-ext` beta query identity fix.
//!
//! MXD's production code uses only recursive `WithRecursive` CTEs through the
//! path helpers. It does not call the non-recursive `WithCte` builder, so the
//! upstream prepared-statement identity correction is covered here by a
//! minimal consumer that shares one connection across queries with different
//! runtime column lists. The raw-SQL cases check rendered SQL and recursive
//! reuse; Diesel intentionally marks raw SQL fragments as unsafe to cache.

#![cfg(feature = "sqlite")]

use diesel::{
    Connection,
    QueryDsl,
    RunQueryDsl,
    connection::SimpleConnection,
    dsl::sql,
    sql_types::Integer,
    sqlite::SqliteConnection,
};
use diesel_cte_ext::{CteParts, RecursiveCTEExt, RecursiveParts};
use mxd::schema::{news_bundles, news_categories};
use proptest::{prelude::*, test_runner::RngSeed};

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

fn ensure_equal<T>(context: &'static str, actual: &[T], expected: &[T]) -> TestResult<()>
where
    T: PartialEq + std::fmt::Debug,
{
    if actual == expected {
        Ok(())
    } else {
        Err(format!("{context}: expected {expected:?}, got {actual:?}").into())
    }
}

/// A raw SQL CTE specification used to check rendered SQL and recursive reuse.
#[derive(Debug, Clone, Copy)]
struct CteSpec {
    name: &'static str,
    columns: &'static [&'static str],
    cte: &'static str,
    body: &'static str,
}

type CteCase = (CteSpec, CteSpec, &'static [i32], &'static [i32]);

const fn cte_fragment_text_case() -> CteCase {
    let first = CteSpec {
        name: "seed",
        columns: &["n"],
        cte: "SELECT 1",
        body: "SELECT n FROM seed",
    };
    let second = CteSpec {
        cte: "SELECT 2",
        ..first
    };
    (first, second, &[1], &[2])
}

const fn cte_name_and_column_case() -> CteCase {
    let first = CteSpec {
        name: "a",
        columns: &["x"],
        cte: "SELECT 1",
        body: "SELECT x * 10 FROM a",
    };
    let second = CteSpec {
        name: "b",
        columns: &["y"],
        cte: "SELECT 2",
        body: "SELECT y * 100 FROM b",
    };
    (first, second, &[10], &[200])
}

fn load_raw_cte(conn: &mut SqliteConnection, spec: &CteSpec) -> TestResult<Vec<i32>> {
    // Raw SQL fragments are not prepared-statement-cacheable; these cases only
    // check that the builder renders each query's own SQL.
    let rows = conn
        .with_cte(
            spec.name,
            spec.columns,
            CteParts::new(sql::<Integer>(spec.cte), sql::<Integer>(spec.body)),
        )
        .load(conn)?;
    Ok(rows)
}

fn assert_distinct_raw_cte_rows(
    first: &CteSpec,
    second: &CteSpec,
    expected_first: &[i32],
    expected_second: &[i32],
) -> TestResult<()> {
    let mut conn = SqliteConnection::establish(":memory:")?;
    ensure_equal(
        "first CTE",
        &load_raw_cte(&mut conn, first)?,
        expected_first,
    )?;
    ensure_equal(
        "second CTE",
        &load_raw_cte(&mut conn, second)?,
        expected_second,
    )
}

fn load_recursive(conn: &mut SqliteConnection, limit: u8) -> TestResult<Vec<i32>> {
    let step = format!("SELECT n + 1 FROM nums WHERE n < {limit}");
    let rows = conn
        .with_recursive(
            "nums",
            &["n"],
            RecursiveParts::new(
                sql::<Integer>("SELECT 1"),
                sql::<Integer>(&step),
                sql::<Integer>("SELECT n FROM nums ORDER BY n"),
            ),
        )
        .load(conn)?;
    Ok(rows)
}

/// Typed fragments are cacheable and have static query IDs, so only the CTE's
/// runtime column list distinguishes these queries. Before beta1, the second
/// query reused the first prepared statement and returned `(1, Some(30))`.
fn load_typed_cte(
    conn: &mut SqliteConnection,
    columns: &'static [&'static str],
) -> TestResult<Vec<(i32, Option<i32>)>> {
    let rows = conn
        .with_cte(
            "news_categories",
            columns,
            CteParts::new(
                news_bundles::table.select((news_bundles::id, news_bundles::parent_bundle_id)),
                news_categories::table.select((news_categories::id, news_categories::bundle_id)),
            ),
        )
        .load(conn)?;
    Ok(rows)
}

#[test]
fn typed_with_cte_queries_honour_their_runtime_column_lists() -> TestResult<()> {
    let mut conn = SqliteConnection::establish(":memory:")?;
    conn.batch_execute(
        "CREATE TABLE news_bundles (id INTEGER PRIMARY KEY, parent_bundle_id INTEGER);
         CREATE TABLE news_categories (id INTEGER, bundle_id INTEGER);
         INSERT INTO news_bundles (id, parent_bundle_id) VALUES (1, 30);",
    )?;

    // With `id` first, the CTE binds bundle id -> id and parent id -> bundle_id.
    ensure_equal(
        "news_categories (id, bundle_id)",
        &load_typed_cte(&mut conn, &["id", "bundle_id"])?,
        &[(1, Some(30))],
    )?;
    // Swapping the runtime column list swaps the projected values: (30, Some(1)).
    ensure_equal(
        "news_categories (bundle_id, id)",
        &load_typed_cte(&mut conn, &["bundle_id", "id"])?,
        &[(30, Some(1))],
    )?;
    // The first query must still keep its own identity after the second run.
    ensure_equal(
        "news_categories (id, bundle_id) repeated",
        &load_typed_cte(&mut conn, &["id", "bundle_id"])?,
        &[(1, Some(30))],
    )?;
    Ok(())
}

#[test]
fn with_cte_queries_render_their_own_sql() -> TestResult<()> {
    for case in [cte_fragment_text_case(), cte_name_and_column_case()] {
        let (first, second, expected_first, expected_second) = case;
        assert_distinct_raw_cte_rows(&first, &second, expected_first, expected_second)?;
    }
    Ok(())
}

#[test]
fn with_recursive_queries_with_different_fragment_text_render_their_own_sql() -> TestResult<()> {
    let mut conn = SqliteConnection::establish(":memory:")?;
    ensure_equal("count to 2", &load_recursive(&mut conn, 2)?, &[1, 2])?;
    ensure_equal("count to 4", &load_recursive(&mut conn, 4)?, &[1, 2, 3, 4])
}

/// Owned CTE specification generated by the statement-cache property.
#[derive(Debug, Clone)]
struct GeneratedCteSpec {
    name: &'static str,
    columns: &'static [&'static str],
    cte: String,
    body: String,
    expected: Vec<i32>,
}

const GENERATED_CTE_NAMES: &[&str] = &["a", "b", "seed"];
const GENERATED_COLUMN_OPTIONS: &[&[&str]] = &[&["x"], &["y"], &["a", "b"]];

fn generated_spec_strategy() -> impl Strategy<Value = GeneratedCteSpec> {
    (
        prop::sample::select(GENERATED_CTE_NAMES),
        prop::sample::select(GENERATED_COLUMN_OPTIONS),
        1_i32..10_000_i32,
        1_i32..10_000_i32,
        any::<bool>(),
    )
        .prop_map(|(name, columns, first, second, use_expression)| {
            let (cte, body, expected) = match columns {
                ["x"] => (
                    format!("SELECT {first}"),
                    format!("SELECT x FROM {name}"),
                    vec![first],
                ),
                ["y"] => (
                    format!("SELECT {first} + 7"),
                    format!("SELECT y * 3 FROM {name}"),
                    vec![(first + 7) * 3],
                ),
                _ => {
                    let (left, right) = if use_expression {
                        (first, second + 1)
                    } else {
                        (second, first)
                    };
                    (
                        format!("SELECT {left} AS a, {right} AS b"),
                        format!("SELECT a * 10 + b FROM {name}"),
                        vec![(left * 10) + right],
                    )
                }
            };
            GeneratedCteSpec {
                name,
                columns,
                cte,
                body,
                expected,
            }
        })
}

fn load_generated_cte(
    conn: &mut SqliteConnection,
    spec: &GeneratedCteSpec,
) -> TestResult<Vec<i32>> {
    let rows = conn
        .with_cte(
            spec.name,
            spec.columns,
            CteParts::new(sql::<Integer>(&spec.cte), sql::<Integer>(&spec.body)),
        )
        .load(conn)?;
    Ok(rows)
}

fn check_generated_sequence(
    conn: &mut SqliteConnection,
    specs: &[GeneratedCteSpec],
) -> TestResult<()> {
    for (index, spec) in specs.iter().enumerate() {
        let shared_rows = load_generated_cte(conn, spec)?;
        let mut fresh = SqliteConnection::establish(":memory:")?;
        let fresh_rows = load_generated_cte(&mut fresh, spec)?;
        ensure_equal("generated shared rows", &shared_rows, &spec.expected)?;
        ensure_equal("generated fresh-connection rows", &shared_rows, &fresh_rows)
            .map_err(|error| format!("sequence step {index}: {error}"))?;
    }
    Ok(())
}

fn statement_cache_config() -> ProptestConfig {
    ProptestConfig {
        cases: 32,
        rng_seed: RngSeed::Fixed(0x905),
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

/// Generated sequences of differently named, shaped and worded CTE queries
/// must each return their own rows on one SQLite connection.
///
/// The fresh-connection comparison covers queries whose SQL text collides
/// even when their runtime identifiers or fragment text differ.
#[test]
fn with_cte_sequences_keep_per_query_rows() -> TestResult<()> {
    let initial = SqliteConnection::establish(":memory:")?;
    let conn_cell = std::cell::Cell::new(Some(initial));
    let sequence = prop::collection::vec(generated_spec_strategy(), 1..=8);
    proptest!(statement_cache_config(), |(specs in sequence)| {
        let Some(mut conn) = conn_cell.take() else {
            return Err(TestCaseError::fail("statement cache test connection missing"));
        };
        let outcome = check_generated_sequence(&mut conn, &specs);
        conn_cell.set(Some(conn));
        if let Err(error) = outcome {
            return Err(TestCaseError::fail(error.to_string()));
        }
    });
    Ok(())
}

fn load_generated_typed_cte(
    conn: &mut SqliteConnection,
    name: &'static str,
    columns: &'static [&'static str],
) -> TestResult<Vec<(i32, Option<i32>)>> {
    let rows = conn
        .with_cte(
            name,
            columns,
            CteParts::new(
                news_bundles::table.select((news_bundles::id, news_bundles::parent_bundle_id)),
                news_categories::table.select((news_categories::id, news_categories::bundle_id)),
            ),
        )
        .load(conn)?;
    Ok(rows)
}

/// Generated sequences of static-ID typed CTEs with differing runtime column
/// lists must each return the projection selected by their own column list.
#[test]
fn typed_with_cte_sequences_keep_per_query_projections() -> TestResult<()> {
    const COLUMN_OPTIONS: &[&[&str]] = &[&["id", "bundle_id"], &["bundle_id", "id"]];

    let mut initial = SqliteConnection::establish(":memory:")?;
    initial.batch_execute(
        "CREATE TABLE news_bundles (id INTEGER PRIMARY KEY, parent_bundle_id INTEGER);
         CREATE TABLE news_categories (id INTEGER, bundle_id INTEGER);
         INSERT INTO news_bundles (id, parent_bundle_id) VALUES (1, 30);",
    )?;
    let conn_cell = std::cell::Cell::new(Some(initial));
    let sequence = prop::collection::vec(prop::sample::select(COLUMN_OPTIONS), 1..=8);
    proptest!(statement_cache_config(), |(steps in sequence)| {
        let Some(mut conn) = conn_cell.take() else {
            return Err(TestCaseError::fail("typed statement cache test connection missing"));
        };
        for columns in steps {
            let rows = load_generated_typed_cte(&mut conn, "news_categories", columns);
            let expected = if columns == ["id", "bundle_id"] {
                vec![(1, Some(30))]
            } else {
                vec![(30, Some(1))]
            };
            let outcome = rows.map_err(|error| error.to_string()).and_then(|returned| {
                ensure_equal("typed column list rows", &returned, &expected)
                    .map_err(|error| error.to_string())
            });
            if let Err(message) = outcome {
                conn_cell.set(Some(conn));
                return Err(TestCaseError::fail(message));
            }
        }
        conn_cell.set(Some(conn));
    });
    Ok(())
}
