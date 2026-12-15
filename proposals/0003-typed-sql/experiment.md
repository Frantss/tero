# SQL experiment · 14 December 2026

[0003 · Typed SQL](README.md) · [Architecture](architecture.md)

**Result:** changing only the database schema was sufficient to break an unchanged Tero caller at the field it used. The trial tested the analysis and type-checking path. It did not execute the application’s SQL through Tero.

## Evidence

Reylo 0.12.0 analyzed the same two query files on a fresh PostgreSQL 16.16 database. Its original JSON lines are linked below. No credential or user data is needed to inspect them.

| Revision | `find_invoice.email` | Lookup cardinality | `overdue` |
|---|---|---|---|
| [Initial](fixtures/before.jsonl) | Required text | `at_most_one` | Many rows, unique `id` |
| [Email nullable](fixtures/after.jsonl) | Nullable text | `at_most_one` | Unchanged |
| [Primary key removed](fixtures/nokey.jsonl) | Nullable text | `many` | Many rows, uniqueness no longer reported |

The third revision also removes uniqueness evidence from `overdue`. Its Tero row shape and array result stay the same. An analysis change does not always imply a public API change.

The trial used the existing `tero_compiler.wasm` through `compiler/web/src/wire.ts` and `compileWith`. Artifact SHA-256: `2e24c624ea9ee2a59879949513755b81d8e37119fca41fef247f9529070767e8`. A temporary in-memory `store` module used the analyzer’s field types, nullability, input type and row count. It declared a query-specific `Sql.lookup` effect and a `find_invoice` wrapper. The caller imported `Sql`, `SqlFailure` and `find_invoice` from `store` instead of assuming an existing standard SQL module. The unrelated program entry point let the compiler check the consumer without requiring a running SQL handler.

| Caller and descriptor | Observed compiler result |
|---|---|
| Original caller, initial | Compiled |
| Same caller, nullable email | `app/contact.tero:7:51` · `[types.subtype.none]` · expected `String`, found `Option<String>` |
| Corrected arm returning `value.email`, nullable email | Compiled |
| Corrected caller, no primary key | `[types.subtype.none]` at the `Option.Some` pattern: expected `Array<FindInvoiceRow>`. Additional inference diagnostics followed. |

The compiler did not infer SQL itself. The adapter chose `String` versus `Option<String>` and `Option<FindInvoiceRow>` versus `Array<FindInvoiceRow>` from real descriptors. The existing checker enforced the consequences. The trial did not measure incremental builds or prove the adapter handles arbitrary query descriptions.

## Reproduce the analysis

Use a fresh disposable PostgreSQL 16.16 database selected by both `psql` and Reylo. Run from the [fixtures directory](fixtures/) with Reylo 0.12.0 on the path. The final two steps deliberately change that disposable schema.

```sh
psql -X -v ON_ERROR_STOP=1 -f schema.sql
reylo analyze find_invoice.sql overdue.sql
psql -X -v ON_ERROR_STOP=1 -f migration.sql
reylo analyze find_invoice.sql overdue.sql
psql -X -v ON_ERROR_STOP=1 -c 'alter table invoices drop constraint invoices_pkey'
reylo analyze find_invoice.sql overdue.sql
```

Compare the statement descriptors with the linked files. Full-scan warnings appeared on stderr for the unindexed filter and later for the lookup after removing its index. Keep warnings separate from statement errors and data. To repeat the type check, use the row and count mapping above and the `contact` body in the [example](README.md). A reusable harness is a next step.

## A real codec mismatch

Reylo described PostgreSQL `date` as allowing infinity and finite dates up to `+5874897-12-31`. Tero’s `[prelude.time.range]` ends at `+275760-09-13`. The two ranges also differ at the low end. A proposed `Date` mapping therefore needs checked binding and decoding. A date outside the intersection should produce a typed failure. Do not silently clamp it, map it to absence or turn it into a defect.

## Next checks

1. Run the [native Rust provider](architecture.md#native-rust-provider) against all three revisions. Compare normalized results with the CLI fixtures, including nullability, cardinality, bind order and stale-cache behaviour. Turn the temporary mapping into a repeatable fixture test for the checker. Include a query alias, repeated bind, a left join and an old answer arriving after the current one.
2. Decode real driver results. Exercise zero, one and unexpected additional rows, nulls, infinite dates and unsupported precision. Verify the actual SQL and binding order against the description.
3. Exercise both invoice adapters. Preserve individual row failures in reminders and compare a named parameter record against the scalar convention.
4. Measure analysis and type-checking time separately. Compare an ordinary source generator, an in-memory adapter and the cost of direct compiler integration.
