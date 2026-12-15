# 0003 · Typed SQL from project queries

**Status: Draft** · 14 December 2026

[Proposal index](../README.md) · [Depends on 0002](../0002-checked-literals/README.md) · [Analyzer and runtime design](architecture.md) · [Experiment and evidence](experiment.md)

## Starting point

Keep SQL in `.sql` files. Analyze each selected statement against a specific version of the project’s database. Contribute a named Tero function and the types it needs to the owning module. The programmer maintains the query and migrations. The reusable package contains no application tables.

**Pilot:** PostgreSQL, [native Rust analysis with `reylo-engine`](architecture.md#native-rust-provider), one database per mapping, one statement per selected file, named value parameters and explicit projections. Start with reads. Compare against a conventional Tero source generator before changing the compiler.

A [first experiment](experiment.md) confirmed that the existing Tero checker can reject a caller after a schema-only change. It used an in-memory adapter and a stand-in effect. A real `@tero/sql` module and driver are still design work.

## The developer experience

A project has migrations and an existing Tero module with explicitly selected query files. No schema or query-specific types live in the reusable package.

```text
migrations/
  001_invoices.sql
  002_optional_email.sql
store/
  mod.tero
  invoices.tero
  find_invoice.sql
  overdue.sql
```

The first migration creates this PostgreSQL table:

```sql
create table invoices (
  id bigint primary key,
  email text not null,
  due_date date not null,
  paid boolean not null
);
```

`store/find_invoice.sql`:

```sql
select id, email, due_date
from invoices
where id = :id
```

`store/overdue.sql`:

```sql
select id, due_date
from invoices
where paid = false and due_date < :today
```

The [experiment](experiment.md) confirms that a lookup on the primary key has at most one row. Assume the driver can decode the chosen values. A tool can show this **proposed virtual interface** for `store`. These are signatures shown by the editor, not valid standalone Tero declarations without bodies.

```tero
type FindInvoiceRow = {
  id: Int,
  email: String,
  due_date: Date,
};

type OverdueRow = {
  id: Int,
  due_date: Date,
};

needs Sql
fails SqlFailure
fn find_invoice(id: Int) -> Option<FindInvoiceRow>;

needs Sql
fails SqlFailure
fn overdue(today: Date) -> Array<OverdueRow>;
```

A consumer in a sibling module writes ordinary Tero against the proposed `Sql` host contract:

```tero
from "@tero/sql" import { Sql, SqlFailure };
from "store" import { find_invoice };

needs Sql
fails SqlFailure
fn contact(id: Int) -> Option<String> {
  let invoice = try find_invoice(id);
  return match invoice {
    Option.Some { value } => Option.Some { value: value.email },
    Option.None => Option.None,
  };
}
```

There is no `from "store/find_invoice.sql"`: `[modules.file.not_in_path]` makes the folder the import unit. `store` is already a module under `[modules.module.folder]`. The proposed extension contributes named declarations to it under `[modules.import.by_name]`. A SQL-only directory becoming a Tero module is a separate choice we do not need for the pilot.

A query’s module and declared query name determine the nominal identities of its public types. Different queries with identical columns still produce distinct types under `[types.nominal]`. A schema change updates the declaration’s shape and invalidates dependents; the schema hash is not part of the name. Reject collisions with existing Tero declarations and require explicit column aliases when names are duplicate or invalid in Tero. For multiple parameters prefer a named input record to prevent same-typed positional swaps. The pilot can use a single scalar for one parameter; compare always using a record before standardizing that convention.

## The test that decides whether this works

Apply `002_optional_email.sql` without changing the package, SQL query or Tero caller:

```sql
alter table invoices alter column email drop not null;
```

| Before | After |
|---|---|
| `FindInvoiceRow.email: String` | `FindInvoiceRow.email: Option<String>` |
| `contact` returns a single optional string | Its `Some` arm now attempts to wrap an optional string a second time |
| `OverdueRow` has no email field | Its public shape is unchanged |

The diagnostic belongs at `value.email` in `contact`. Show the expected `String`, the actual `Option<String>` and the query projection that supplied it. Link to the migration only if the tooling has provenance for that fact.

The programmer decides whether missing email and missing invoice mean the same thing. If they do, the corrected arm is `Option.Some { value } => value.email,`. If they do not, return a domain variant distinguishing the cases. The mapper must not silently flatten them.

Other edits exercise different paths:

- Rename `email` without updating the query: report an unknown column in `find_invoice.sql`. Suppress errors that merely follow from a missing interface.
- Change `email` to `email as recipient` in the projection: SQL checks, but callers using `.email` fail. No database migration is required.
- Drop the key that proved uniqueness: widen the result to many unless another proof applies. Never pick the first row silently.
- Replace the projection with `count(*)` without grouping: if exactly one row is proved, return a single nominal row. A nullable aggregate field is independent of row count.
- Add an unrelated table: conservative reanalysis is fine. Recheck downstream callers only when their imported interface or relevant diagnostics change. Refresh executable plans even if the interface stays identical.

## First API to evaluate

| Input | Proposed interface |
|---|---|
| No parameters | A zero-argument function |
| One parameter | A named scalar parameter with its checked Tero type |
| Several parameters | A nominal `QueryNameParams` record. Reusing a named parameter does not add a second field. |
| Row projection | A nominal `QueryNameRow` record. Reject duplicate output labels or require explicit aliases. |
| Nullable field | `Option<T>` on that field, independently of row count |
| Exactly one / at most one / many rows | `Row` / `Option<Row>` / `Array<Row>` using the actual query’s row type |
| No row projection | Outside the first pilot. Decide a command result from the driver contract. |

The pilot treats a single parameter as a scalar to match the example. A second parameter changes the public calling convention. Compare an always-record version before adopting this rule.

For the first profile, map a file’s snake-case stem to its function and derive the row and parameter names mechanically. The project can reject a collision or choose a different contribution name. The same paths and settings must produce the same names. No hidden conversion from a boundary row to a domain type.

## What would make this useful in Tero?

- [Invoice API](../../examples/2-invoice-api/store/sql_invoice_store.tero): replace positional values in the insert with named parameters. Inspect the inferred result of `returning id` before choosing a cardinality. Keep the domain’s `InvoiceId` validation explicit.
- [Invoice reminders](../../examples/6-invoice-reminders/adapters/sql_store.tero): bind `today` as a date. Keep decoding an individual malformed row distinct from the database becoming unavailable. The existing claim operation also depends on the affected-row count for `on conflict do nothing`.
- A developer can navigate from the function to the SQL, inspect the public interface and see the schema revision and failing expression. No driver-specific values appear in ordinary callers.

## Decisions still open

1. Should every nonempty input use a named record, or should one parameter stay a scalar?
2. How should a query opt into per-row failures? Compare one strict default with an explicit fallible row profile before rewriting reminders.
3. Which failures belong to the driver, binding and decoding? Define typed outcomes for unexpected nulls, invalid ranges and cardinality mismatches.
4. How should a module select a database and handler when a project has several? Test a single database before deciding on tags or connection scoping.
5. Can read and write commands share a capability? A statement spelled `select` can cause effects. Do not infer purity or authority solely from statement kind.

Transactions, streaming, dynamic SQL structure, additional dialects and inline literals require their own examples. This draft does not depend on a generic effect declaration or an arbitrary SQL runtime reflection API.

## Decision history

- **14 December 2026 · Draft opened.** Extract the SQL pilot from 0002 so its database, API and runtime choices can change independently of the general proposal.
- **14 December 2026 · Analyzer selected.** Use `reylo-engine` for SQL analysis. Tero owns the adapter, type mappings, diagnostics and runtime contract. The general extension proposal stays provider-independent.
