# 18. Testing

Status: Provisional.

This chapter defines how Tero programs are tested. Rule IDs keep the `host.test` prefix they were given in chapter 16.

## 18.1 Principles and kinds

Status: Approved.

[host.test.principles] **Approved.** Tests follow these principles:

| Principle | A test is ... | It breaks the principle when ... |
|---|---|---|
| deterministic | the same on every run and every machine | its result depends on the real clock, randomness, concurrency or the network |
| isolated | independent of other tests | order, shared state or leftovers change its result |
| local | self-contained | it reaches the outside world without being an integration test |
| behaviour | about what the code does for its caller | it checks how the result is produced |
| focused | about one intention | it checks several unrelated things |
| simple | readable at a glance | you have to trace it to know what it checks |
| maintainable | cheap to update as the code changes | a legitimate change forces edits in many places |
| resilient | unaffected by unrelated changes | it can fail while its intention still holds |
| falsifiable | able to fail | it still passes with the intention broken |
| not duplicate | the only test for its intention | another test already fails for the same reason |
| not superfluous | about something this code owns | it tests the language, a library, a constant or its own fake |
| clear on failure | explicit about what failed | a failure doesn't say what differed and where |

Tests sit next to the code they test.

[host.test.kinds] **Approved.** The first version provides example tests, tests with fakes, contract tests (one suite run against a fake and a real handler), machine tests, property tests, and integration tests (tests that put real handlers in place, marked as such). Model-based tests, snapshot tests, compile-fail tests and benchmarks come later, as tools. They are designed in this order: examples and fakes, contracts, machines, properties, integration.

## 18.2 Test files and forms

Status: Approved.

```
TestDecl = [ "integration" ] "test" string_lit TestBody .
TestBody = "{" { Statement | CheckStatement } "}" .
```

`Statement` is defined in chapter 8 and `CheckStatement` in 18.5. A test body is a block whose statements may also be `check` statements ([host.test.check_placement]). A test declaration ends at its closing `}` ([lexical.end.test_declaration]). `test` and `integration` are keywords in test files ([names.keyword.test_files]).

[host.test.form] **Approved.** A test is declared with `test "name" { ... }` at the top level of a test file. A test file is any file whose name ends in `_test.tero`, in any folder of the project. It belongs to the module of its folder and sees what that module's other files see, internal declarations included. It's a compile error for a `test` declaration to appear in any other file, and for code outside test files to import a declaration from a test file. A folder that holds only test files is a test-only module: only test files can import it, which is where shared fakes and helpers go. Normal builds leave test files out; the test runner builds them with the program.

[host.test.integration] **Approved.** `integration test "name" { ... }` declares an integration test. It's an entry point like `main`, so it may put the host's real handlers in place. Integration tests run only when the run is given `--integration`.

[host.test.forms] **Approved.** The test forms are `test`, `integration test`, `suite` and `check`. There are no hooks that run around tests, no `only`, `skip` or `todo`, no tests expected to fail (a check that something fails uses `Expect.fails`), and no retries. Setup is `with` lines; cleanup is the handlers' `cleanup` blocks.

[host.test.real_handlers] **Approved.** Only entry points put the host's real handlers in place: `main` ([host.entry.handler_names]) and integration tests ([host.test.integration]). A plain test can't reach the outside world.

## 18.3 Checks

Status: Approved.

[host.test.check_required] **Approved.** It's a compile error for a test to contain no check. A check is any call that can fail with `ExpectFailure`.

[host.test.no_match] **Approved.** It's a compile error for a test body to contain `match`. A test that needs to branch is two tests.

[host.test.checks] **Approved.** Checks are ordinary functions that fail with `ExpectFailure`, marked with `try` like any call that can fail. `@tero/test` provides standard checks such as `Expect.equal`. A program defines its own checks as functions with `fails ExpectFailure`.

[host.test.no_bool_check] **Approved.** `@tero/test` has no check that takes a Bool, such as `Expect.is_true`. Its checks compare values so a failure shows them: comparison checks (`Expect.equal`, `Expect.at_most`, `Expect.at_least`, `Expect.contains`) and collection checks (`Expect.every`, `Expect.some`), which report the predicate as written and the first item that fails it.

[host.test.failure_scope] **Approved.** Inside a test, the first failed check ends the test. A run executes every test, unless `--bail n` is given, which stops the run after `n` tests have failed.

[host.test.any_failure] **Approved.** A test, a suite case and an integration test may pass on any failure with `try`; they have no `fails` line. A failure that reaches the end of a test fails it, and the report shows the failure value, as for a failed check.

## 18.4 Fakes

Status: Approved.

[host.test.fakes_replace] **Approved.** Tests provide fakes in place of the real handlers. A fake is an ordinary handler (chapter 11). A fake that records calls holds a machine's address and sends the machine events.

[host.test.fakes] **Approved.** Every standard-library capability has a standard fake in `@tero/test`, named `fake_` followed by the capability's name in snake_case, the same scheme as `native_` handlers. A fake is configured through its arguments, never through its name: `fake_clock(start)`, `fake_tasks()`, `fake_random(seed)`, `fake_env(variables, directory)`, `fake_args(arguments)`, `fake_console(input)`, `fake_fs(files)`, `fake_http(handle)` and `fake_net` ([host.net.fake]). Chapter 19 states their parameters. `fake_tasks()` runs work one piece at a time, in item order. Each standard fake comes with a contract suite in `@tero/test` that runs the same tests against the fake and the real handler.

[host.test.outcomes] **Approved.** Tests check outcomes, never calls. A fake models the part of the world its capability affects. A capability that can read back what was written, such as a store, is checked through its own operations. A capability that can't, such as a mailer, is checked through a test-only capability that reads the fake world, such as an inbox. `@tero/test` has no call recorder.

```tero
// Valid
from "@tero/test" import { Expect };

test "the customer receives one reminder" {
  with MailWorld.run();
  let world = MailWorld.start();
  with fake_mailer(world);
  with fake_inbox(world);
  try Reminders.send(late_invoice);
  let received = Inbox.received(late_invoice.customer_email);
  try Expect.equal(Array.length(received), 1i);
}
```

[host.test.fake_clock] **Approved.** A test can provide a fake `Clock`. The fake drives `Clock.wait`, machine timers and the limits of `Tasks.within`, because they all wait through the `Clock` handler in place.

[host.test.fake_clock_form] **Approved.** Under `fake_clock(start)`, `Clock.wait(duration)` moves the fake time forward by the duration at once, and machine timers and `Tasks.within` limits that come due fire in order of their due time. A test advances time with the same `Clock.wait` call the program uses.

## 18.5 Suites

Status: Provisional.

```
SuiteDecl      = [ NeedsLine ] "suite" pascal_name [ "(" ParameterList ")" ] "{" { SuiteCase } "}" .
SuiteCase      = string_lit TestBody .
CheckStatement = "check" pascal_name [ "(" CheckArgument { "," CheckArgument } [ "," ] ")" ] ";" .
CheckArgument  = Expression | GeneratedArgument .
```

`GeneratedArgument` is defined in 18.7. `TestBody` is defined in 18.2. `CheckStatement` is a statement only of a test body and a suite case body.

[host.test.suite] **Approved.** `suite Name { "case" { ... } ... }` declares a named group of test cases, only in test files. A suite may take parameters, `suite StageFor(days: Int, expected: Stage) { ... }`, and may have a `needs` line. Each case follows the rules of a test: it contains a check and no `match`. A suite never runs on its own.

[host.test.check_placement] **Provisional.** A `check` statement can appear only directly in a test body or a suite case body. A `check` in a nested block, such as a `with` block, is a compile error.

[host.test.suite_parameters] **Provisional.** A suite parameter that is never used is a compile error ([names.unused.parameter]). A parameter that isn't needed is written `_`.

[host.test.check_suite] **Approved.** `check Name;` or `check Name(arguments);` in a test runs every case of the suite with the handlers in place at that point. The test must provide everything in the suite's `needs`. Each case runs separately, with fresh handlers and machines. A `check` counts as a check ([host.test.check_required]). Each case is reported on its own line: `"test" > Suite(arguments) > "case"`. Suites serve three uses: the same behaviour under different conditions, contracts (the same promises against a fake and a real handler), and tables of inputs.

```tero
// Valid
from "@tero/test" import { Expect };

suite StageFor(days: Int, expected: Stage) {
  "gives the expected stage" {
    try Expect.equal(Stage.for_days(days), expected);
  }
}

test "stage thresholds" {
  check StageFor(0i, Stage.NotDue);
  check StageFor(14i, Stage.Firm);
}
```

```tero
// Invalid: [host.test.check_placement]
test "stage thresholds" {
  with fake_clock(@2026-12-14T09:00:00Z) {
    check StageFor(0i, Stage.NotDue);
  };
}
```

## 18.6 Machines

Status: Approved.

[host.test.machines] **Approved.** Machines are tested through their normal operations (`start`, `send`, `wait`, `snapshot`, `done`) and the snapshots they give. Tests have no access to transitions.

[host.test.settle] **Approved.** Under `fake_clock`, every machine `wait`, `snapshot` and `done`, and every `Clock.wait`, first lets every machine handle every event queued before it and finish every piece of work that is ready, in a fixed order; only then is the waited-for event handled or the snapshot taken. `fake_tasks()` isn't needed for settling. Under `fake_tasks()`, `Tasks.first` runs every item until it first waits or ends before it picks a winner, so item order alone can't decide the result.

## 18.7 Property tests

Status: Approved.

```
GeneratedArgument = "any" ( RangePattern | Type ) .
```

`RangePattern` is defined in chapter 9.

[host.test.property] **Approved.** A property test is a suite checked with generated arguments. `any` followed by a range pattern or a type marks a generated argument: `check StageFor(any 14i..=29i, Stage.Firm);`, `check StageLabel(any Stage);`, `check TotalsAddUp(any Array<Decimal>);`. `any` is allowed only as an argument of `check`, in test files. Plain and generated arguments can be mixed.

[host.test.generation] **Approved.** Generation is built in for data types, as equality is: numbers within the range or the type's limits, every variant of a sum type with generated fields, arrays, maps and sets of generated items, and records with generated fields. A type that can't be generated is a compile error after `any`: opaque types (only their module builds them) and types that hold function values. There is no generator library.

[host.test.property_runs] **Approved.** A run uses a fixed seed, reported on failure. `--seed n` repeats a run exactly. `--runs n` sets how many sets of arguments each property tries, 100 by default. A failure is shrunk to the smallest arguments that still fail, and those are reported.

```
FAIL reminders/stages_test.tero:52 "firm reminders" > StageFor(20i, Stage.Firm) > "gives the expected stage" seed 4185 expected Stage.Firm, got Stage.Gentle
```

## 18.8 Running tests and reports

Status: Approved.

[host.test.run] **Approved.** The test runner builds every `*_test.tero` file together with the program, runs every `test` (and, with `--integration`, every `integration test`), and reports as [host.test.report] states, with the options in [host.test.run_options].

[host.test.run_options] **Approved.** A run takes `--filter "name"` (run only matching tests), `--bail n`, `--seed n`, `--runs n`, `--timeout duration` (a limit per test), `--integration`, `--trace` and `--json`. Tests are isolated and deterministic, so an implementation may run them in parallel.

[host.test.report] **Approved.** Each failed test is reported on one line: the file and line of the failing check call, the test's name, and only the smallest part of the value that differs, with its path. Values are written in Tero literal syntax. A brand value is written as its constructor, `Code { value: 7i }` ([types.brand.build]). A value of a type that has no literal is written as a call of the `from` function of its type on its text ([prelude.time.text]), as in `Duration.from("PT1H")`, `TimeZone.from("Europe/Madrid")`, `YearMonth.from("2026-12")`, `MonthDay.from("12-14")` and `ZonedDateTime.from("2026-12-14T09:00:00+01:00[Europe/Madrid]")`. A function value is written `<function>`. A failed `Expect.every` or `Expect.some` writes `expected` as the predicate argument as written at the `Expect.every` or `Expect.some` call, `actual` as the first item for which the predicate gave `false`, and the path as that item's index, such as `[1]`. An `Expect.some` over an empty array has no such item, so it writes `actual` as `[]` and the path as `""`. The run ends with one summary line. The failing check call is the outermost one: the check call in the test body, or in the suite case body, that failed. When that check is program-defined and fails through a check it calls, the report still gives the file and line of the outermost call, not of the check called inside the program-defined check. `--trace` adds the chain of check calls, each with its file and line, from the outermost call through every program-defined check down to the underlying failing check. `--json` prints the same fields (`file`, `line`, `test`, `path`, `expected`, `actual`), one object per failure, with `file` and `line` those of the outermost check call. Only test reports can show records and variants this way; programs can't print them.

```
FAIL billing/invoices/invoice_test.tero:31 "totals include every line" lines[2].amount: expected 12.50d, got 12.00d
FAIL reminders/stages_test.tero:12 "an invoice 20 days late gets a firm reminder" expected Stage.Firm, got Stage.Gentle
2 failed, 41 passed
```

## 18.9 Standard checks

Status: Provisional.

```tero
type ExpectFailure =
  | Mismatch { path: String, expected: String, actual: String };
```

| Function | Meaning | Tier |
|---|---|---|
| `fails ExpectFailure fn Expect.equal<T>(actual: T, expected: T) -> Unit` | fails when `actual` isn't equal to `expected` | Core |
| `fails ExpectFailure fn Expect.not_equal<T>(actual: T, expected: T) -> Unit` | fails when `actual` is equal to `expected` | Core |
| `fails ExpectFailure fn Expect.at_most<T>(actual: T, limit: T) -> Unit` | fails when `actual` is greater than `limit` | Core |
| `fails ExpectFailure fn Expect.at_least<T>(actual: T, limit: T) -> Unit` | fails when `actual` is less than `limit` | Core |
| `fails ExpectFailure fn Expect.contains<T>(items: Array<T>, item: T) -> Unit` | fails when no item of `items` is equal to `item` | Core |
| `fails ExpectFailure fn Expect.every<T>(items: Array<T>, test: (T) => Bool) -> Unit` | fails on the first item for which `test` gives `false` | Core |
| `fails ExpectFailure fn Expect.some<T>(items: Array<T>, test: (T) => Bool) -> Unit` | fails when `test` gives `false` for every item | Core |
| `fails ExpectFailure fn Expect.ok<T, E>(result: Result<T, E>) -> T` | the value of a `Result.Ok`; fails on `Result.Err` | Core |
| `fails ExpectFailure fn Expect.err<T, E>(result: Result<T, E>) -> E` | the error of a `Result.Err`; fails on `Result.Ok` | Core |
| `fails ExpectFailure fn Expect.fails<T, E>(result: Result<T, E>, expected: E) -> Unit` | fails unless `result` is `Result.Err` with an error equal to `expected` | Core |
| `fails ExpectFailure fn Expect.some_value<T>(option: Option<T>) -> T` | the value of an `Option.Some`; fails on `Option.None` | Core |
| `fails ExpectFailure fn Expect.none<T>(option: Option<T>) -> Unit` | fails on `Option.Some` | Core |

[host.test.expect_failure] **Provisional.** `"@tero/test"` declares `ExpectFailure` above. A check fails with `ExpectFailure.Mismatch`. `expected` and `actual` hold the values as Tero literal text ([host.test.report]). `path` is the path from the checked value to the smallest part that differs, such as `lines[2].amount`, or `""` when the whole value differs. A path step into an array is the item's index, into a record or variant field is the field name, into a `Map` is the key and into a `Set` is the item. A key or an item is written as Tero literal text inside brackets, such as `["desk"]` and `["USD"]`, and never as its insertion position ([prelude.map.order], [prelude.set.order]). The step follows content equality ([expressions.comparison.collections]), so the order in which a map or a set was built doesn't change it. Steps compose, such as `lines[2].amount` or `["desk"].price`. For `Expect.every` and `Expect.some`, `expected` is the predicate argument as written at the `Expect.every` or `Expect.some` call, `actual` is the first item for which the predicate gave `false`, and `path` is the index of that item, such as `[1]`. A failed `Expect.some` over an empty array has no such item, so `actual` is `[]` and `path` is `""`.

[host.test.expect_api] **Provisional.** `"@tero/test"` declares the checks in the table above, in the namespace `Expect`. Every check takes the actual value first and the expected value, limit or test second. `Expect` is the type `opaque type Expect = {};`, declared in `"@tero/test"`. That module owns the namespace ([functions.namespace.owner_module]), so no other module can declare a function in it. The module declares no function that gives a value of `Expect`, so a program can't build one ([types.opaque.build]). No check takes or gives a value of `Expect`.

[host.test.expect_ordered] **Provisional.** `T` in `Expect.at_most` and `Expect.at_least` must be a type with built-in ordering (chapter 7). Any other type is a compile error.

The example assumes `fee` and `FeeFailure` from chapter 8, and a constant `late_invoices` of type `Array<Invoice>`.

```tero
// Valid
from "@tero/test" import { Expect };

test "a negative fee fails" {
  let charged = catch fee(-1.0d);
  try Expect.fails(charged, FeeFailure.Negative { amount: -1.0d });
}

test "a late invoice is past its due date" {
  let invoice = try Expect.some_value(Array.get(late_invoices, 0i));
  try Expect.at_most(invoice.due_date, @2026-12-14);
}
```

```tero
// Invalid: [host.test.expect_ordered]
from "@tero/test" import { Expect };

test "gentle comes before firm" {
  try Expect.at_most(Stage.Gentle, Stage.Firm);
}
```
