# Benchmark 2, Invoice API: gaps

The program has 236 non-blank lines outside tests and build files. That is above the 200-line target. The SQL adapter (61 lines) costs the most, because the Reference has no row decoding.

Layout: `invoices` (Domain: types, validation, the `InvoiceStore` capability), `api` (Adapters: routing, JSON, status codes), `store` (Adapters: SQL handler), `app` (App: `main`).

## 1. Missing forms

1. **Validation at the boundary** ([host.boundary.validation] is Open). There is no form that says "this value was checked". I used an `opaque type NewInvoice` with one function that builds it, `NewInvoice.validate`. The rules "amount > 0" and "due date after today" are not in the type. Only the opaque wall keeps them true.
2. **HTTP and JSON types** ([host.boundary.formats] is Open). I assumed the `@tero/http` and `@tero/json` modules (list 3).
3. **A database capability** ([host.capability.names] is Open, and [host.entry.handler_names] has no `native_` handler for a database). I assumed `Sql` and `native_sql()` in `@tero/sql`.
4. **Import paths for host capabilities** ([host.capability.module] is Open). `Clock` is not in the prelude, so I import it from an assumed `@tero/clock`.
5. **Top-level constants.** There is no declaration for a named value. The SQL text, the port and the database URL are inline literals.
6. **A time zone that can't fail.** There is no `TimeZone` literal ([lexical.time.no_zoned]), and `TimeZone.from("UTC")` fails with `TemporalFailure`. So `main` must catch and match a failure for a constant zone.
7. **A positive-number type.** `NonZero<T>` exists, but no type says "greater than zero". The amount check is a run-time `match`, not a type ([tasks.limit.type] has the same problem).
8. **An HTTP status type.** `Response.status` is an `Int`, so `999i` compiles.
9. **Collecting every validation problem.** A failure ends the function ([failures.outcome.failure]), so the API reports only the first bad field. Reporting them all needs Results combined by hand, and the Reference gives no helper for that.
10. **Converting Int to Decimal** ([prelude.number.convert] is Open). The property test needs it. I assumed `Decimal.from_int`.
11. **Ignoring the rest of an array in a pattern.** `[row, ...]` without a name is Open ([matching.array.rest_position]). A named rest that is never used is a compile error ([names.unused.binding]). I used `Array.get(rows, 0i)`.

## 2. Unclear or conflicting rules

1. **A handler whose setup can fail can't be put in place in `main`.** `main` has no `fails` line ([host.entry.signature]). `with try` needs one ([capabilities.with.fails], [failures.try.passes_on]), and `catch` can't apply to `with` ([capabilities.with.fails_form]). Moving the work into a helper function conflicts with [host.entry.server], which says `Http.serve` is called "in main". So I gave `sql_invoice_store` no setup: it takes a URL and makes no connection. The real connection handling moves into the assumed `Sql` host handler.
2. **`try` inside `catch { }`.** [failures.try.passes_on] says a failing `try` ends the current function, and the failure type must be in the function's `fails` line. [failures.catch.block] puts `try` inside a `catch` block. I assumed that the block takes the failure and that `create` needs no `fails` line.
3. **`as` inside a union.** [matching.as.type] gives a name bound with `as` "the type of the value at that position". In a `Result<_, A | B | C>`, that type is the union, which can't be a parameter type ([failures.union.where]). So `StoreFailure.Unavailable | StoreFailure.Corrupt { ... } as failure => store_problem(failure)` can't be written. `create` rebuilds each variant instead.
4. **`uses` for standard modules.** [modules.uses.import] makes it a compile error to import a module that isn't in `uses`. [modules.uses.list] allows only project paths and `@package` entries, and `@tero` isn't a package ([modules.path.tero_reserved]). I didn't list `@tero/http`, `@tero/json`, `@tero/sql`, `@tero/clock` or `@tero/test`.
5. **Importing a handler.** [modules.import.free] names free functions, capabilities and machines. It doesn't name handlers. `main` imports `sql_invoice_store`, `native_clock`, `native_http` and `native_sql`.
6. **What the path template binds.** `"/invoices/{id}"` may match `"/invoices/"` with an empty `id` ([matching.template.empty] is Open). It also matches `"/invoices/a/b"`, because the last placeholder takes the rest ([matching.template.shortest]).
7. **JSON in a string literal.** A literal `{` is `\{`, but whether a lone `}` is allowed is Open ([lexical.string.close_brace]). The tests build bodies from `Json` values to avoid the question.
8. **Failures in a test body.** Checks fail with `ExpectFailure` ([host.test.checks]). A test has no `fails` line, so a test can't `try` other failures such as `Json.parse`. I wrapped them as `try Expect.ok(catch ...)`.
9. **A fresh machine for each suite case.** [host.test.check_suite] says "each case runs separately, with fresh handlers and machines". The `table` address is made once, before the `check` lines. It's unclear whether each case gets a new table.
10. **A `needs` line on a suite.** [host.test.suite] allows one, but [functions.lines.position] lists only functions, handlers and machines.
11. **Handler parameter names** ([capabilities.handler.parameter_names] is Open). I used the names from the effect declaration.
12. **Decimal equality after a round trip** ([types.equality.decimal] is Open). The read-back test compares `120.5d`. If the store or JSON gives `120.50d`, the result is undecided.
13. **JSON numbers as Decimal.** There is no rule for how a JSON number becomes a `Decimal`: its precision, or whether `1e3` is read.

## 3. Assumed standard library

`@tero/http`
- `Http.serve(port: Int, handle: (Request) => Response) -> Unit`: serves requests until the program stops. It can't fail.
- `native_http() -> Http`: the host handler.
- `type Request = { method: Method, path: String, body: String }`: an incoming request. There are no headers.
- `type Method = | Get | Post | Put | Patch | Delete | Head | Options`: the request method, as a sum type.
- `type Response = { status: Int, body: String }`: the answer. The host sets the JSON content type.

`@tero/json`
- `type Json = | Null | Boolean { value: Bool } | Number { value: Decimal } | Text { value: String } | List { items: Array<Json> } | Object { fields: Map<String, Json> }`: a JSON value.
- `Json.parse(text: String) -> Json`, fails `JsonFailure`: reads JSON text.
- `type JsonFailure = | Malformed { at: Int }`: why the text isn't JSON.
- `Json.encode(json: Json) -> String`: writes JSON text.
- `Json.text_field(json: Json, name: String) -> Option<String>`: an object's string field. `None` when the field is missing, has another type, or `json` isn't an object.
- `Json.decimal_field(json: Json, name: String) -> Option<Decimal>`: the same, for a number field.

`@tero/sql`
- `Sql.query(database: String, text: String, parameters: Array<SqlValue>) -> Array<Row>`, fails `SqlFailure`: runs one statement. The host pools the connections.
- `native_sql() -> Sql`: the host handler.
- `type SqlValue = | Text { value: String } | Number { value: Decimal } | Day { value: Date }`: a query parameter.
- `type SqlFailure`: a sum type. Its variants aren't used.
- `Row.text(row: Row, column: String) -> Option<String>`, `Row.decimal(...) -> Option<Decimal>`, `Row.date(...) -> Option<Date>`: read a typed column from a result row.

`@tero/clock`
- `Clock` (the effect in [host.clock.capability]) and `native_clock() -> Clock`.

Prelude
- `Option.or_fail<T, E>(option: Option<T>, error: E) -> T`, fails `E`: gives the value, or fails with `error` when the option is `None`.
- `Array.find<T>(items: Array<T>, matches: (T) => Bool) -> Option<T>`: the first item that matches.
- `Array.length<T>(items: Array<T>) -> Int`: the number of items.
- `Decimal.from_int(value: Int) -> Decimal`: an exact conversion.

`@tero/test`
- `Expect.equal<T>(actual: T, expected: T) -> Unit`, fails `ExpectFailure`: fails when the values differ.
- `Expect.ok<T, E>(result: Result<T, E>) -> T`, fails `ExpectFailure`: the value, or a failure when the result is `Err`.
- `Expect.some<T>(option: Option<T>) -> T`, fails `ExpectFailure`: the value, or a failure when the option is `None`.

## 4. Friction

1. **Principle 6 (clear at a glance), against principle 1.** Matching on a sum type allows no `_` ([matching.coverage.no_wildcard_variants]), so the route fallback lists every method. `api/handle.tero`: `Method.Get | Method.Post | Method.Put | Method.Patch | Method.Delete | Method.Head | Method.Options, _ => problem(404i, "no such route"),`. Principle 1 wins, but adding a method to the library breaks every router.
2. **Principle 6.** Turning one failure into another takes a `catch`, a `let` and a three-line `match`. This happens three times: `Json.parse` becomes `NotJson`, `Date.from` becomes `BadDate`, and `Sql.query` becomes `Unavailable` (`reached`). There is no short form such as "catch this call and fail with that".
3. **Principle 5 (one way).** The store arms in `create` rebuild a value only to pass it on: `Result.Err { error: StoreFailure.Corrupt { column } } => store_problem(StoreFailure.Corrupt { column }),` (see list 2, item 3).
4. **Principle 6.** Reading one JSON field names the field twice: `try Option.or_fail(Json.decimal_field(json, "amount"), BodyProblem.MissingField { field: "amount" })`. The `text_field` and `column` helpers exist only to hide this.
5. **Principle 6, in tests.** A stateful fake store needs a machine, two event types, `ask`, and a `reachable` function that maps `MachineEnded` to `StoreFailure`: about 50 lines of fake for a 2-operation capability (`api/fake_store_test.tero`).
6. **Principle 4 (each line stands on its own).** [functions.namespace.owner_module] doesn't let `api` declare `Invoice.to_json`. It becomes the free function `invoice_json`, so JSON encoding uses a different name form from the domain functions.

## Mistakes to prevent

| Mistake | Outcome | Rule |
|---|---|---|
| Using input that wasn't validated | Compile error outside `invoices`: `InvoiceStore.insert` takes `NewInvoice`, and only `NewInvoice.validate` builds one. The currency also becomes the `Currency` sum type. Inside `invoices`, code can still build `NewInvoice` without validating it: neither. | [types.opaque.build], [types.nominal] |
| Passing a customer ID where an invoice ID is expected | Compile error. `InvoiceId` and `CustomerId` are separate brands. | [types.brand.distinct], [types.nominal] |
| A failure with no status code | Compile error. `create` and `show` match every variant of every failure type, so a new variant breaks the match. The function value given to `Http.serve` can't fail, so every failure must become a `Response`. Choosing the *right* code isn't checked, because `status` is an `Int`: neither. | [matching.coverage.unions], [matching.coverage.complete], [failures.lambda.no_fail], [host.entry.server] |
| A handler that uses the database without saying so | Compile error. Every function that reaches the store lists `needs InvoiceStore`, and only `main` can put the real `native_sql` handler in place. | [capabilities.needs.complete], [capabilities.needs.transitive], [host.entry.real_handlers] |
