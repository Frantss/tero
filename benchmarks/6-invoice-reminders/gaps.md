# Benchmark 6: Invoice reminders, gaps

Program files: `reminders/` (domain, 176 lines), `app/main.tero` (20), `adapters/` (89), build files (44). The domain and the entry point fit the budget of about 200 lines. The adapters push it to about 285, because every host capability they use (SQL, HTTP) had to be assumed.

## 1. Missing forms

1. **Failing on a condition in a Unit body.** A Unit block ends without `return` ([bindings.block.unit]), and a `match` can't stand as a statement ([bindings.block.drop]). So "fail if X, else do nothing" can't be written in a Unit function or operation. Workaround: a helper that returns a value nobody reads (`accepted_status` returns an Int, `log_reached`, `mail_reached` and `deliverable` return Bool), called as `try helper(...);`. See `adapters/http_mailer.tero:9`, `adapters/sql_store.tero:23`, `reminders/fakes_test.tero:65`, `:73`.
2. **Mapping one failure type to another.** Turning `SqlFailure` into `StoreFailure` or `MachineEnded` into `LogFailure` takes `catch`, then a separate function with a `match` that fails again (`reachable_store`, `reachable_log`). There is no short form, and the helpers can't be generic over the target failure.
3. **Shared test setup.** Handlers can't be returned or bundled, and a `with` statement covers only its own block, so every test repeats the same seven `with` and `let` lines (`reminders/run_test.tero`). There is no fixture form.
4. **Reading a machine's context.** There is no read operation on an address. The fake world needs a `Look` event that only does `stay` (`reminders/fakes_test.tero:38`), sent with `ask` to get a snapshot.
5. **A host handler whose setup can fail.** Only `main` can put host handlers in place ([host.entry.real_handlers]), `main` has no `fails` line ([host.entry.signature]), and `catch` can't wrap `with` ([capabilities.with.fails_form]). So a database handler that connects in its setup can't be put in place at all. I assumed `native_sql(url)` can't fail in setup (`app/main.tero:7`).
6. **Reporting from `main`.** No console capability is defined ([host.capability.names]), so the run's outcomes reach the scheduler only as an exit code.
7. **Grammar for test forms.** Annex A has no productions for `test`, `integration test`, `suite`, a suite case, `check` or `any`.

## 2. Unclear or conflicting rules

1. [failures.catch.block] approves `catch { ... }`, but `CatchExpr` in 12.6 and Annex A takes only a `Call`. Used in `app/main.tero:12`.
2. [host.capability.module] is Open, and [prelude.contents] leaves `Clock` out of the prelude, yet every example uses `Clock` with no import. I imported it from `"@tero/host"`.
3. [modules.uses.import] says every imported module or package must be in `uses`. It doesn't say whether standard modules (`"@tero/host"`, `"@tero/test"`) need an entry. [modules.path.standard] covers only `"@tero/build"`. I listed none.
4. [host.entry.real_handlers]: it isn't clear whether a program handler that needs a host capability (`sql_invoice_store`) counts as a host handler. I put all of them in `main`.
5. [host.test.check_suite] says each suite case runs "with fresh handlers and machines". It doesn't say what happens to a machine address that the test started before `check` and that a handler holds. I used a suite only for a pure function.
6. [host.test.settle] states settling "under `fake_tasks()` and `fake_clock`". My tests don't use `Tasks`, so it's unclear whether `fake_tasks()` must be in place for `ask` to settle. I used `ask` everywhere so that each operation waits for the machine.
7. [capabilities.with.same_capability] talks about an "inner" handler. It doesn't say whether a second `with` statement for the same capability later in the same block counts as inner. I used a `with` block for the first mailer to avoid the question (`reminders/run_test.tero`, bounced-reminder test).
8. [expressions.comparison.collections] is Open, but `Expect.equal` on arrays of records is the natural check for an inbox.
9. [types.collection.empty.literal]: it isn't clear whether `[]` in a match arm, or as an argument of the generic `Expect.equal`, has its type fixed by the other arm or argument.
10. [host.test.form] and [host.test.checks] don't say which failures a test body may end with. The example in 18.4 uses `try` on a program call, so I let tests use `try run_reminders(...)` and `try TimeZone.from(...)`.
11. [matching.coverage.sole_name] and [matching.coverage.position]: I read `Result.Err { error }` as allowed when no other arm tests a variant of `error`. The 12.8 invalid example is close enough that a reader could doubt this.
12. [host.test.fakes] names `fake_clock(start)` but doesn't give the type of `start`. I assumed `Instant`.

## 3. Standard-library functions and types assumed

- `Clock` (from `"@tero/host"`) as in [host.clock.capability].
- `native_clock() -> Clock`: the host's real clock handler.
- `native_sql(url: String) -> Sql`: the host's SQL handler. Its setup can't fail.
- `native_http() -> Http`: the host's HTTP handler.
- `Sql.query(statement: String, parameters: Array<String>) -> Array<Row>`, fails `SqlFailure`: runs a query with positional parameters.
- `Sql.execute(statement: String, parameters: Array<String>) -> Int`, fails `SqlFailure`: runs a statement and gives the number of rows it changed.
- `Row.text(row: Row, column: String) -> Option<String>`: reads a column as text, `Option.None` when it is null or missing.
- `SqlFailure`: a sum type for database failures.
- `Http.post_form(url: String, fields: Map<String, String>) -> HttpResponse`, fails `HttpFailure`: sends a form POST.
- `HttpResponse = { status: Int, body: String }`, and `HttpFailure`: a sum type for network failures.
- `Array.map(items: Array<T>, f: (T) => U) -> Array<U>` and `Array.filter(items: Array<T>, f: (T) => Bool) -> Array<T>`, as in [prelude.array.map].
- `Array.any(items: Array<T>, f: (T) => Bool) -> Bool`: true when `f` is true for one item or more.
- `Array.contains(items: Array<T>, item: T) -> Bool`: true when an item is `==` to `item`.
- `Array.length(items: Array<T>) -> Int`: the number of items.
- `Date.until`, `Date.from`, `TimeZone.from`, `Duration.hours`: as in 17.6.
- `Expect.equal(actual: T, expected: T) -> Unit`, fails `ExpectFailure` (from `"@tero/test"`): fails when the values aren't equal.
- `fake_clock(start: Instant) -> Clock` (from `"@tero/test"`): the standard fake clock of [host.test.fake_clock_form].

## 4. Friction

1. **Principle 6, clear at a glance.** The helpers that exist only so that a Unit body can fail return values that mean nothing: `fn accepted_status(...) -> Int` (`adapters/http_mailer.tero:14`). A reader has to guess that the Int is never read.
2. **Principles 6 and 9.** No `_` for variants ([matching.coverage.no_wildcard_variants]) means that `Outcome.budget_left` and `Outcome.is_failure` list all seven variants (`reminders/run.tero:80`, `:86`, `:87`). Principle 1 wins, and it does catch a new variant. Still, it is the longest code in the file for the simplest logic.
3. **Principle 8, predictable cost.** Collecting results in a recursion copies the accumulator at each step: `[...done, outcome]` (`reminders/run.tero:32`). Whether this is O(n) or O(n²) depends on [memory.reuse.in_place], which a reader can't see.
4. **Principle 5, one way.** Repetition over the records could be `Array.reduce` with a record accumulator, or explicit recursion. I picked recursion because each step needs the budget left after the step before. Nothing in the Reference says which one to pick.
5. **Test principle "maintainable" (18.1).** The seven setup lines are repeated in every run test (item 1.3). A change to a fake's parameters means editing every test.

## Mistakes to prevent

| Mistake | Result in this program | Rule |
|---|---|---|
| Sending the same reminder twice | **Impossible to write** across modules, but not in the domain module itself. `Mailer.send` takes only an opaque `ClaimedReminder`. Only `reminders` can build one, and it builds one only in the arm where `ReminderLog.claim` returned `true`. Inside `reminders`, and in the log adapter's atomic insert, it is **neither**: correct by design, checked by tests. | [types.opaque.build], [types.opaque.spread] |
| One failure stopping the whole run | **Compile error** for most cases. `remind_each` and the functions below it have no `fails` line, so a `try` on `Mailer.send` or `ReminderLog.claim` there is a compile error, and an unmarked call is too. Bad records reach the run as data (`Array<Result<Invoice, RecordFailure>>`) because the adapter's function value can't fail. An unreachable store still stops the run, on purpose (`fails StoreFailure`). | [failures.fails.complete], [failures.try.marked], [failures.lambda.no_fail] |
| Using the real clock in tests | **Compile error.** `run_reminders` lists `needs Clock`, so a test must provide a clock, and a plain test can't put `native_clock()` in place. | [capabilities.needs.complete], [host.test.real_handlers], [host.entry.real_handlers] |
