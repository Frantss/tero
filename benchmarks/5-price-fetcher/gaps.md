# Benchmark 5, Price fetcher: gaps

Program: `pricing/quotes.tero` (prices and the report), `pricing/fetch.tero` (cancellation), `adapters/` (HTTP suppliers, user interrupt), `app/main.tero`. Tests: `pricing/pricing_test.tero`. The program is about 255 non-blank lines, which is more than the target of about 200. About 40 of these lines exist only so that the user can cancel the fetch (see friction 1).

## 1. Missing forms

1. **No form that races two different pieces of work.** To wait for "the fetch finished" or "the user pressed stop", whichever happens first, I made a sum type `Watch = | Stop | Completion`, passed `[Watch.Stop, Watch.Completion]` to `Tasks.first`, and branched in `Watch.follow`. `Tasks.first` only runs one function over items of one type ([tasks.first.form]).
2. **No form for a cancel request from the user or the operating system** ([host.cancel.signal] is Open). I assumed a host capability `Signals` with `interrupted()`, and wrapped it in the program's own `UserStop` capability so that tests can fake it.
3. **No form for cancellable concurrent work outside a machine** ([tasks.cancel.outside], [tasks.cancel.no_form]). Machine work must call a capability operation ([machines.work.capability]), so `Tasks.all` had to be wrapped in a new capability `PriceBoard`, a handler `live_price_board`, and the machine `PriceFetch`, only so that leaving the state `Fetching` cancels it.
4. **A final state can't carry data** ([machines.state.final]). The finished report lives in the context, so the context needs a placeholder value at the start (`report: PriceReport { prices: [] }`). The type doesn't show that `report` is only meaningful in `Done`.
5. **No form to wait forever** in a fake. A test that must never stop uses `stop_after(Duration.hours(1i))`.
6. **No `uses` entry form for standard modules.** `"@tero/host"` and `"@tero/test"` are imported, but [modules.path.standard] only says that `"@tero/build"` isn't a package. I didn't list them in `uses`.
7. **No production for a source file** (A.8): imports followed by declarations was assumed. It's also not stated whether `suite` and `test` declarations can be mixed with `type`, `handler` and `fn` in one test file. I assumed they can.

## 2. Unclear or conflicting rules

1. [failures.try.one_per_statement] vs. the approved example in chapter 14: `catch Tasks.within(..., () => catch Suppliers.price(...))` has two calls that can fail in one statement. I followed the example, and assumed that a call inside a function value's body doesn't count toward the enclosing statement.
2. [tasks.cancel.stop] says that a cancelled task stops "at its next capability call". It isn't stated whether a task that is already waiting inside a capability call (`Signals.interrupted()`, `Clock.wait`, `Http.get`) stops during that call. "Stops all requests when the user cancels" depends on this.
3. [machines.leave.cancel] + [tasks.cancel.scope]: it isn't stated whether cancelling a machine's work also cancels the `Tasks.all` and `Tasks.within` scopes inside the handler operation that the work calls. [tasks.cancel.no_form] suggests that it does. I assumed it does.
4. [machines.wait.already_ended] is Open. `fetch_until_stopped` calls `PriceFetch.wait` after the machine may already have ended, and `await_completion` may call it a second time.
5. [host.test.settle] with `fake_tasks()` ("one piece at a time, in item order", [host.test.fakes]) and `Tasks.first`: the result of a race in a test depends on item order. With `[Completion, Stop]`, `Completion` would wait for a machine whose work waits on a fake clock that nothing moves forward, which looks like a deadlock. I wrote `[Watch.Stop, Watch.Completion]` so that the tests work. It's also unclear whether `Clock.wait` in one task moves fake time forward for work that a machine runs in another region.
6. [host.test.form]: test files belong to the module. It isn't stated whether their top-level names (`apple`, `offered`, `fake_suppliers`) are in scope for the program's files in a normal build. This matters for [names.shadow.top_level] and [modules.module.unique].
7. [matching.coverage.position]: I read `Result.Ok { value: Result.Err { error } }` (a name at a nested sum-type position that no other arm tests) as allowed.
8. [names.keyword.after_dot] is Open, so I didn't use `Expect.true` and assumed `Expect.is_true` instead.
9. [tasks.limit.type] is Open. I passed `5i`, as the approved examples do.
10. [tasks.within.limit_field] (Draft): a test expects `TimedOut.After { limit }` to equal `Duration.seconds(2i)` unit by unit ([types.equality.time]).
11. [capabilities.with.handler_needs]: `with PriceFetch.run();` in `main` has to come after `with live_price_board();`, which has to come after the `Clock`, `Tasks` and `Suppliers` handlers. Order matters, but only [machines.capability.run_needs] says so, and only for `run()`.

## 3. Standard library assumed

1. `Array.map<T, U>(items: Array<T>, f: (T) => U) -> Array<U>`: applies `f` to each item, in order.
2. `Array.flat_map<T, U>(items: Array<T>, f: (T) => Array<U>) -> Array<U>`: maps each item to an array and joins the arrays in order.
3. `Array.filter_map<T, U>(items: Array<T>, f: (T) => Option<U>) -> Array<U>`: keeps the `Some` values, in order.
4. `Array.reduce<T, A>(items: Array<T>, initial: A, f: (A, T) => A) -> A`: folds from the left.
5. `Array.find<T>(items: Array<T>, f: (T) => Bool) -> Option<T>`: gives the first item for which `f` is true.
6. `Array.any<T>(items: Array<T>, f: (T) => Bool) -> Bool` and `Array.all<T>(items: Array<T>, f: (T) => Bool) -> Bool`: true when some item matches, or when every item matches (true for an empty array).
7. `Array.is_empty<T>(items: Array<T>) -> Bool`: true when the array has no items.
8. `String.join(items: Array<String>, separator: String) -> String`: joins the items with the separator between them.
9. `String.trim(text: String) -> String`: removes leading and trailing whitespace.
10. `Decimal.parse(text: String) -> Option<Decimal>`: reads a decimal number, and gives `None` when it can't.
11. `Tasks.all<T, U>(items: Array<T>, limit: Int, f: (T) => U) -> Array<U>`: as in [tasks.all.form].
12. `Tasks.first<T, U, E>(items: Array<T>, limit: Int, f: (T) => Result<U, E>) -> Result<U, Array<E>>`: as in [tasks.first.form].
13. `Tasks.within<T>(limit: Duration, f: () => T) -> T`, `fails TimedOut`: as in [tasks.within.form].
14. Module `"@tero/host"` ([host.capability.module] is Open) declares `Clock` (as in 16.1), `Http`, `HttpResponse`, `HttpFailure`, `Signals`, `Console`, `Args` and the `native_` handlers.
15. `Http.get(url: String) -> HttpResponse`, `fails HttpFailure`: sends a GET request.
16. `HttpResponse = { status: Int, body: String, ... }`: a record with at least these fields. `HttpFailure` is a sum type.
17. `Signals.interrupted() -> Unit`: returns when the user interrupts the program (Ctrl-C).
18. `Console.write_line(text: String) -> Unit`: prints a line to standard output.
19. `Args.list() -> Array<String>`: the command-line arguments, without the program name.
20. `native_clock()`, `native_tasks()`, `native_http()`, `native_signals()`, `native_console()`, `native_args()`: the host handlers ([host.entry.handler_names]). `native_signals` isn't in that list.
21. `Expect.equal<T>(actual: T, expected: T) -> Unit`, `fails ExpectFailure`: checks that the two values are equal.
22. `Expect.is_true(condition: Bool) -> Unit`, `fails ExpectFailure`: checks that the condition holds.
23. `fake_clock(start: Instant) -> Clock` and `fake_tasks() -> Tasks`: the standard fakes in `"@tero/test"` ([host.test.fakes]).

## 4. Friction

1. **Principles 5, 7 and 9: cancellation is expensive.** Concurrent fetching is `Tasks.all(requests, 5i, (request) => ask_supplier(request))`, one line. Making it cancellable by the user takes `effect PriceBoard`, `handler live_price_board`, `machine PriceFetch`, `type Watch`, `Watch.follow`, `await_stop` and `await_completion`, about 40 lines. Line: `work catch PriceBoard.collect(context.products, context.suppliers) {`.
2. **Principle 1: a failure can be dropped.** `Tasks.first([Watch.Stop, Watch.Completion], 2i, (watch) => Watch.follow(watch, fetch));` throws away a `Result<Unit, Array<MachineEnded>>` with no error, because [bindings.block.drop] lets any call with effects stand alone. Binding it with `let` would be an unused name, so dropping it is the only form.
3. **Principle 1: a placeholder value in the machine context.** `return FetchContext { products, suppliers, report: PriceReport { prices: [] } };`. Reading `ended.context.report` in a state other than `Done` compiles.
4. **Principles 4 and 6: long nested types are spelled out.** `fn Answer.of(request: QuoteRequest, priced: Result<Result<Decimal, SupplierFailure>, TimedOut>) -> Answer`. There are no aliases ([types.alias.none]), and this is the type that `catch Tasks.within(..., () => catch ...)` gives.
5. **Principle 4: test behaviour depends on hidden scheduling.** Under `fake_tasks()`, `[Watch.Stop, Watch.Completion]` works and the reverse order doesn't, although in production the order has no meaning.
6. **Principle 8: grouping costs.** `ProductPrice.of` scans every answer for each product (`Array.filter_map(answers, ...)` twice), because the `Map` functions are Open ([prelude.map.functions]).
7. **Principle 9: the comma rule pushes values into `let`.** A multi-line argument such as `with fake_suppliers([ ... ]);` needs the whole argument list broken over lines ([lexical.comma.breaking]), so every test binds `let listings = [...]` and `let expected = ...` first.

## Mistakes to prevent

| Mistake | Result in this program | Rules |
|---|---|---|
| A task that keeps running after it's no longer needed | Impossible to write for timeouts and scope ends: no task outlives `Tasks.all` or `Tasks.within`, and a timeout cancels the work. For a cancel from the user, the stop works only through the machine. It depends on unclear items 2.2 and 2.3. | [tasks.scope.no_outlive], [tasks.scope.no_handles], [tasks.within.form], [machines.leave.cancel], [tasks.cancel.scope] |
| A failure that is lost | Neither, in part. An unhandled failure is a compile error, a function value must turn failures into data, and a `match` must cover every `SupplierFailure` and `TimedOut`. But data that holds a failure can still be dropped: the whole result of a call (`Tasks.first(...);`), or a failure ignored with `Result.Err { ... }` (`price_from` maps every `HttpFailure` to `Unavailable`). | [failures.try.marked], [failures.lambda.no_fail], [matching.coverage.complete]; gaps from [bindings.block.drop] and [matching.coverage.ignored_fields] |
| Two tasks changing the same data | Impossible to write: values are immutable, tasks have separate memory, and they share state only through a machine. | [types.value.immutable], [tasks.memory.separate], [tasks.share.machines] |

Also from the benchmark: leaving out the limit of five requests is a compile error ([tasks.limit.required]). Leaving out the two-second timeout is neither: nothing forces a call to `Suppliers.price` to go through `Tasks.within`.
