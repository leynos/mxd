//! Utilities for traversing news bundle paths.
//!
//! This module constructs SQL fragments used in recursive CTEs to walk the
//! hierarchical bundle and category structure stored in the database.
//! It also provides helpers for preparing path parameters and executing the
//! recursive queries via Diesel.
// Generate the recursive CTE step SQL used for traversing news bundle paths.
//
// The `$jt` argument specifies the join type (`"JOIN"` or `"LEFT JOIN"`) used
// when linking the current tree node to the `news_bundles` table. The resulting
// SQL selects the next bundle in the path by comparing the segment at
// `tree.idx` to the bundle name.
cfg_if::cfg_if! {
    if #[cfg(feature = "postgres")] {
        /// Follow a bundle edge using the one-based ordinality of the JSON segment.
        macro_rules! step_sql {
            ($jt:literal) => {
                concat!(
                    "SELECT tree.idx + 1 AS idx, b.id AS id\n",
                    "FROM tree\n",
                    "JOIN json_array_elements_text($1::json) WITH ORDINALITY seg(value, idx)\n",
                    "  ON seg.idx::int = tree.idx + 1\n",
                    $jt,
                    " news_bundles b ON b.name = seg.value AND\n  ((tree.id IS NULL AND \
                     b.parent_bundle_id IS NULL) OR b.parent_bundle_id = tree.id::int)"
                )
            };
        }

        /// Select the bundle at the exact requested depth.
        pub(crate) const BUNDLE_BODY_SQL: &str = "SELECT id FROM tree WHERE idx = $2";
        /// Match the terminal category with null-safe comparison for a root bundle.
        pub(crate) const CATEGORY_BODY_SQL: &str = concat!(
            "SELECT c.id AS id \n",
            "FROM news_categories c \n",
            "WHERE c.name = $2 AND c.bundle_id IS NOT DISTINCT FROM (SELECT id FROM tree WHERE idx = $3)"
        );
    } else {
        /// Build one recursive SQL step for resolving a news path.
        macro_rules! step_sql {
            ($jt:literal) => {
                concat!(
                    "SELECT tree.idx + 1 AS idx, b.id AS id\n",
                    "FROM tree\n",
                    "JOIN json_each(?) seg ON seg.key = tree.idx\n",
                    $jt,
                    " news_bundles b ON b.name = seg.value AND\n  ((tree.id IS NULL AND \
                     b.parent_bundle_id IS NULL) OR b.parent_bundle_id = tree.id)"
                )
            };
        }

        /// Select the bundle row matching the current path segment.
        pub(crate) const BUNDLE_BODY_SQL: &str = "SELECT id FROM tree WHERE idx = ?";
        /// Select a category row matching the current path segment.
        pub(crate) const CATEGORY_BODY_SQL: &str = concat!(
            "SELECT c.id AS id \n",
            "FROM news_categories c \n",
            "WHERE c.name = ? AND c.bundle_id IS (SELECT id FROM tree WHERE idx = ?)"
        );
    }
}

/// Seed recursive path traversal at the root segment.
pub(crate) const CTE_SEED_SQL: &str = "SELECT 0 AS idx, CAST(NULL AS INTEGER) AS id";
/// Join the next bundle segment during recursive traversal.
pub(crate) const BUNDLE_STEP_SQL: &str = step_sql!("JOIN");
/// Join the next category segment during recursive traversal.
pub(crate) const CATEGORY_STEP_SQL: &str = step_sql!("LEFT JOIN");

/// Validate and split a path into its JSON-encoded segments.
pub(crate) fn prepare_path(path: &str) -> Result<Option<(String, usize)>, serde_json::Error> {
    let trimmed = path.trim_matches('/');
    if trimmed.is_empty() {
        return Ok(None);
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    let len = parts.len();
    let json = serde_json::to_string(&parts)?;
    Ok(Some((json, len)))
}

use diesel::{query_builder::QueryFragment, sql_query};
use diesel_cte_ext::{
    RecursiveCTEExt,
    RecursiveParts,
    builders,
    cte::{RecursiveBackend, WithRecursive},
};

/// Construct a recursive CTE for traversing bundle paths.
///
/// The connection type `C` is only used for backend inference; a concrete
/// connection value is unnecessary. The step and body parameters are generic
/// because their query types change once bindings are applied.
pub(crate) fn build_path_cte<C, Step, Body>(
    step: Step,
    body: Body,
) -> WithRecursive<C::Backend, (), diesel::query_builder::SqlQuery, Step, Body>
where
    C: RecursiveCTEExt,
    C::Backend: RecursiveBackend + diesel::backend::DieselReserveSpecialization,
    Step: QueryFragment<C::Backend>,
    Body: QueryFragment<C::Backend>,
{
    let seed = sql_query(CTE_SEED_SQL);
    builders::with_recursive::<C::Backend, (), _, _, _, _>(
        "tree",
        &["idx", "id"],
        RecursiveParts::new(seed, step, body),
    )
}

/// Convenience wrapper that infers the connection type from `conn`.
pub fn build_path_cte_with_conn<C, Step, Body>(
    conn: &mut C,
    step: Step,
    body: Body,
) -> WithRecursive<C::Backend, (), diesel::query_builder::SqlQuery, Step, Body>
where
    C: RecursiveCTEExt,
    C::Backend: RecursiveBackend + diesel::backend::DieselReserveSpecialization,
    Step: QueryFragment<C::Backend>,
    Body: QueryFragment<C::Backend>,
{
    let _ = conn; // type inference only
    build_path_cte::<C, Step, Body>(step, body)
}

#[cfg(test)]
mod tests {
    //! Tests for this module.
    use diesel::debug_query;
    use rstest::{fixture, rstest};

    use super::*;

    const STEP_SQL: &str = "SELECT tree.idx + 1 AS idx, tree.id AS id FROM tree";
    const BODY_SQL: &str = "SELECT id FROM tree";

    fn expected_step_sql(join_type: &str) -> String {
        if cfg!(feature = "postgres") {
            let sql = r"SELECT tree.idx + 1 AS idx, b.id AS id
FROM tree
JOIN json_array_elements_text({source}::json) WITH ORDINALITY seg(value, idx)
  ON seg.idx::int = tree.idx + 1
{join_type} news_bundles b ON b.name = seg.value AND
  ((tree.id IS NULL AND b.parent_bundle_id IS NULL) OR b.parent_bundle_id = tree.id::int)";
            sql.replace("{source}", "$1")
                .replace("{join_type}", join_type)
        } else {
            let sql = r"SELECT tree.idx + 1 AS idx, b.id AS id
FROM tree
JOIN json_each({source}) seg ON seg.key = tree.idx
{join_type} news_bundles b ON b.name = seg.value AND
  ((tree.id IS NULL AND b.parent_bundle_id IS NULL) OR b.parent_bundle_id = tree.id)";
            sql.replace("{source}", "?")
                .replace("{join_type}", join_type)
        }
    }

    #[fixture]
    fn expected_bundle_step_sql() -> String {
        let sql = expected_step_sql("JOIN");
        debug_assert_ne!(sql, "", "path lookup requires a non-empty query");
        sql
    }

    #[fixture]
    fn expected_category_step_sql() -> String {
        let sql = expected_step_sql("LEFT JOIN");
        debug_assert_ne!(sql, "", "path lookup requires a non-empty query");
        sql
    }

    #[rstest]
    fn bundle_step_sql_matches_expected(expected_bundle_step_sql: String) {
        assert_eq!(
            BUNDLE_STEP_SQL, expected_bundle_step_sql,
            "bundle step sql matches expected: BUNDLE_STEP_SQL"
        );
    }

    #[rstest]
    fn category_step_sql_matches_expected(expected_category_step_sql: String) {
        assert_eq!(
            CATEGORY_STEP_SQL, expected_category_step_sql,
            "category step sql matches expected: CATEGORY_STEP_SQL"
        );
    }

    #[test]
    fn bundle_body_sql_matches_expected() {
        let expected = if cfg!(feature = "postgres") {
            "SELECT id FROM tree WHERE idx = $2"
        } else {
            "SELECT id FROM tree WHERE idx = ?"
        };
        assert_eq!(
            BUNDLE_BODY_SQL, expected,
            "bundle body sql matches expected: BUNDLE_BODY_SQL"
        );
    }

    #[test]
    fn category_body_sql_matches_expected() {
        let expected = if cfg!(feature = "postgres") {
            "SELECT c.id AS id \nFROM news_categories c \nWHERE c.name = $2 AND c.bundle_id IS NOT \
             DISTINCT FROM (SELECT id FROM tree WHERE idx = $3)"
        } else {
            "SELECT c.id AS id \nFROM news_categories c \nWHERE c.name = ? AND c.bundle_id IS \
             (SELECT id FROM tree WHERE idx = ?)"
        };
        assert_eq!(
            CATEGORY_BODY_SQL, expected,
            "category body sql matches expected: CATEGORY_BODY_SQL"
        );
    }

    fn normalize_sql(sql: &str) -> String {
        sql.replace("-- binds: []", "")
            .replace('`', "\"")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn expected_recursive_sql(quote: char) -> String {
        format!(
            "WITH RECURSIVE {quote}tree{quote} ({quote}idx{quote}, {quote}id{quote}) AS (SELECT 0 \
             AS idx, CAST(NULL AS INTEGER) AS id UNION ALL SELECT tree.idx + 1 AS idx, tree.id AS \
             id FROM tree) SELECT id FROM tree"
        )
    }

    #[cfg(feature = "sqlite")]
    #[derive(Default)]
    struct DummySqliteConn;

    #[cfg(feature = "sqlite")]
    impl RecursiveCTEExt for DummySqliteConn {
        type Backend = diesel::sqlite::Sqlite;
    }

    #[cfg(feature = "postgres")]
    #[derive(Default)]
    struct DummyPgConn;

    #[cfg(feature = "postgres")]
    impl RecursiveCTEExt for DummyPgConn {
        type Backend = diesel::pg::Pg;
    }

    // Emit a module of backend-specific tests for the recursive CTE builders.
    //
    // Each backend gets its own module, so the two tests keep fixed names and
    // the backend under test appears in the module path instead of in the
    // function name. That avoids identifier concatenation entirely, which is
    // what the previously used `paste` crate provided.
    macro_rules! backend_tests {
        ($feature:literal, $name:ident, $backend_ty:ty, $conn_ty:ty, $quote:expr) => {
            #[cfg(feature = $feature)]
            mod $name {
                //! Tests that the recursive CTE path builders behave correctly
                //! for this backend.
                use super::*;

                #[test]
                fn build_path_cte_uses_recursive_builder() {
                    use $backend_ty as Backend;

                    let query =
                        build_path_cte::<$conn_ty, _, _>(sql_query(STEP_SQL), sql_query(BODY_SQL));
                    let sql = debug_query::<Backend, _>(&query).to_string();
                    assert_eq!(normalize_sql(&sql), expected_recursive_sql($quote));
                }

                #[test]
                fn build_path_cte_with_conn_matches_builder() {
                    use $backend_ty as Backend;

                    let mut conn = <$conn_ty>::default();
                    let inferred = build_path_cte_with_conn(
                        &mut conn,
                        sql_query(STEP_SQL),
                        sql_query(BODY_SQL),
                    );
                    let direct =
                        build_path_cte::<$conn_ty, _, _>(sql_query(STEP_SQL), sql_query(BODY_SQL));
                    let inferred_sql = debug_query::<Backend, _>(&inferred).to_string();
                    let direct_sql = debug_query::<Backend, _>(&direct).to_string();
                    assert_eq!(normalize_sql(&inferred_sql), normalize_sql(&direct_sql));
                }
            }
        };
    }

    backend_tests!(
        "sqlite",
        sqlite,
        diesel::sqlite::Sqlite,
        DummySqliteConn,
        '"'
    );
    backend_tests!("postgres", postgres, diesel::pg::Pg, DummyPgConn, '"');

    #[test]
    fn prepare_path_empty() {
        assert!(
            prepare_path("").expect("empty path should parse").is_none(),
            "prepare path empty"
        );
        assert!(
            prepare_path("/")
                .expect("slash-only path should parse")
                .is_none(),
            "prepare path empty"
        );
    }

    #[test]
    fn prepare_path_single_segment() {
        let (json, len) = prepare_path("foo")
            .expect("single segment should parse")
            .expect("single segment should exist");
        assert_eq!(json, "[\"foo\"]", "prepare path single segment: json");
        assert_eq!(len, 1, "prepare path single segment: len");
    }

    #[test]
    fn prepare_path_trailing_slash() {
        let (json, len) = prepare_path("foo/")
            .expect("trailing slash path should parse")
            .expect("trailing slash path should exist");
        assert_eq!(json, "[\"foo\"]", "prepare path trailing slash: json");
        assert_eq!(len, 1, "prepare path trailing slash: len");
    }
}
