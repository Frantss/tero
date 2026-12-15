# SQL analysis and execution

[0003 · Typed SQL](README.md) · [Project mapping contract](../0002-checked-literals/architecture.md) · [Experiment](experiment.md)

## What Reylo actually does

Reylo lets an application import a `.sql` file as a typed TypeScript module. The user maintains SQL. TypeScript sees a virtual interface specific to that query. At runtime a loader or bundler integration supplies an executable query for the chosen database driver. There are no generated TypeScript source files for the user to maintain.

The separation matters more than the import spelling:

| Layer | Reylo behaviour | Tero experiment |
|---|---|---|
| Analysis | Database-specific engines use a development database and SQL analysis to infer parameters, output columns, nullability and cardinality. | Reuse Reylo’s analysis first. Do not implement a SQL dialect inside Tero. |
| Compiler integration | A TypeScript content mapper supplies virtual types, diagnostics and source mappings. Its setup enables external code. | A separate tool supplies data. The compiler builds ordinary nominal declarations from a constrained format. |
| Invalidation | Analysis sessions account for the engine and the database schema fingerprint. The mapper includes analysis identity in its configuration identity. Cached analysis can be unverified offline. | Bind inputs and answers to a particular project schema revision. Distinguish fresh, pinned and unverified answers. |
| Execution | A runtime integration handles the actual SQL, parameter binding and result decoding. | The `Sql` capability runs the same prepared statement used for typing, through the installed handler. |

Reylo is **not** a purely declarative grammar plugin. It uses executable, database-aware tooling. Its declarative output is the useful boundary for Tero. `reylo analyze` already emits structured statement descriptions. Its current format is a preview, so pin an analyzer release or commit, validate its output and isolate it behind an adapter.

Sources inspected at [reylosql/reylo, b790601](https://github.com/reylosql/reylo/tree/b790601d3976dde004033f42b791a4ffdd8ab4b0): [TypeScript setup](https://github.com/reylosql/reylo/blob/b790601d3976dde004033f42b791a4ffdd8ab4b0/README.md), [mapper](https://github.com/reylosql/reylo/blob/b790601d3976dde004033f42b791a4ffdd8ab4b0/src/mapper-server.ts), [schema and cache identity](https://github.com/reylosql/reylo/blob/b790601d3976dde004033f42b791a4ffdd8ab4b0/src/analyze.ts), [statement description](https://github.com/reylosql/reylo/blob/b790601d3976dde004033f42b791a4ffdd8ab4b0/spec/index.ts), [CLI example](https://reylo.dev/docs/reylo-cli), [protocol](https://reylo.dev/docs/protocol).

## Architecture

```mermaid
flowchart LR
  M[Project migrations] --> D[Development or CI database]
  D --> A[Native Rust tool with reylo-engine]
  Q[Project SQL files] --> A
  A --> F[Statement descriptions and diagnostics]
  F --> V[Validated project input]
  Q --> V
  V --> T[Virtual nominal types and signatures]
  V --> P[Prepared SQL, bind order and codecs]
  T --> C[Tero type checker]
  P --> L[Fixed query wrapper lowering]
  C --> L
  L --> H[Sql handler at runtime]
```

**One analysis produces both a type and a runtime plan.** An interface alone can type-check a statement the backend cannot execute. A plan alone cannot update callers. Never combine the types of one revision with the SQL or binding order of another.

### Native Rust provider

Use [`reylo-engine` 0.12.0](https://docs.rs/crate/reylo-engine/0.12.0) in the native analysis tool. Pin the pilot to the version that produced the CLI fixtures. The [upstream workspace](https://github.com/reylosql/reylo/blob/v0.12.0/Cargo.toml) requires Rust 1.94.

```toml
reylo-engine = { version = "=0.12.0", default-features = false, features = ["postgres"] }
```

1. The tool opens the selected development database and calls [`reylo_engine::clients::tokio_postgres::analyze`](https://github.com/reylosql/reylo/blob/v0.12.0/engine/native/src/lib.rs) with a client, statement and `AnswerCache`. Reuse answers only within a verified database, resolution context and schema revision. Discard the cache on a revision change or when identity cannot be verified.
2. Normalize the engine result to Tero’s project input. Compare meanings rather than serialized names: the Rust example uses `maybeOne` where the CLI fixture reports `at_most_one`. Reject unknown cases. Preserve rewritten SQL, ordered bindings, column metadata, diagnostics and provenance together.
3. Publish the checked bundle to the build coordinator. Only the native tool links the engine. The compiler, browser and runtime consume Tero data or compiled plans. The application’s SQL driver remains a separate decision.

The `reylo` procedural macro targets Rust and SQLx. This integration uses the analysis crate directly. The CLI remains a reference for reproducing the captured results. Upgrades require replaying the migration fixtures and reviewing changes to both signatures and plans.

### The provider boundary

The initial experiment used `reylo analyze store/find_invoice.sql` as a reference for the native integration. The Tero-side adapter wraps it with project identity and provenance. Do not assume the statement JSON includes a database fingerprint, a schema snapshot or a complete source map.

| Supplied by Reylo where available | Added or checked by the Tero tool |
|---|---|
| Dialect and version, rewritten SQL, bind order, parameter types and nullability | Exact original source digest, selected project database, analyzer and adapter versions |
| Result columns, database types, nullability and row count category | Stable module and query names, codec profile, public interface digest and plan digest |
| Diagnostics with UTF-16 offsets in original SQL | Convert to Tero source spans, test Unicode, retain file provenance and attach the schema revision used |

For a first reproducible pilot, provision a fresh database from a pinned migration set and versioned database image. The build orchestrator can identify that input set. A migration digest alone does not identify an independently edited database. For live analysis obtain a reliable schema identity separately, or label the result unverified. Prevent publishing a mixed revision if the schema changes during analysis: use an isolated database or a consistent snapshot; discard answers from obsolete requests.

A full database dump is neither required nor sufficient to check a query. The server resolves operators, functions, casts and dialect details. Ship only the required query answers to the compiler. Connection settings stay with the analysis tool. The application selects its own runtime handler and database.

### Keep compilation deterministic

| Operation | Behaviour |
|---|---|
| Dev session | An explicitly enabled companion analyzes edits, observes migration completion and refreshes database identity. The editor publishes answers only for the current source and schema revision. |
| Offline check | Read a matching pinned bundle. A missing or stale query answer produces a diagnostic naming the input that changed. A pinned answer proves the selected revision only. |
| CI | Build a clean database, apply migrations, rerun analysis, compare public signatures and execute driver fixtures. Reject unverified or mixed bundles. |
| Browser | Use the same virtual project inputs. A changed query requires a new answer from an explicitly configured service or local fixture. No implied access to a development database. |
| Deployment | Verify compatibility with the deployed schema separately. Handle mismatched actual rows as typed failures. A compiled plan is not proof of production state. |

Keep the provider outside the compiler. A long-lived editor or build tool can call it automatically once configured. A direct compiler invocation consumes plain inputs and never launches package code. The bundle can live in a build cache; committing a portable offline bundle is a project policy. No generated `.tero` files are necessary for the integrated design.

The analysis cache key includes the original query bytes, dialect, schema identity, database resolution context such as search path, analyzer version and settings. The mapping key additionally includes the Tero mapping version and selected driver codecs. Cache parsed SQL, typed interface and executable plan separately. An SQL edit changing only `order by` should update executable behaviour even when no signature changes.

### What makes this valid Tero

The descriptor is data, never arbitrary Tero source or an instruction to call a package-supplied function. A compiler-owned adapter checks it, assigns names and produces the same declarations that ordinary Tero would require. A small, fixed wrapper plan for a query contains:

1. The typed input and a mapping from each SQL binding to its input field. Repeated parameters reuse that value.
2. A call to the installed `Sql` capability with prepared SQL and separate typed values. Parameters cannot become SQL syntax.
3. A checked decoder for each returned column, with labels, positions, nullability and supported representations.
4. The expected row count and its failure policy. Propagate failures through ordinary Tero failure routes.

A practical first prototype can emit an ordinary Tero adapter into a temporary virtual project and pass it through the existing front end. Use a fake low-level handler until the host contract exists. This proves the mapping without adding a general plugin ABI or requiring generic capability operations. For integration, prefer checked declaration and operation nodes carrying original SQL spans. Project the same information as a readable expansion for tools. No package may inject arbitrary declarations or bypass visibility.

`[types.infer.body]` requires complete signatures. Materialize declarations before resolving callers. `[capabilities.needs.complete]` and `[failures.try.marked]` still apply. The SQL effect and failure names above are proposed, not existing standard modules. A statement labelled `select` is not necessarily free of side effects. Keep the capability explicit regardless of its result.

### Type mapping must be conservative

| Evidence | Proposed surface | Boundary condition |
|---|---|---|
| Non-null, supported signed integer, text or date | `Int`, `String`, `Date` | Reject unsupported ranges or values explicitly. Do not infer brands by naming convention. |
| Nullable output | `Option<T>` | An outer join can make a column nullable even when its table declares it non-null. |
| Exactly one, at most one, many | `Row`, `Option<Row>`, `Array<Row>` | Enforce the count at runtime. Unknown multiplicity defaults to many. |
| No result rows | Command-specific result | Do not infer an affected-row count from the absence of a projection. |
| Unsupported numeric precision, custom codecs or ambiguous names | Diagnostic at the query or configuration | Never fall back to a dynamic type or manufacture an opaque value. |

Map a row into a plain boundary record before validation by the owning module (`[types.opaque.build]`). Preserve the existing reminders workflow’s ability to handle malformed records individually. Compare a strict decoder with an explicit row-by-row result mode. A single `SqlFailure` for the entire batch is not a drop-in replacement for that workflow.


## Lifecycle of one call

The application explicitly installs a handler. The wrapper binds values, waits through the capability and decodes the response. A fake handler must receive the same ordered bindings as the driver. Keep query identity available for diagnostics without requiring logging of values. Validate the actual response, including cardinality, even when compilation used a verified database.

A task waiting on a query follows [capabilities.call.waits] and [tasks.cancel.stop]. Distinguish cancellation of a caller from confirmation that the server stopped work. A lost response does not prove a write was rolled back. Before supporting writes, define how late replies are discarded, how connections return to the pool and when an ambiguous outcome can be retried.

Both the owner and each consumer must satisfy [modules.uses.list] for their own imports. The proposed standard module path is illustrative. See [the measured date mismatch](experiment.md) before assigning a lossless codec to a supported type.
