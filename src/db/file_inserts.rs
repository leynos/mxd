//! Backend-specific insert expressions used only by the file repository.

/// Insert a row or select the identifier of its existing equivalent.
macro_rules! insert_or_get_id {
    (
        conn =
        $conn:expr,table =
        $table:expr,values =
        $values:expr,conflict_col =
        $conflict_col:expr,conflict_val =
        $conflict_val:expr,id_col =
        $id_col:expr $(,)?
    ) => {{
        diesel::insert_into($table)
            .values($values)
            .on_conflict($conflict_col)
            .do_nothing()
            .execute($conn)
            .await?;

        $table
            .filter($conflict_col.eq($conflict_val))
            .select($id_col)
            .first($conn)
            .await
    }};
}
/// Insert a row and return its generated identifier across backends.
macro_rules! insert_returning_id {
    (conn = $conn:expr,table = $table:expr,values = $values:expr,id_col = $id_col:expr $(,)?) => {{
        cfg_if! {
            if #[cfg(any(
                feature = "postgres",
                feature = "returning_clauses_for_sqlite_3_35"
            ))] {
                diesel::insert_into($table)
                    .values($values)
                    .returning($id_col)
                    .get_result($conn)
                    .await
            } else if #[cfg(all(
                feature = "sqlite",
                not(feature = "returning_clauses_for_sqlite_3_35")
            ))] {
                diesel::insert_into($table)
                    .values($values)
                    .execute($conn)
                    .await?;
                fetch_last_insert_rowid($conn).await
            } else {
                compile_error!(
                    "Either 'sqlite' or 'postgres' feature must be enabled"
                );
            }
        }
    }};
}

pub(super) use insert_or_get_id;
pub(super) use insert_returning_id;
