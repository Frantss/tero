# 14. Concurrency

Status: Open.

Concurrency in Tero is structured. Work runs at the same time only inside a call to the `Tasks` capability, and it ends before that call returns. Work that must outlive a call lives in a machine (chapter 13).

The examples in this chapter use these declarations:

```tero
type ProductId = brand String;

type SupplierId = brand String;

type SupplierFailure =
  | Unavailable
  | Refused { reason: String };

effect Suppliers {
  fails SupplierFailure
  price(product: ProductId, supplier: SupplierId) -> Decimal;
}

type QuoteRequest = {
  product: ProductId,
  supplier: SupplierId,
};

type QuoteOutcome = {
  request: QuoteRequest,
  priced: Result<Result<Decimal, SupplierFailure>, TimedOut>,
};

needs Suppliers
fails SupplierFailure
fn price_of(request: QuoteRequest) -> Decimal {
  return try Suppliers.price(request.product, request.supplier);
}

needs Clock, Tasks, Suppliers
fn quote(request: QuoteRequest) -> QuoteOutcome {
  let priced = catch Tasks.within(Duration.seconds(2i), () => catch price_of(request));
  return QuoteOutcome { request, priced };
}
```

## 14.1 The Tasks capability

Status: Open.

[tasks.capability.needs] **Approved.** Running work concurrently is a capability named `Tasks`. A function that calls an operation of `Tasks` lists `Tasks` in its `needs` line.

[tasks.capability.operations] **Approved.** `Tasks` has three operations: `Tasks.all`, `Tasks.first` and `Tasks.within`. The language has no other form that runs work concurrently.

[tasks.capability.replace] **Approved.** Code can provide `Tasks` with a handler other than the host's. A test can provide one that runs the work one piece after another.

[tasks.capability.handler_form] **Open.** How is a handler for `Tasks` written, given that its operations take function values?

[tasks.signature.exact] **Provisional.** The operations of `Tasks` have these signatures. `items` is always an Array.

```tero
effect Tasks {
  all<T, U>(items: Array<T>, limit: Int, run: (T) => U) -> Array<U>;
  first<T, U, E>(items: Array<T>, limit: Int, run: (T) => Result<U, E>) -> Result<U, Array<E>>;
  fails TimedOut
  within<T>(limit: Duration, run: () => T) -> T;
}
```

*Note:* `Tasks` is built in ([prelude.tasks.operations]); the declaration above states its signatures. The type of `limit` in `all` and `first` is `Int` until [tasks.limit.type] is decided.

See [types.function.effects].

```tero
// Valid
needs Clock, Tasks, Suppliers
fn quote_all(requests: Array<QuoteRequest>) -> Array<QuoteOutcome> {
  return Tasks.all(requests, 5i, (request) => quote(request));
}
```

```tero
// Invalid: [tasks.capability.needs]
needs Clock, Suppliers
fn quote_all(requests: Array<QuoteRequest>) -> Array<QuoteOutcome> {
  return Tasks.all(requests, 5i, (request) => quote(request));
}
```

## 14.2 Tasks.all

Status: Approved.

[tasks.all.form] **Approved.** `Tasks.all(items, limit, (item) => ...)` runs the function once for each item, with at most `limit` runs at a time.

[tasks.all.order] **Approved.** `Tasks.all` returns the results in item order, whatever order the runs end in.

```tero
// Valid
needs Clock, Tasks, Suppliers
fn quoted_requests(requests: Array<QuoteRequest>) -> Array<QuoteRequest> {
  return requests
    |> Tasks.all(%, 5i, (request) => quote(request))
    |> Array.map(%, (outcome) => outcome.request);
}
```

## 14.3 Tasks.first

Status: Open.

[tasks.first.form] **Approved.** `Tasks.first(items, limit, (item) => ...)` races the runs, with at most `limit` runs at a time. The function returns a Result. The first `Result.Ok` wins, and the other runs are cancelled. `Tasks.first` then returns that `Result.Ok`.

[tasks.first.result] **Approved.** The function given to `Tasks.first` must return a Result.

[tasks.first.all_fail] **Approved.** When every run gives `Result.Err`, `Tasks.first` returns `Result.Err` with all the errors. For a function that returns `Result<T, E>`, `Tasks.first` returns `Result<T, Array<E>>`.

[tasks.first.error_order] **Provisional.** When every run gives `Result.Err`, the errors in the array are in item order, as [tasks.all.order] gives results, whatever order the runs end in.

[tasks.first.empty] **Provisional.** When `items` is empty, `Tasks.first` returns `Result.Err` with an empty array at once and starts no run: zero runs all failed ([tasks.first.all_fail]).

```tero
// Valid
needs Tasks, Suppliers
fn fastest_price(product: ProductId, suppliers: Array<SupplierId>) -> Result<Decimal, Array<SupplierFailure>> {
  return Tasks.first(suppliers, 3i, (supplier) => catch Suppliers.price(product, supplier));
}
```

```tero
// Valid
// first_errors() gives "bad 3,bad 1,bad 2"
fn check(n: Int) -> Result<Int, String> {
  return Result.Err { error: "bad {n}" };
}

needs Tasks
fn first_errors() -> String {
  let result = Tasks.first([3i, 1i, 2i], 3i, (n) => check(n));
  return match result {
    Result.Ok { value } => "ok {value}",
    Result.Err { error } => String.join(error, ","),
  };
}
```

```tero
// Valid
// no_runs() gives Result.Err with []
fn check(n: Int) -> Result<Int, String> {
  return Result.Err { error: "bad {n}" };
}

needs Tasks
fn no_runs() -> Result<Int, Array<String>> {
  return Tasks.first([], 3i, (n) => check(n));
}
```

```tero
// Invalid: [tasks.first.result]
needs Tasks
fn any_price(suppliers: Array<SupplierId>) -> Result<Decimal, Array<SupplierFailure>> {
  return Tasks.first(suppliers, 3i, (_) => 1.0d);
}
```

## 14.4 Tasks.within and TimedOut

Status: Open.

[tasks.within.form] **Approved.** `Tasks.within(duration, () => ...)` runs the function with a time limit. When the function returns in time, `Tasks.within` returns its value. When the limit passes, the function's work is cancelled and `Tasks.within` fails with `TimedOut`.

[tasks.within.caller] **Approved.** `Tasks.within` runs its function in the caller's task. It isn't a task. Its function can't fail, the same as the functions given to `Tasks.all` and `Tasks.first` ([failures.lambda.no_fail]): it handles failures with `catch` and returns data, such as `() => catch Suppliers.price(product, supplier)`. `Tasks.within` itself fails with `TimedOut`, so a call to it is marked with `try` or `catch`. Unless the caller handles it, its `fails` line lists `TimedOut`.

See [failures.builtin.types].

[tasks.within.limit_field] **Draft.** The `limit` field of `TimedOut.After` holds the duration given to `Tasks.within`. Forced by: the field's name and type.

[tasks.within.stop_point] **Draft.** When the limit passes, the function stops at its next capability call. Forced by: cancelled work stops at its next capability call ([tasks.cancel.stop]).

[tasks.within.late_value] **Provisional.** When the function returns after the limit has passed but before any capability call stopped it, `Tasks.within` returns the value. It fails with `TimedOut` only when the work is stopped at a capability call ([tasks.within.stop_point]).

[tasks.within.clock] **Approved.** `Tasks.within` waits through the `Clock` handler in place where it's called. A function that calls it lists `Clock` in its `needs` line, with `Tasks`. The limit measures steady time ([host.clock.steady]). A fake clock drives it in tests ([host.test.fake_clock]).

See [host.clock.exact_duration].

```tero
// Valid
needs Clock, Tasks, Suppliers
fails TimedOut
fn price_in_time(request: QuoteRequest) -> Result<Decimal, SupplierFailure> {
  return try Tasks.within(Duration.seconds(2i), () => catch price_of(request));
}
```

```tero
// Valid
needs Clock, Tasks, Suppliers
fn quote(request: QuoteRequest) -> QuoteOutcome {
  let priced = catch Tasks.within(Duration.seconds(2i), () => catch price_of(request));
  return QuoteOutcome { request, priced };
}
```

```tero
// Valid
// late_sum() gives Result.Ok with the length, however long the work takes
needs Clock, Tasks
fn late_sum() -> Result<Int, TimedOut> {
  return catch Tasks.within(Duration.milliseconds(1i), () => Array.length(Array.range(0i, 1_000_000i)));
}
```

```tero
// Invalid: [tasks.within.caller]
needs Clock, Tasks, Suppliers
fails TimedOut
fn price_in_time(request: QuoteRequest) -> Result<Decimal, SupplierFailure> {
  return Tasks.within(Duration.seconds(2i), () => catch price_of(request));
}
```

```tero
// Invalid: [tasks.within.caller]
needs Clock, Tasks, Suppliers
fails SupplierFailure
fn price_in_time(request: QuoteRequest) -> Result<Decimal, SupplierFailure> {
  return try Tasks.within(Duration.seconds(2i), () => catch price_of(request));
}
```

```tero
// Invalid: [failures.lambda.no_fail]
needs Clock, Tasks, Suppliers
fails SupplierFailure, TimedOut
fn price_in_time(request: QuoteRequest) -> Decimal {
  return try Tasks.within(Duration.seconds(2i), () => try price_of(request));
}
```

## 14.5 The limit

Status: Open.

[tasks.limit.required] **Approved.** `Tasks.all` and `Tasks.first` take a limit on how many runs happen at a time. A call without a limit is a compile error. Unbounded concurrency can't be written.

[tasks.limit.type] **Open.** The limit must be positive. Its type is decided together with validation on types (types that carry a rule), which is Open.

[tasks.limit.below_one] **Provisional.** Until [tasks.limit.type] is decided, a limit below `1i` is a defect.

```tero
// Valid
needs Clock, Tasks, Suppliers
fn quote_all(requests: Array<QuoteRequest>) -> Array<QuoteOutcome> {
  return Tasks.all(requests, 5i, (request) => quote(request));
}
```

```tero
// Invalid: [tasks.limit.required]
needs Clock, Tasks, Suppliers
fn quote_all(requests: Array<QuoteRequest>) -> Array<QuoteOutcome> {
  return Tasks.all(requests, (request) => quote(request));
}
```

## 14.6 Structure

Status: Approved.

[tasks.scope.own] **Approved.** Each call to `Tasks.all`, `Tasks.first` or `Tasks.within` is its own scope. It returns only when all the work it started has ended. This includes runs that `Tasks.first` cancelled.

[tasks.scope.no_outlive] **Approved.** Work never outlives the call that started it. Work that must outlive it lives in a machine (chapter 13).

[tasks.scope.no_handles] **Approved.** There are no task handles. No form starts work and returns before the work ends.

```tero
// Valid
needs Clock, Tasks, Suppliers
fn quote_all(requests: Array<QuoteRequest>) -> Array<QuoteOutcome> {
  return Tasks.all(requests, 5i, (request) => quote(request));
}
```

*Note:* when `quote_all` returns, every run of `quote` has ended.

## 14.7 Tasks can't fail

Status: Approved.

See [failures.elsewhere.none] and [failures.lambda.no_fail].

[tasks.fail.call_unmarked] **Approved.** A call to `Tasks.all` or `Tasks.first` can't fail, so it needs no mark ([failures.try.marked]). *Note:* whether a mark on it is a compile error is [failures.try.extra].

```tero
// Valid
needs Tasks, Suppliers
fn prices(requests: Array<QuoteRequest>) -> Array<Result<Decimal, SupplierFailure>> {
  return Tasks.all(requests, 5i, (request) => catch price_of(request));
}
```

```tero
// Invalid: [failures.lambda.no_fail]
needs Tasks, Suppliers
fn prices(requests: Array<QuoteRequest>) -> Array<Decimal> {
  return Tasks.all(requests, 5i, (request) => try price_of(request));
}
```

## 14.8 Capture, memory and sharing

Status: Approved.

[tasks.capture] **Approved.** Values come into a task by capture. There are no channels.

[tasks.memory.separate] **Approved.** Tasks have separate memory. Captured values going in and results coming out are copied. A program can't observe these copies.

[tasks.share.machines] **Approved.** Tasks share state only through machines. A task sends events to a machine through its address. The machine handles them one at a time, in arrival order (chapter 13). There is no shared memory.

See [expressions.function.effects].

*Note:* these functions finish inside the call that receives them. So they can use capabilities, which function values that are stored or returned can't ([capabilities.lambda.escape]).

```tero
// Valid
type TallyEvent =
  | Add { amount: Int };

type TallyContext = {
  total: Int,
};

machine Tally() -> Machine<TallyContext, TallyEvent, Never> {
  initial {
    return TallyContext { total: 0i };
  }

  start state Counting {
    on TallyEvent.Add { amount } => stay set { total: context.total + amount };
  }
}

needs Tasks, Tally
fn add_all(tally: Address<Tally>, amounts: Array<Int>) -> Array<Result<Unit, MachineEnded>> {
  return Tasks.all(amounts, 4i, (amount) => catch Tally.send(tally, TallyEvent.Add { amount }));
}
```

```tero
// Invalid: [expressions.function.effects]
needs Clock, Tasks
fn quote_all(requests: Array<QuoteRequest>) -> Array<QuoteOutcome> {
  return Tasks.all(requests, 5i, (request) => quote(request));
}
```

## 14.9 Waiting and parallelism

Status: Approved.

See [capabilities.call.waits].

[tasks.parallel] **Approved.** An implementation may run tasks in parallel on several cores. A program can't tell whether it does.

```tero
// Valid
needs Suppliers
fails SupplierFailure
fn price_of(request: QuoteRequest) -> Decimal {
  return try Suppliers.price(request.product, request.supplier);
}
```

*Note:* `price_of` waits for `Suppliers.price` with no extra form, inside a task or not.

## 14.10 Cancellation

Status: Draft.

[tasks.cancel.scope] **Approved.** Cancelling a scope cancels every task in it.

[tasks.cancel.stop] **Approved.** A cancelled task stops at its next capability call and runs no more code.

[tasks.cancel.cleanup] **Approved.** When a handler's region ends by cancellation, the handler's `cleanup` block runs (chapter 11).

[tasks.cancel.no_form] **Draft.** User code has no form that cancels a scope. Forced by: no approved form exists. Scopes are cancelled by `Tasks.first`, by `Tasks.within`, by the cancellation of an enclosing scope, and by a machine leaving a state (chapter 13).

[tasks.cancel.outside] **Approved.** Code outside a scope cancels work through a machine (chapter 13): the work runs as a state's work, and an event that leaves the state cancels it. There are no task handles and no cancel tokens. *Note:* built-in support for cancellable work that needs less code than a machine is a future topic.

```tero
// Valid
needs Tasks, Suppliers
fn fastest_price(product: ProductId, suppliers: Array<SupplierId>) -> Result<Decimal, Array<SupplierFailure>> {
  return Tasks.first(suppliers, 3i, (supplier) => catch Suppliers.price(product, supplier));
}
```

*Note:* when one run gives `Result.Ok`, the runs still waiting on `Suppliers.price` stop and run no more code.

## 14.11 Defects

Status: Approved.

See [host.defect.request], [memory.defect.definition], [memory.defect.unhandled] and [host.entry.handler_names].

```tero
// Valid
needs Tasks
fn totals(counts: Array<Int>) -> Array<Int> {
  return Tasks.all(counts, 2i, (count) => count + 1i);
}
```

*Note:* outside a request, an Int overflow in one run of this function stops the whole program.

## 14.12 try and catch in pipes

Status: Approved.

`PipeStep` is defined in chapter 7 (7.8). The `try` and `catch` marks are in chapter 12.

See [failures.try.pipe].

```tero
// Valid
fn with_tax(priced: Result<Decimal, SupplierFailure>) -> Result<Decimal, SupplierFailure> {
  return match priced {
    Result.Ok { value } => Result.Ok { value: value + value * 0.2d },
    Result.Err { error } => Result.Err { error },
  };
}

needs Clock, Tasks, Suppliers
fails TimedOut
fn taxed_price(request: QuoteRequest) -> Result<Decimal, SupplierFailure> {
  return Duration.seconds(2i)
    |> try Tasks.within(%, () => catch price_of(request))
    |> with_tax(%);
}
```

```tero
// Invalid: [failures.try.pipe]
needs Clock, Tasks, Suppliers
fails TimedOut
fn taxed_price(request: QuoteRequest) -> Result<Decimal, SupplierFailure> {
  return try Duration.seconds(2i)
    |> Tasks.within(%, () => catch price_of(request))
    |> with_tax(%);
}
```