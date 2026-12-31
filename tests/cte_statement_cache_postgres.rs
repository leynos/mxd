//! Focused `PostgreSQL` regression tests for the `diesel-cte-ext` beta query
//! identity fix.
//!
//! MXD's production code uses only recursive `WithRecursive` CTEs through the
//! path helpers. It does not call the non-recursive `WithCte` builder, so the
//! upstream prepared-statement identity correction is exercised here by a
//! minimal consumer on one embedded `PostgreSQL` connection. The runtime
//! column list is the only difference between the typed queries.

#![cfg(feature = "postgres")]

use std::error::Error as StdError;

use diesel::{Connection, QueryDsl, RunQueryDsl, connection::SimpleConnection, pg::PgConnection};
use diesel_cte_ext::{CteParts, RecursiveCTEExt};
use mxd::schema::{news_bundles, news_categories};
use test_util::PostgresTestDb;

type TestResult<T> = Result<T, Box<dyn StdError>>;

type ProjectedRows = Vec<(i32, Option<i32>)>;

type ProjectionCase = (&'static [&'static str], &'static [(i32, Option<i32>)]);

const FORWARD_COLUMNS: &[&str] = &["id", "bundle_id"];
const SWAPPED_COLUMNS: &[&str] = &["bundle_id", "id"];
const FORWARD_ROWS: &[(i32, Option<i32>)] = &[(1, Some(30))];
const SWAPPED_ROWS: &[(i32, Option<i32>)] = &[(30, Some(1))];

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

/// Typed fragments are cacheable and have static query IDs, so only the CTE's
/// runtime column list distinguishes these queries. Before beta1, the second
/// query reused the first prepared statement and returned `(1, Some(30))`.
fn load_typed_cte(
    conn: &mut PgConnection,
    name: &'static str,
    columns: &'static [&'static str],
) -> TestResult<ProjectedRows> {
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

/// Create a seeded test database and keep its guard alive with the connection.
///
/// The guard drops the test database, so callers must retain it for as long as
/// the connection is used. The tuple places the connection first so it drops
/// before the guard tears the database down.
fn seeded_connection() -> TestResult<(PgConnection, PostgresTestDb)> {
    let db = PostgresTestDb::new_from_template()?;
    let mut conn = PgConnection::establish(db.url.as_ref())?;
    conn.batch_execute(
        "CREATE TABLE news_bundles (id integer PRIMARY KEY, parent_bundle_id integer);
         CREATE TABLE news_categories (id integer, bundle_id integer);
         INSERT INTO news_bundles (id, parent_bundle_id) VALUES (1, 30);",
    )?;
    Ok((conn, db))
}

#[test]
fn typed_with_cte_queries_honour_their_runtime_column_lists_postgres() -> TestResult<()> {
    let (mut conn, _db) = seeded_connection()?;

    // With `id` first, the CTE binds bundle id -> id and parent id -> bundle_id.
    ensure_equal(
        "news_categories (id, bundle_id)",
        &load_typed_cte(&mut conn, "news_categories", FORWARD_COLUMNS)?,
        FORWARD_ROWS,
    )?;
    // Swapping the runtime column list swaps the projected values: (30, Some(1)).
    ensure_equal(
        "news_categories (bundle_id, id)",
        &load_typed_cte(&mut conn, "news_categories", SWAPPED_COLUMNS)?,
        SWAPPED_ROWS,
    )?;
    // The first query must still keep its own identity after the second run.
    ensure_equal(
        "news_categories (id, bundle_id) repeated",
        &load_typed_cte(&mut conn, "news_categories", FORWARD_COLUMNS)?,
        FORWARD_ROWS,
    )?;
    Ok(())
}

#[test]
fn typed_with_cte_sequence_keeps_per_query_projections_postgres() -> TestResult<()> {
    let (mut conn, _db) = seeded_connection()?;
    let cases: [ProjectionCase; 4] = [
        (FORWARD_COLUMNS, FORWARD_ROWS),
        (SWAPPED_COLUMNS, SWAPPED_ROWS),
        (FORWARD_COLUMNS, FORWARD_ROWS),
        (SWAPPED_COLUMNS, SWAPPED_ROWS),
    ];
    for (columns, expected) in cases {
        ensure_equal(
            "typed column list rows",
            &load_typed_cte(&mut conn, "news_categories", columns)?,
            expected,
        )?;
    }
    Ok(())
}
