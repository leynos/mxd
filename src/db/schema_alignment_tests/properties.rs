//! Exercise independent generated news trees in one migration per backend.
//! A deterministic generator keeps the row IDs reproducible on both engines.

use std::collections::HashSet;

use anyhow::ensure;
use diesel::{
    result::{DatabaseErrorKind, Error},
    sql_query,
};
use diesel_async::RunQueryDsl;
use proptest::{
    collection::vec,
    strategy::{Strategy, ValueTree},
    test_runner::TestRunner,
};

use super::{CategoryBackfillRow, DbConnection, NameRow, TestResult, apply_migrations};

const CASES: i32 = 1024;

/// Generate distinct legacy names because the old schema enforces global uniqueness.
async fn seed_trees(conn: &mut DbConnection) -> TestResult<Vec<i32>> {
    let mut expected = Vec::new();
    let mut runner = TestRunner::deterministic();
    let trees = vec(vec(0..=4i32, 1..=3), 2..=4);
    for case in 1..=CASES {
        let bundles = trees
            .new_tree(&mut runner)
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .current();
        for (index, counts) in bundles.into_iter().enumerate() {
            let bundle = case * 10 + i32::try_from(index)?;
            sql_query(format!(
                "INSERT INTO news_bundles (id, name) VALUES ({bundle}, 'B{bundle}')"
            ))
            .execute(conn)
            .await?;
            for count in counts {
                let category = 10 + i32::try_from(expected.len())?;
                seed_category(conn, bundle, category, count).await?;
                expected.push(count);
            }
        }
    }
    Ok(expected)
}

async fn seed_category(
    conn: &mut DbConnection,
    bundle: i32,
    category: i32,
    count: i32,
) -> TestResult<()> {
    sql_query(format!(
        "INSERT INTO news_categories (id, bundle_id, name) VALUES ({category}, {bundle}, \
         'C{category}')"
    ))
    .execute(conn)
    .await?;
    for index in 0..count {
        let article = category * 10 + index;
        sql_query(format!(
            "INSERT INTO news_articles (id, category_id, title, posted_at) VALUES ({article}, \
             {category}, 'A', '2026-01-01 00:00:00')"
        ))
        .execute(conn)
        .await?;
    }
    Ok(())
}

async fn check_scope(conn: &mut DbConnection, case: i32) -> TestResult<()> {
    let first = case * 10;
    let second = first + 1;
    let id = 100_000 + case * 3;
    let other = id + 1;
    let duplicate = id + 2;
    sql_query(format!(
        "INSERT INTO news_categories (id, bundle_id, name) VALUES ({id}, {first}, 'N{case}'), \
         ({other}, {second}, 'N{case}')"
    ))
    .execute(conn)
    .await?;
    let result = sql_query(format!(
        "INSERT INTO news_categories (id, bundle_id, name) VALUES ({duplicate}, {first}, \
         'N{case}')"
    ))
    .execute(conn)
    .await;
    ensure!(
        matches!(
            result,
            Err(Error::DatabaseError(DatabaseErrorKind::UniqueViolation, _))
        ),
        "case {case} expected a same-bundle uniqueness error, got {result:?}"
    );
    Ok(())
}

/// Compare each migrated counter with the original generator input.
pub(super) async fn exercise_upgrades(conn: &mut DbConnection, url: &str) -> TestResult<()> {
    let expected = seed_trees(conn).await?;
    apply_migrations(conn, url, None).await?;
    let rows = sql_query(
        "SELECT guid, add_sn, delete_sn, created_at FROM news_categories WHERE id >= 10 ORDER BY \
         id",
    )
    .load::<CategoryBackfillRow>(conn)
    .await?;
    ensure!(
        rows.len() == expected.len(),
        "migration changed the category count"
    );
    for (index, (row, count)) in rows.iter().zip(expected).enumerate() {
        ensure!(
            row.add_sn == Some(count),
            "category offset {index} expected {count}, got {:?}",
            row.add_sn
        );
    }
    for case in 1..=CASES {
        check_scope(conn, case).await?;
    }
    let guids = sql_query(
        "SELECT guid AS name FROM news_bundles UNION ALL SELECT guid AS name FROM news_categories",
    )
    .load::<NameRow>(conn)
    .await?;
    let mut seen = HashSet::new();
    for row in guids {
        ensure!(
            !row.name.is_empty() && seen.insert(row.name),
            "missing or repeated generated GUID"
        );
    }
    Ok(())
}
