# Benchmark 4, Order workflow: gaps

Program: `orders/` (domain: types, `Payments` port, `OrderWorkflow` machine), `payments/` (HTTP adapter for `Payments`), `shop/` (`main`, HTTP routes, `OrderBook` machine that maps order IDs to workflow addresses). 197 non-blank lines without `project.tero` and `mod.tero` files. Tests: `orders/bank_test.tero` (fake bank world, fake `Payments` handler, helpers) and `orders/workflow_test.tero` (5 tests, 3 suites, 2 property checks).

## 1. Missing forms

1. **Reading a machine without an event.** `ask` needs an event, and `wait` needs a final state. Nothing reads the current snapshot of a running machine. `OrderBook` and the fake `Bank` have a `Look` event that every state handles with `stay` only so that code can read the context. For the same reason the shop has no `GET /orders/{id}`: adding it means a `Look` event in `OrderEvent`, handled in every state.
2. **A Unit body that ends with a branch that can fail.** A Unit block ends without `return` ([bindings.block.unit]), and a `match` can't stand alone as a statement ([bindings.block.drop]). So a Unit function or Unit operation can't end with "on this case, fail". Workarounds: `Payments.charge` returns a `Receipt` instead of Unit, and the test helpers `advance` and `send_each` return the address they were given.
3. **Creating and registering a machine in one step.** A machine can't start another machine ([machines.work.machines] is Open), so `OrderBook` can't own the creation of workflows. `create` starts the workflow first and then asks the book to add it. When the ID is a duplicate, the new workflow is left in `Created` until the `run()` region ends.
4. **Shared test setup.** Setup is only `with` lines ([host.test.forms]), and a function can't put handlers in place for its caller. Every test and suite case repeats the same four lines (`Bank.run()`, `Bank.start()`, `fake_payments`, `OrderWorkflow.run()`).
5. **Named constants.** There is no top-level value form. The retry count `3i` and the delay `Duration.seconds(30i)` are written inline. A zero-parameter function would work, but tests would then hide the numbers they depend on.
6. **Host module path and host types.** [host.capability.module] and [host.boundary.formats] are Open. I assumed one standard module `"@tero/host"` that holds `Clock`, `Http`, `Request`, `Response`, `HttpFailure` and the `native_` handlers.
7. **What a test does with a failure that isn't `ExpectFailure`.** Tests write `try OrderWorkflow.ask(...)`, which can fail with `OrderRejection` or `MachineEnded`. A test has no `fails` line, and chapter 18 doesn't say that such a failure fails the test. I assumed it does.

## 2. Unclear or conflicting rules

1. **[host.test.settle] and [machines.ask].** `ask` returns the snapshot "after the transition", and settling happens "before it returns". It isn't clear whether the asked event is handled before or after the queued work is finished. The suite case `RefusesEvent([OrderEvent.Pay], OrderEvent.Pay, OrderRejection.AlreadyPaid)` assumes that the charge started by the first `Pay` finishes before the second `Pay` is handled. If not, the answer is `PaymentInProgress`.
2. **[machines.wait.already_ended] (Open).** The test "the order is cancelled when the bank stays down" calls `wait` after `Clock.wait` has already moved the machine to `Cancelled`. I assumed `wait` returns the final snapshot. If the retry count were wrong, `wait` would block, and the test would end only by `--timeout`, which isn't clear on failure.
3. **[machines.wait.type] (Open).** `Expect.equal(ended.state, OrderWorkflow.Cancelled)` compares the state of a final-only snapshot with a state value. With [types.subtype.none], the two types might not be the same.
4. **[machines.capability.name].** It says a machine's name is the type of its states, so I wrote `fn state_label(state: OrderWorkflow) -> String`. No example uses the name as a parameter type, and `Snapshot<OrderWorkflow>` uses it as a machine, not a state type.
5. **[machines.snapshot.form].** I matched `Snapshot { state: Bank.Up, ... }` as a record pattern. The Reference shows `Snapshot { state, context }` but doesn't say that `Snapshot` is a record type that patterns can name.
6. **[bindings.block.drop] with `catch`.** `send_each` writes `catch OrderWorkflow.send(order, event);` to ignore `MachineEnded` on purpose. The rule allows a call with effects as a statement, but it doesn't say whether a `catch`-marked call is one, or whether dropping a Result made by `catch` is allowed.
7. **[matching.as.type] with unions.** In `apply`, the error position has type `OrderRejection | MachineEnded`. An `as` name over the five `OrderRejection` variants would get the union type, which can't be a parameter type ([failures.union.where]). So I wrote one arm per rejection.
8. **[machines.ask.rejection] per machine, not per event.** `OrderBook.ask(book, OrderBookEvent.Look)` can fail with `BookRejection`, though no `Look` line rejects. `find` must handle a failure that can't happen.
9. **[modules.uses.import] and [modules.path.standard].** It isn't clear whether `uses` must list standard modules (`"@tero/host"`, `"@tero/test"`). I didn't list them.
10. **[capabilities.with.unused] (Open) and [host.test.settle].** Settling is stated "under `fake_tasks()` and `fake_clock`", so tests put `fake_tasks()` in place although nothing in the program needs `Tasks`.
11. **[capabilities.with.placement] (Open) and [host.test.check_suite].** The suite cases put `with Bank.run()` and `with OrderWorkflow.run()` inside the case, so that each case gets fresh machines. It isn't stated that `with` is allowed in a suite case, or where the `needs` line of a suite stands (I put it above `suite`).
12. **[host.test.form].** It says a test file "sees what that module's other files see". It doesn't say whether one test file sees the declarations of another test file in the same module. `workflow_test.tero` uses `Bank` and `fake_payments` from `bank_test.tero`.
13. **[capabilities.lambda.escape] and [host.entry.requests].** The function value given to `Http.serve` uses `OrderBook` and `OrderWorkflow`. The escape rule lists only the `Tasks` operations as exceptions, while [host.entry.requests] implies `Http.serve` is one too.
14. **[machines.decl.needs_exact] and `after`.** `OrderWorkflow` lists `Clock` because of `after` ([machines.after.clock]), but `Clock` has no module path ([host.capability.module]), so the machine file imports it from an assumed module.

## 3. Standard-library functions and types assumed

1. `Decimal.parse(text: String) -> Option<Decimal>`: reads a decimal number from text; `None` when the text isn't one.
2. `Map.has<K, V>(map: Map<K, V>, key: K) -> Bool`: true when the map holds the key.
3. `Map.insert<K, V>(map: Map<K, V>, key: K, value: V) -> Map<K, V>`: a new map with the key set to the value, replacing an old value.
4. `Map.get<K, V>(map: Map<K, V>, key: K) -> Option<V>`: the value for the key, if any.
5. `Array.length<T>(items: Array<T>) -> Int`: the number of items.
6. `Http.post(url: String, body: String) -> Response`, `fails HttpFailure`: sends a POST request and gives the response, whatever its status.
7. `Http.serve(port: Int, handle: (Request) => Response) -> Unit`: serves HTTP until the program stops; can't fail.
8. `type Request = { method: String, path: String, body: String }` in `"@tero/host"`: an incoming request.
9. `type Response = { status: Int, body: String }` in `"@tero/host"`: a response, used for both client and server.
10. `type HttpFailure` in `"@tero/host"`: a sum type for transport failures (matched only with `...`).
11. `native_clock() -> Clock` and `native_http() -> Http` in `"@tero/host"`: the host's real handlers ([host.entry.handler_names]).
12. `fake_clock(start: Instant) -> Clock` in `"@tero/test"`: a fake clock that starts at `start` ([host.test.fake_clock_form]).
13. `fake_tasks() -> Tasks` in `"@tero/test"`: runs work one piece at a time.
14. `Expect.equal<T>(actual: T, expected: T) -> Unit`, `fails ExpectFailure`: fails when the values differ.
15. `Expect.fails<T, E>(outcome: Result<T, E>, expected: E) -> Unit`, `fails ExpectFailure`: fails unless the outcome is `Result.Err` with the expected error.
16. `Expect.is_true(condition: Bool) -> Unit`, `fails ExpectFailure`: fails when the condition is false.

## 4. Friction

1. **Principle 2 (signatures tell the truth).** `let seen = catch OrderBook.ask(book, OrderBookEvent.Look);` must handle `BookRejection`, which `Look` never gives. The signature over-states the failures, and the reader can't tell which events can be rejected.
2. **Principle 6 (clear at a glance).** `on OrderBookEvent.Look => stay;` and `on BankEvent.ComeUp | BankEvent.Look => stay;` exist only to read the context. They are events that do nothing.
3. **Principle 6.** `fn advance(...) -> Address<OrderWorkflow>` returns the address it was given, only because a Unit body can't end with a `match`. The result type tells the reader nothing.
4. **Principle 5 (one way).** In `apply`, five `Result.Err { error: OrderRejection.X } => conflict("...")` arms stand where one arm with a name for "any rejection" would do. The union type of an `as` name blocks the shorter form.
5. **Principle 4 (each line stands on its own).** `try OrderWorkflow.ask(order, OrderEvent.Pay);` in a test also finishes the charge of an earlier event, because of settling ([host.test.settle]). The line's effect depends on hidden queue state.
6. **Principle 9 (beautiful) against [lexical.number.grouping].** `Http.serve(8_080i, ...)`: a port number must be grouped as a quantity.
7. **Principle 1 (safe by default).** `create` can orphan a started workflow on a duplicate ID (gap 1.3). The language can't make "start and register" one step.

## Mistakes to prevent

| Mistake | Result in this program | Rule |
|---|---|---|
| An event that is silently ignored in a state | Compile error. Every state that isn't final must have an unguarded `on` line for every event, and ignoring needs an explicit `stay`. This program never uses `stay` in `OrderWorkflow`: every event that a state can't take is refused with a typed reason. The shop uses `ask`, so refusals reach the HTTP client. A caller that uses `send` never sees a refusal, and the Reference allows that. | [machines.on.cover], [machines.on.explicit], [machines.reject.type], [machines.reject.who_sees] |
| A new state that existing transitions don't cover | Partly a compile error. The new state must itself handle every event ([machines.on.cover]). Code that matches states, such as `state_label`, fails to compile until it handles the new state ([matching.coverage.complete]); a new final state also breaks every match on `wait`'s snapshot ([matching.coverage.final_states]). A new event breaks every state that doesn't handle it. Neither: a new state that no transition enters, which is allowed while [machines.state.unreachable] is Open. | [machines.on.cover], [matching.coverage.complete], [matching.coverage.final_states], [machines.state.unreachable] |
| Changing state outside the machine | Impossible to write. Values and bindings are immutable, a machine's state and context change only through its own `on`, `after` and work outcomes, and code outside gets only addresses and copied snapshots. Tests can't reach transitions either. | [types.value.immutable], [bindings.let.immutable], [memory.value.mutable], [machines.target.type], [machines.snapshot.copy], [host.test.machines] |
