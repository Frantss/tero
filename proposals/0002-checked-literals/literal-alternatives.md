# Design history: checked literals for SQL and markup

[0002 · Project-aware extensions](README.md) · Earlier alternatives, 14 December 2026. The current proposal concerns module declarations.

[Proposal index](../README.md) · [Reference](../../spec/README.md)

## Decision under evaluation

How can a package turn domain-specific input into typed Tero values or declarations as a project evolves?

**Current recommendation:** try [project-aware query mapping with Reylo](project-mapping.md) first for SQL. The reusable analyzer understands the dialect. The application supplies its queries and schema revision. Keep [declarative literals](declarative.md) as a separate experiment for markup and other fixed-result forms.

The deciding test is whether a form prevents a real mistake that an ordinary Tero library cannot prevent as clearly. A shorter spelling alone is weak evidence. The examples below are competing designs, not valid programs under the current Reference. The proposed modules and types do not yet exist as a standard API.

## The problem in two existing programs

- [Invoice API](../../examples/2-invoice-api/store/sql_invoice_store.tero) binds four values separately from the insert text. Interchanging the customer ID and currency still produces two text parameters. The reader has to count placeholders to notice.
- [Invoice reminders](../../examples/6-invoice-reminders/adapters/sql_store.tero) converts a date to text, then reads column names and parses dates by hand. It deliberately returns a separate result for each row. A new interface must preserve that choice.
- [Reminder email](../../examples/6-invoice-reminders/reminders/invoice.tero) builds plain text today. An HTML alternative would need to distinguish trusted structure from customer text. It would not need a browser, components or a JavaScript target.

These examples identify gaps, not an approved SQL host contract. The programs even disagree on where `Sql` comes from. Decide the host API independently of literal syntax.

## Compare the same query

These two earlier alternatives isolate parameter binding. Neither derives a result type from the application schema. The [Reylo study](project-mapping.md) adds that requirement and shows how a migration alone changes a caller.

Both sketches assume the same proposed SQL library and host handler. `Statement` contains static SQL and a separate sequence of typed parameters. `Row` is a database row, not a Tero record inferred from SQL. Construction is pure. Only `Sql.query` can contact the database.

### A. Ordinary library

```tero
from "@tero/sql" import { Row, Sql, SqlFailure, SqlValue, Statement };

needs Sql
fails SqlFailure
fn overdue(today: Date) -> Array<Row> {
  let statement = Statement.new(
    "select id, email, due_date from invoices where paid = false and due_date < $1",
    [SqlValue.Day { value: today }],
  );
  return try Sql.query(statement);
}
```

The parameter stays typed. The host can check the count and reject a malformed statement at execution. With an ordinary `String` parameter, the constructor cannot tell whether the caller already interpolated user input into the SQL text. A stricter library could instead expose a query builder or generated functions for individual queries. Include those in the comparison.

### B. Compiler-defined SQL literal

```tero
from "@tero/sql" import { Row, Sql, SqlFailure };

needs Sql
fails SqlFailure
fn overdue(today: Date) -> Array<Row> {
  let statement = sql`
    select id, email, due_date
    from invoices
    where paid = false and due_date < {today}
  `;
  return try Sql.query(statement);
}
```

For a PostgreSQL experiment, the driver receives the same `$1` text and the same typed date as in A. A hole is a value binding. It is never rendered into the SQL text. No database is needed to compile. The statement can be returned, passed to a handler or inspected by a fake.

The example uses a prefix as a spelling to test. It does not reserve a name or establish a general rule that a function next to a backtick gets called. The prefix is part of a new literal production. The normal string rules remain unchanged.

### What the SQL compiler can actually prove

| Check | Evidence required |
|---|---|
| Every placeholder has a value, in order | Compiler owns all placeholders. Reject handwritten positional markers in this form. |
| Each hole occupies a value position | A parser for the selected SQL dialect. A text substitution or keyword scan is insufficient. |
| A date binds as a date | Defined mappings between Tero types and driver parameters. Reject unsupported types at the hole. |
| The table exists and `due_date` is a date | A versioned schema for the chosen database and a resolver. Syntax alone cannot prove this. |
| Returned columns fit a record | A projection and nullability contract, or runtime decoding with typed failures. |
| Production matches the schema | Deployment checks and runtime handling. Compilation cannot guarantee it. |

Start with a documented subset of one dialect. Test a single `SELECT`, then the examples’ `INSERT … RETURNING`, `ON CONFLICT` and `DELETE`. Reject unsupported syntax with a source location. Disallow holes in identifiers, quoted text, comments and keyword positions. Test dollar-quoted strings, casts, repeated values and literal braces. Decide how to spell raw braces before claiming support for JSON-heavy queries. Never silently fall back to string interpolation.

A value parameter cannot choose a table, sort direction or column name. For dynamic structure, select between complete statements with a Tero `match`. Evaluate a typed fragment builder separately if real queries need it.

**Do not require typed row inference to evaluate binding.** Compare the same row decoder in both versions first. Then measure whether schema-aware checking or generated Tero declarations justify their cost. A decoder must respect `[types.opaque.build]`, represent SQL nullability explicitly and preserve the reminders example’s per-row failures.

## Compare the same email

Both sketches use a proposed opaque `Html` value owned by a standard module. Construction returns a value. Delivery remains a separate capability. A `String` containing `<strong>…</strong>` must display as text when inserted into a text position.

### A. Ordinary library

```tero
from "@tero/html" import { Html };

fn reminder(name: String, days: Int) -> Html {
  return Html.p([
    Html.text("Hello "),
    Html.strong([Html.text(name)]),
    Html.text(", your invoice is {days} days overdue."),
  ]);
}
```

### B. Checked markup literal

```tero
from "@tero/html" import { Html };

fn reminder(name: String, days: Int) -> Html {
  return html`
    <p>Hello <strong>{name}</strong>, your invoice is {days} days overdue.</p>
  `;
}
```

Both must produce the same structure and escaped text, including for `name` equal to `<Alex & Sam>`. A markup parser can check nesting and attribute positions. A library can already enforce many of those constraints through constructors. Compare the error messages and readability on a full email before adding syntax.

For a first experiment, allow text holes and explicitly typed `Html` children. Reject dynamic tag names, raw HTML strings, event attributes, script and style contexts. URL attributes need a separate policy: HTML escaping does not make an arbitrary URL safe. Do not assume an opaque type alone protects construction if another public API accepts unverified markup.

### How far toward JSX?

| Feature | Fit with Tero |
|---|---|
| Nested markup and typed children | Test with server-rendered email. |
| Reusable components | Ordinary functions returning `Html`. Bind a result before inserting it. |
| Conditional children and lists | Ordinary `match` and collection operations outside the literal. |
| `<Reminder … />` calling a function | A second function-call spelling with new name lookup and argument rules. Defer. |
| Arbitrary expressions in braces | Conflicts with the current field-path restriction if applied to strings. Do not relax it for this experiment. |
| Reactive rendering, event wiring and reconciliation | Requires a UI runtime and lifecycle design. Separate from static markup. |

If the real requirement is interactive UI, the email example is insufficient. Revisit the front-end non-goal directly rather than introducing a UI runtime through literal syntax.

## Who can extend Tero?

| Model | What authors can add | Tradeoff |
|---|---|---|
| Libraries only | Types, constructors, functions and handlers | Fits today. Some mistakes in text are visible only at runtime. |
| Project-aware mapper | Typed module declarations and an executable plan derived from queries and a schema revision | Supports evolving types without hand-maintained generated source. Needs a freshness and runtime contract. |
| External generator | SQL or markup files compiled into ordinary Tero modules by an explicit tool | Rich domain checking without grammar changes. Adds a build step, generated files and source mapping. |
| Closed family of literals | New forms approved in the Reference and implemented by the compiler | Inline diagnostics and predictable meaning. Each dialect becomes a compiler maintenance obligation. |
| Package-defined tags over fixed holes | Libraries receive text segments and typed values | A normal runtime function cannot provide compile-time domain diagnostics. Heterogeneous holes need a typing rule. |
| Declarative grammars | Packages describe a restricted grammar and typed constructor mappings | Local syntax and type checks without executable plugins. General name resolution and inferred result schemas remain outside the model. |
| Package-defined parsers or macros | New grammars, expansion rules or compile-time logic | Changes what tools must load to understand a file. Reopens the bans on macros and executing program code at compile time. |

Keep external generation as a serious alternative. For SQL that depends on a schema, a checked-in query file and generated function may be a better fit than extending the compiler. The [declarative design study](declarative.md) tests how packages supply a restricted grammar and typed constructor mappings. It also examines a narrower alternative where packages provide only schemas. Do not commit to an extension ABI first.

## Compiler experiment for literals

1. **Recognize the boundary.** Compare the proposed prefix with an explicit delimiter and the current parser’s treatment of names. Keep existing quoted strings, backticks and match templates unchanged. Preserve original offsets across dedentation.
2. **Resolve holes.** Reuse name and field-path resolution. Keep typed expressions separate from static segments. Evaluate each occurrence once, in source order. Never route a binding through printable text.
3. **Check the domain.** Parse static segments with explicit hole tokens. Point errors at the offending token in the original file. Treat unknown forms as errors. Do not load packages as executable compiler extensions.
4. **Lower to values.** Emit normal typed data and checked library operations. Respect opaque construction through the owning module’s contract. A literal cannot add a capability, perform I/O, start work or hide a failure. Define the construction boundary before adding a trusted constructor.
5. **Run normally.** SQL execution uses the selected handler and declared failures. HTML construction is pure. The observer can attribute a query to the call site without recording parameter values.
6. **Check the tooling cost.** Run the same fixtures through the command-line and browser compiler. Measure compiler Wasm size, compilation time and diagnostics. Account for formatting, highlighting and source navigation.

The current compiler already separates text from interpolation paths in `tero_lexer/src/string.rs` and `tero_parser/src/parser.rs`. `tero_ast/src/lib.rs` distinguishes text from pattern templates. Reuse source handling where it fits. Neither existing representation supplies a SQL parser, HTML semantics or a public extension API.

## Evaluation plan

| Stage | Deliverable | Decision |
|---|---|---|
| 1. Library baseline | Rewrite both invoice adapters against one proposed parameter model. Render one realistic email with constructors. | Identify concrete errors or complexity left over. Stop if libraries suffice. |
| 2. SQL comparison | Compare a library with the [Reylo experiment](project-mapping.md). Apply a migration without editing SQL or Tero. | Does the caller fail at the right site without changing the package? |
| 3. Markup comparison | Same email with constructors and checked markup. Include nested lists, optional content and hostile text as data. | Does a second domain need syntax? Does it actually share more than delimiters and holes? |
| 4. Review | Side-by-side sources, compiler measurements, diagnostic examples, unsupported cases and maintenance costs. | Choose libraries, generation, one built-in form or a shared design. Require a separate decision for third-party extensions. |

Use design fixtures or isolated experiments until the Reference approves a change. No new syntax in the shipping compiler before that decision.

### Checks that can reject the proposal

- Binding a string containing a quote never changes the SQL statement text. Moving a hole into a table name gives a precise diagnostic. A non-existent column is not claimed to be checked without a schema.
- Swapping two same-typed values remains possible. The design should make the mistake easier to see, not promise to prevent it.
- A fake SQL handler sees the same ordered typed parameters as the ordinary library. No interpolated text is sent in place of a binding.
- HTML text is escaped exactly once. A typed child retains structure. Unsupported contexts fail closed.
- Existing strings and pattern templates keep their behaviour and diagnostics. A typo in a prefix never becomes a normal string.
- A reader can identify all effects and failure paths from ordinary Tero declarations and calls. The compiler needs no live database, network connection or execution of project code.

## Reference review

Chapter 1 §§1.5–1.6 sets the tests: visible behaviour, one form per concept, rules that prevent silent bugs, no macros or execution of program code while compiling, and front-end UI out of scope for now.

Review `[lexical.multi_line.backtick]`, `[lexical.multi_line.indent]`, `[lexical.interpolation.form]` and `[lexical.interpolation.printable]`. A checked literal would be a distinct expression, not a change in the meaning of `String`. Leave `[lexical.multi_line.escapes]` and `[lexical.interpolation.spacing]` open. Check `[types.opaque.build]`, `[capabilities.needs.complete]` and `[failures.try.marked]` before defining any lowering. Keep `[capabilities.operation.generic]` provisional; the initial comparison requires no generic query operation.

The decision moved to [0002](README.md).
