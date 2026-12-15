# Declarative extensions: what a package can teach Tero

[0002 · Checked literals](README.md) · Design study, 14 December 2026

**Earlier alternative:** the SQL example below is a counterexample for evolving schemas. It illustrates the limits of a fixed grammar. See [0003](../0003-typed-sql/README.md) for the SQL design. This page records an alternative outside 0002’s proposed scope.

**Recommendation for fixed-result literals:** let a package describe how to read a delimited fragment and construct one ordinary Tero value. Tero owns the surrounding syntax, resolves every hole, checks every constructor and controls the compiler’s work. The package supplies data. Its ordinary functions and handlers run only when the program calls them.

The critical boundary is the result. A grammar that can call arbitrary functions, rewrite its caller or synthesize declarations is a macro system even if the grammar is written in JSON. A grammar that can only assemble typed data has a much smaller contract.

## Work backwards from one use

Suppose a database package exports a literal named `sql`. Here is a complete consumer against that hypothetical package. All new syntax and package names on this page are illustrative. The notation for describing grammars is a design sketch, not another proposed Tero source language.

```tero
from "@ledger/queries" import { sql, Row, Sql, SqlFailure };

needs Sql
fails SqlFailure
fn overdue(today: Date) -> Array<Row> {
  let query = sql`
    select id, email, due_date
    from invoices
    where paid = false and due_date < {today}
  `;
  return try Sql.query(query);
}
```

Three independent facts make this understandable:

1. `from` tells the reader who defines `sql`. A spelling alone never activates a package.
2. The literal builds a `Select` value. It performs no query. The date remains a `Date`.
3. `Sql.query` is the only operation. A fake handler gets the same `Select` as a real one. The function signature accounts for its capability and failure.

The host parser recognizes the same `name` followed immediately by a delimited body in every file, even with missing dependencies. Imports determine what the name denotes **after** parsing. A misspelling produces an unresolved literal diagnostic, not a function call or a fallback string. The form needs a dedicated declaration kind; a function of the same name does not qualify.

## Exactly what an author would ship

A package supplies ordinary types, a declarative descriptor bound to the exporting module, and ordinary runtime code. The descriptor references the module’s declarations by resolved identity. A package manager or registry is unnecessary for the first experiment: put these inputs in a local module and import it by project path.

### 1. Ordinary Tero data

For a deliberately small SQL subset, the package could declare the following types. The finite column set represents one application schema, not every SQL database.

```tero
type Column =
  | Id
  | Email
  | DueDate
  | Paid;

type Table =
  | Invoices;

type Predicate =
  | IsUnpaid
  | Before { date: Date };

type Select = {
  columns: Array<Column>,
  table: Table,
  predicates: Array<Predicate>,
};
```

### 2. A grammar with constructor mappings

The following is the *entire* descriptor for the example. Quoted words are tokens, `hole(Date)` consumes one Tero field path whose resolved type is `Date`, and `list1` collects one or more results. In this example the lexer skips ASCII whitespace between tokens, recognizes lower-case words as whole tokens, and rejects unlisted punctuation. The root must consume the whole input.

```text
literal sql -> Select
  tokens: words, whitespace, ",", "=", "<"

  root =
    "select" fields:list1(column, ",")
    "from" source:table
    "where" filters:list1(predicate, "and")
    => Select { columns: fields, table: source, predicates: filters }

  column =
      "id"       => Column.Id
    | "email"    => Column.Email
    | "due_date" => Column.DueDate
    | "paid"     => Column.Paid

  table =
    "invoices" => Table.Invoices

  predicate =
      "paid" "=" "false"         => Predicate.IsUnpaid
    | "due_date" "<" d:hole(Date) => Predicate.Before { date: d }
```

This recognizes a narrow query language. It cannot parse a general PostgreSQL statement. A package author can add grammar and types without a compiler release, but must still give every accepted form a meaning.

### 3. What the compiler constructs

For the example above, the literal has exactly the meaning of this ordinary Tero function in the declaring module:

```tero
fn overdue_query(today: Date) -> Select {
  return Select {
    columns: [Column.Id, Column.Email, Column.DueDate],
    table: Table.Invoices,
    predicates: [
      Predicate.IsUnpaid,
      Predicate.Before { date: today },
    ],
  };
}
```

No call to `overdue_query` is generated. The compiler creates the same typed constructor tree in place, with source spans retained. A tool can display that expansion. Static structure is fixed at compile time; runtime values are read when the expression executes. Return the same type regardless of the expected type at the use site.

### 4. What reaches the database

The trusted database handler renders only known enum cases and binds values separately. For the exact value above, a PostgreSQL adapter produces:

```text
statement   select id, email, due_date from invoices where paid = false and due_date < $1
parameters  [Date(today)]
```

The handler never takes SQL spelling from a runtime string field. A manually constructed `Select` must be safe too. For instance, the record permits an empty `columns` array even though `list1` rejects it. The handler must reject an empty projection or the model must encode a first column and a remaining array. A parser guarantee alone is insufficient for a public record.

**This is also the strongest argument against the feature:** for this particular schema, `overdue_query(today)` is simpler to read and maintain than the grammar. The experiment only wins if a reusable grammar covers enough different real queries to offset its cost. Count the descriptor and maintenance work, not just the application lines saved.

## Can the same engine handle JSX-like markup?

Use a small HTML email vocabulary. A package could provide this data model:

```tero
type Node =
  | Text { value: String }
  | Strong { children: Array<Node> }
  | Paragraph { children: Array<Node> };
```

The descriptor below treats ordinary text as a token ending at the next tag or hole. It preserves whitespace. Opening and closing tags are distinct whole tokens. Recursive descent consumes an opening tag before descending.

```text
literal html -> Node
  tokens: "<p>", "</p>", "<strong>", "</strong>", text

  root =
    "<p>" body:many(inline) "</p>" => Node.Paragraph { children: body }

  inline =
      s:text                        => Node.Text { value: s }
    | s:hole(String)                => Node.Text { value: s }
    | "<strong>" body:many(inline) "</strong>"
                                    => Node.Strong { children: body }
```

A complete consumer:

```tero
from "@letters/markup" import { html, Node };

fn greeting(name: String) -> Node {
  return html`
    <p>Hello <strong>{name}</strong>.</p>
  `;
}
```

For `name` equal to `<Alex & Sam>`, the literal stores those exact characters in a text node. An explicitly called renderer escapes all text nodes once, yielding `<p>Hello <strong>&lt;Alex &amp; Sam&gt;</strong>.</p>`. It never treats a string as raw markup. The initial subset has no attributes, entities, scripts or raw HTML. Extending it to URLs needs a URL policy; escaped text alone is insufficient.

The grammar can add another fixed tag. It cannot make `<Greeting name={name} />` look up and invoke an arbitrary Tero function. For composition, call `greeting(name)` explicitly, bind the result and insert it into a production that accepts a `Node` hole. If only inline children are permitted, define a separate `Inline` type instead of accepting any `Node`. An attribute with the wrong type should fail at its hole.

That boundary answers the JSX question: **declarative markup and typed composition fit. Implicit component calls, reactivity and lifecycle do not follow from declaring a grammar.**

## The smallest shared contract

| Package may describe | Compiler enforces |
|---|---|
| Exported literal name and one concrete result type | Explicit import, collision rules, module visibility, no global registration or overloads |
| Fixed tokens, built-in token classes, whitespace policy | No access outside the body. Deterministic tokenization. No executable scanner callbacks. |
| Sequences, disjoint choices, consuming recursion, repetition and separated lists | Check the grammar once. Reject ambiguous decisions, left recursion and repeated expressions that can match empty input. |
| Typed holes and captures | Resolve names in the caller. Match exact types, including brands. No expression evaluation, coercion or implicit formatting. |
| Public records, variants, arrays, captured text and typed values | Resolve constructors in the definition module. Check field coverage, visibility, types, and a single root result. |
| Human labels for expected tokens | Compiler owns locations, diagnostic codes and rendering. No custom error program. |

A parser can use one-token lookahead after factoring common prefixes. For every choice, require disjoint starting tokens. For an optional or repeated part, require a distinct following token so the parser knows when to stop. The closing tags in the markup example are such tokens. Reject a grammar that cannot meet the rule rather than silently selecting the first alternative. More expressive parsing needs a measured reason.

Keep the mapping language deliberately weaker than Tero. No arbitrary conditions, arithmetic, calls, string concatenation, dynamic names, loops over captures, access to the caller’s scope or user-defined validation predicates. Permit nesting constructors and collecting repeated results. Require each dynamic capture exactly once and in source order. Do not silently discard or duplicate an inserted value. Bound static expansion too. A literal cannot emit code that calls a capability, catches a failure or creates a new binding.

For the pilot, restrict results to transparent data with no capability-bearing values, functions, addresses or opaque construction. An extension cannot manufacture another module’s validated value. An opaque input already built by its owner may pass through unchanged if the destination type matches. Do not introduce a privileged `raw` constructor. Consider an explicit ordinary validation call if a domain needs a stronger invariant.

## The hole boundary is part of Tero

A package parser receives a stream of text slices and indexed holes. It never receives Tero tokens from the enclosing file. The compiler keeps ownership of the path, type, source location and evaluation.

```text
Text("… due_date < ")    Hole(0)    End
                            │
                            └─ caller path: today, type: Date
```

A hole cannot become part of a token. If the grammar expects a static table name, a hole fails even if its type is `String`. If it expects a date, a string that looks like a date still fails. Two syntactically identical paths are two source occurrences. A package cannot choose a production by asking which type the caller hoped to get.

The outer delimiter and escape rules must work without loading a package. A useful experiment is doubled braces for literal braces inside this new form. Include JSON, CSS, SQL quoted text, literal backticks and indentation in the trial. This is a candidate to measure, not a decision on existing string escapes. If a host escape makes common domain text unreadable, prefer an external file for that language.

### Diagnostics the pilot must produce

| Input or declaration | Primary location | Explanation |
|---|---|---|
| `from {table}` | `{table}` | Expected the static table `invoices`. A value cannot name a table. |
| `due_date < {email}` | `{email}` | Expected `Date`, found `String`. Link the declaration of `email`. |
| `<p><strong>{name}</p>` | `</p>` | Expected `</strong>`. Link the opening tag. |
| Two alternatives begin with `paid` | Second alternative in the descriptor | Factor the shared prefix. Link the first alternative. |
| Mapping omits `predicates` | Constructor mapping in the descriptor | Missing `Select.predicates`. Link the record declaration. |
| Unsupported descriptor version | Import or package input | Identify the installed version and supported versions. Do not reinterpret the body as text. |

Separate a broken package from a mistake in a user’s literal. Validate a descriptor once, not once per use. Avoid a cascade from an invalid dependency. A formatter must preserve the body unless it understands that grammar’s whitespace rules.

## Where the approach stops scaling

| Requirement | Declarative pilot | Next step if necessary |
|---|---|---|
| Parse a new fixed vocabulary | Yes | Package update only |
| Validate a column against a fixed invoice table | Yes, by enumerating names | Generate the vocabulary from a schema as an explicit external step |
| Resolve table aliases, joins and nested scopes | No general symbol resolution | Dedicated SQL checker or external tooling |
| Infer a different record type for each projection | No, one result type per descriptor | Explicit decoder or generated named query functions |
| Accept every PostgreSQL expression | Not demonstrated | Compare a real dialect parser before extending the grammar engine |
| Match arbitrary opening and closing tag names | Only enumerated pairs | Dedicated markup parser or a separately justified equality constraint |
| Call a component or evaluate arbitrary Tero inside a hole | No | Explicit ordinary calls outside the literal |
| Guarantee a package’s claims about safety | No | Review its data model, renderer and handler like any other library |

A useful distinction: `hole(Date)` expresses a local requirement. “This column belongs to the table aliased in the nearest enclosing query and is nullable after a left join” needs name resolution and relational semantics. Trying to encode the second through a growing collection of generic predicates risks building another programming language inside the descriptor.

**Fallback worth testing:** keep the same literal boundary and import rules, but let a package select a compiler-maintained domain checker by a fixed versioned ID and supply only data such as a schema or allowed tags. This gives up arbitrary new grammars for those checks. Compare it with external generation before supporting a second extension model.

## Compiler and tooling architecture

```text
Project inputs → module graph → descriptor verification → checked parser tables
                        │                                         │
Source → outer parser → literal body + path spans ─────────────────┘
                                  ↓
                 parse body → check holes and mappings
                                  ↓
                    ordinary typed constructors
                                  ↓
                       existing Core and backend
```

1. **Inputs.** Start with a descriptor sidecar explicitly associated with a module in a test harness. Use a versioned data encoding with no imports of executable code. The example grammar notation is for review. The actual encoding can be plain data; no new authoring parser is needed to test the idea.
2. **Project and imports.** `tero_project` has package names and versions, but its current `ModuleKind` distinguishes project and standard modules. Prove the local-module route first. Treat third-party package distribution and browser input transport as separate deliverables. Apply module visibility, dependency direction and cycle checks to descriptor references too.
3. **Parsing.** `tero_lexer/src/string.rs` and `tero_parser/src/parser.rs` already separate text and paths. Preserve an offset map to the original bytes after dedentation and escaping. Add a distinct literal node in `tero_ast`. Do not overload string interpolation or pattern templates.
4. **Verification.** After declarations are available, resolve mapping names and check grammar progress, predictability, field types and output bounds. Check all alternatives, even if no current use selects them. Cache by descriptor digest, engine version and referenced type signatures.
5. **Checking and lowering.** `tero_resolve` resolves the literal import and field paths. `tero_check` validates holes and emits checked constructor data or equivalent existing typed nodes. Reuse existing ownership, copying, stack accounting and diagnostics through `tero_lower`. No package parser in the application runtime.
6. **Web and editors.** `tero_web::compile_project` takes a virtual project. Carry the same pinned descriptor bytes through both CLI and browser project inputs. No network lookup while compiling. An editor without the dependency can still parse Tero around the body. With it, completions come from expected tokens and hole types.

Resource limits apply even to data. Bound descriptor bytes, grammar states, nesting, token count, per-body output nodes and total project work. Use iterative parsing or checked depth. Avoid backtracking, unconstrained regular expressions and expansion by copying subtrees. Account for diagnostics and source maps as well as success paths. Fail deterministically at a source location. Numeric limits need measurements on both hosts.

A package version can change a mapping without changing the grammar or result type. Pin the exact content for reproducible builds. Treat a changed expansion as a behavioural change in review. Show the old and new typed constructor trees for affected fixtures. Never accept an unsupported descriptor version silently.

## Experiment and stopping rule

| Stage | Work | Evidence required to continue |
|---|---|---|
| A. Paper comparison | Express the query, email and one independent small domain such as a route pattern as ordinary constructors and declarative mappings. | At least one reusable grammar prevents a concrete error more clearly than the library. |
| B. Standalone interpreter | Feed descriptors, raw segments and fake typed holes to an isolated parser. Produce constructor trees and diagnostics, without changing the shipping grammar. | Both example grammars work with the same engine. A new domain adds no engine code. Invalid grammars and deeply nested input fail predictably. |
| C. Real workload | Try both invoice adapters, including inserts, conflicts and per-row decoding. Try nested email content and a route with typed path segments. Compare external generation. | Document unsupported cases, author effort, application size, tooling cost and mistakes caught. Do not count a reduced SQL example as full SQL support. |
| D. Integration decision | Review language rules, project inputs, metadata, diagnostics and compiler measurements. | Approve a Reference change first, narrow to a domain-specific checker, or retain libraries and generation. |

The strongest negative result would be a new compiler primitive for every new package. The strongest positive result would be an independent author shipping a useful third domain with ordinary data types and a descriptor, readable by the same compiler and editor.

## Reference dependencies

- `[modules.import.by_name]`, `[modules.import.rename]`, `[modules.cycle.none]` and `[modules.project.packages]` guide binding. Literal exports would require new rules. `[modules.visible.declarations]` remains Draft.
- `[lexical.interpolation.form]` informs the path restriction. `[lexical.interpolation.printable]` concerns strings, not typed holes. `[lexical.multi_line.escapes]` remains Open.
- `[types.opaque.build]` limits construction. `[types.decl.recursive_sum]` is Provisional and matters for `Node`.
- `[bindings.constant.value]` and `[bindings.constant.compile_time]` do not authorize package code execution. Keep checked literals out of top-level constants during the pilot pending a separate decision.
- `[capabilities.needs.complete]` and `[failures.try.marked]` continue to apply to all runtime operations.
