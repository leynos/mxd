# diesel-cte-ext (`diesel_cte_ext`) Design

diesel_cte_ext provides small helpers for building Common Table Expressions
(CTEs) with Diesel. The crate exposes builders for both recursive and
non-recursive CTE blocks. A connection extension trait makes those builders
available on synchronous and asynchronous connections. As of 11 November 2025
MXD no longer vendors its own copy; the repository depends on the published
prerelease `diesel-cte-ext` v0.4.0-beta1, so the upstream project carries the
code and tests while MXD simply integrates it and qualifies the beta as a
downstream consumer.

## Architecture

```mermaid
classDiagram
    class WithCte {
        +ctename: &'static str
        +columns: Columns<Cols>
        +cte: Cte
        +body: Body
        +_marker: PhantomData<DB>
    }
    WithCte <|.. QueryId : non-static () for cache identity
    WithCte <|.. Query
    WithCte <|.. QueryFragment : unsafe_to_cache_prepared
    WithCte <|.. RunQueryDslSupport
    WithCte <|.. RunQueryDsl : via Diesel 2.4 blanket impl

    class RecursiveCTEExt {
        <<trait>>
        +with_recursive(...): ...
        +with_cte(...): WithCte
    }
    RecursiveCTEExt <|.. SqliteConnection
    RecursiveCTEExt <|.. AsyncConnection

    class builders {
        +with_recursive(...)
        +with_cte(...): WithCte
    }

    class Columns {
        <<generic>>
    }

    class SqliteConnection
    class AsyncConnection

    WithCte o-- Columns
    RecursiveCTEExt ..> WithCte : returns
    builders ..> WithCte : returns
    RecursiveCTEExt ..> builders : uses
    SqliteConnection ..|> RecursiveCTEExt
    AsyncConnection ..|> RecursiveCTEExt
```

The `WithCte` type stores the CTE name, columns, and query fragments for the
common table expression. The builders produce a `WithCte` instance that can be
executed using Diesel 2.4's `RunQueryDsl` blanket implementation through
`RunQueryDslSupport`.

## Prepared-statement identity

Version 0.4.0-beta1 corrects the prepared-statement identity of `WithCte`.
Earlier releases implemented `QueryId` as a static type identity, while the
rendered CTE name and runtime column list can change between executions. On
SQLite, two typed queries with the same Rust type but different runtime column
lists could therefore reuse the first prepared statement and return the wrong
columns. The beta sets `WithCte::QueryId = ()`, makes `HAS_STATIC_QUERY_ID`
false, and calls `unsafe_to_cache_prepared()` in `walk_ast`, so Diesel does not
reuse a prepared statement across these runtime CTE variants. `WithRecursive`
is also non-static; where its fragments permit caching, Diesel keys the
prepared statement by SQL text and bind types.

MXD's production code uses `WithRecursive` through the path helpers and does
not call `WithCte`; `tests/cte_statement_cache.rs` (SQLite) and
`tests/cte_statement_cache_postgres.rs` (embedded PostgreSQL) are minimal
consumer regressions for the upstream `WithCte` correction and are marked
accordingly.

## Feature flags

The dependency is declared in the root `Cargo.toml` under
`[workspace.dependencies]` with `version = "=0.4.0-beta1"`,
`default-features = false`, and `features = ["async"]`. The exact requirement
selects the beta rather than stable `0.4`.

- `async` is explicit. In beta1 only `async` activates `diesel-async`, pulling
  `diesel-async/tokio` and `diesel-async/async-connection-wrapper`; backend
  features no longer activate the async backend features implicitly.
- Backend-specific features (`sqlite`, `postgres`) are independent in beta1.
  The main crate’s `sqlite` and `postgres` features forward
  `diesel-cte-ext/{backend}` together with `diesel-cte-ext/async`, preserving
  feature isolation.
- `diesel` is `2.4`, `diesel-async` is `0.10`, and `diesel_migrations` is
  `2.4`, matching the beta’s MSRV and `RunQueryDslSupport` trait.

This consolidation prevents silent divergences between crates and documents how
`diesel-cte-ext` should be configured at the manifest level.
