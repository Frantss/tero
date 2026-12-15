# 12. Failures

Status: Draft.

This chapter defines failing, the forms that mark and handle failures, and how failures differ from absence and defects. Capabilities, the other kind of effect, are in chapter 11.

## 12.1 Outcomes

Status: Approved.

[failures.outcome.failure] **Approved.** Failing is an effect. A failure carries a value that says why. A failing operation never returns: it ends the function.

[failures.outcome.absence] **Approved.** Absence isn't an effect. A missing value is normal and is an Option (chapter 6). There is no null.

[failures.outcome.defect] **Approved.** A defect is a bug or exhausted resources. It isn't an effect and isn't in signatures. It stops the program (12.12).

*Note:* how capabilities and failures compare:

| | Capability | Failure |
|---|---|---|
| Listed in the signature | yes | yes |
| Operation returns | exactly once | never |
| Meaning comes from | a handler the code puts in place | the language: it ends the function |
| Handled by | handlers code writes | only `catch`, which gives a Result |
| Inside a function value | belongs to where it's written | not allowed: handled with `catch` |
| In code that runs elsewhere | not allowed | not allowed |

## 12.2 Failure types

Status: Approved.

[failures.type.sum] **Approved.** A failure is a value of a sum type (chapter 6). There is no separate declaration for failures.

[failures.type.only_sum] **Approved.** Only sum types can be failed with. A `fails` line must name only sum types, and the value after `fail` must have a sum type. Records, brands, primitives, collections and function types are compile errors there.

[failures.type.role] **Approved.** A sum type is a failure only where it appears in a `fails` line or after `fail`. Elsewhere it is ordinary data.

```tero
// Valid
type MailFailure =
  | Rejected { reason: String }
  | Unreachable;
```

```tero
// Invalid: [failures.type.only_sum]
fails String
fn check(code: String) -> Unit {
  fail code;
}
```

## 12.3 Fails lines

Status: Provisional.

```
FailsLine = "fails" Type { "," Type } .
```

See [functions.lines.position].

[failures.fails.complete] **Approved.** A function's `fails` line must list every failure type that the function can end with. Ending with a failure type that isn't listed is a compile error.

[failures.fails.used] **Provisional.** Listing a failure type that the function can't end with is a compile error. Forced by: a signature lists failures as it lists capabilities, and listing an unused capability is a compile error (chapter 11).

[failures.fails.no_union] **Approved.** A `fails` line separates types with `,`. A union (`A | B`) in a `fails` line is a compile error (12.7).

See [capabilities.handler.fails] and [functions.lines.order_in_line].

```tero
// Valid
needs Mailer
fails MailFailure
fn notify(email: Email) -> Unit {
  try Mailer.send(email);
}
```

```tero
// Invalid: [failures.fails.complete]
needs Mailer
fn notify(email: Email) -> Unit {
  try Mailer.send(email);
}
```

```tero
// Invalid: [failures.fails.no_union]
needs Archive, Mailer
fails MailFailure | StoreFailure
fn deliver(email: Email) -> Unit {
  try Mailer.send(email);
  try Archive.save(email);
}
```

## 12.4 Failing

Status: Provisional.

```
FailExpr      = "fail" Expression .
FailStatement = FailExpr ";" .
```

[failures.fail.form] **Approved.** `fail value` ends the current function with `value` as its failure. It is written as a statement, `fail value;`, or as a match arm's value.

[failures.fail.never] **Approved.** `fail value` has the type Never, so it can stand where any type is expected.

See [bindings.block.fail].

[failures.fail.unreachable] **Provisional.** A statement after `fail value;` in the same block is a compile error. Follows [bindings.block.return.last] and [matching.arm.unreachable].

```tero
// Valid
fails MailFailure
fn refuse(reason: String) -> Unit {
  fail MailFailure.Rejected { reason };
}
```

```tero
// Invalid: [failures.type.only_sum]
fails MailFailure
fn refuse(reason: String) -> Unit {
  fail reason;
}
```

```tero
// Invalid: [failures.fail.unreachable]
type Refused =
  | Declined;

fails Refused
fn stop() -> Unit {
  fail Refused.Declined;
  fail Refused.Declined;
}
```

## 12.5 Marking calls with try

Status: Provisional.

```
MarkedCall = TryExpr | CatchExpr .
TryExpr    = "try" ( Call | CatchCall ) [ "else" FunctionValue ] .
```

`Call` is defined in chapter 7, and `FunctionValue` in 7.10. `CatchCall` and `CatchExpr` are defined in 12.6. `else` is a keyword ([names.keyword.else_for]).

[failures.try.marked] **Approved.** Every call that can fail must be marked where it is made, with `try` or `catch`. An unmarked call that can fail is a compile error.

[failures.try.can_fail] **Approved.** A call can fail when it calls a function or operation that has a `fails` line, when it is `catch<...>` that leaves failures unhandled (12.6), or when it is a built-in operation that fails, such as `Tasks.within` and a machine's `send`, `wait` and `snapshot` (chapters 13 and 14). Putting in place a handler whose setup can fail is also marked (chapter 11).

[failures.try.passes_on] **Approved.** When a call marked with `try` fails, the current function fails with the same value. The value's type must be in the current function's `fails` line. Inside a `catch` block, the block receives the failure instead ([failures.catch.block]).

[failures.try.one_call] **Approved.** `try` marks the one call it stands before. A call in an argument that can fail needs its own mark.

[failures.keyword.scope] **Approved.** `try` is a mark, not a scope: it stands before one call and never before a block. `catch` is a wrapper with two forms: before one call (`catch Db.customer(id)`) or before a block (`catch { ... }`). `with` has two forms too: a statement that covers the rest of the block (`with h();`) or a block (`with h() { ... }`) ([capabilities.with.block_value]).

[failures.try.one_per_statement] **Approved.** It's a compile error for a statement to contain more than one call that can fail. Split it into several statements, or handle the calls together with a `catch` block ([failures.catch.block]). The statements inside a block that a statement holds, such as a `catch` block, are counted on their own.

```tero
// Invalid: [failures.try.one_per_statement]
return Notice {
  customer: try Db.customer(customer_id),
  invoice: try Db.invoice(invoice_id),
};
```

```tero
// Valid
let customer = try Db.customer(customer_id);
let invoice = try Db.invoice(invoice_id);
return Notice { customer, invoice };
```

[failures.try.pipe] **Approved.** In a pipe, `try` and `catch` mark the step they apply to: `|> try Step(%)`.

[failures.try.extra] **Provisional.** It's a compile error to mark a call that can't fail with `try`. This includes `try` before a `catch` that handles every failure of the call.

[failures.try.precedence] **Approved.** `try` and `catch` bind to the call right after them, tighter than any operator: `try first() + second()` means `(try first()) + second()`.

[failures.try.else] **Approved.** `try call else (error) => value` turns a failure into another before passing it on. When the call fails, the function value receives the failure and gives the failure value to pass on; `try` then fails with it. The function value can't fail ([failures.lambda.no_fail]). The enclosing `fails` line lists the new failure type, not the call's. The statement still holds one call that can fail.

```tero
// Valid
needs Sql
fails StoreFailure
fn Store.rows(query: String) -> Array<Row> {
  return try Sql.query(query) else (error) => StoreFailure.from_sql(error);
}
```

```tero
// Valid
fn amount_of(invoice: Invoice) -> Decimal {
  return invoice.amount;
}

needs InvoiceStore
fails DbFailure
fn stored_amount(id: InvoiceId) -> Decimal {
  return id
    |> try InvoiceStore.find(%)
    |> amount_of(%);
}
```

```tero
// Invalid: [failures.try.marked]
needs Mailer
fails MailFailure
fn notify(email: Email) -> Unit {
  Mailer.send(email);
}
```

```tero
// Invalid: [failures.try.one_call]
needs InvoiceStore
fails DbFailure
fn stored_amount(id: InvoiceId) -> Decimal {
  return try amount_of(InvoiceStore.find(id));
}
```

## 12.6 Handling with catch

Status: Draft.

```
CatchExpr   = CatchCall | CatchBlock .
CatchCall   = "catch" [ "<" FailureList ">" ] Call .
CatchBlock  = "catch" Block .
FailureList = Type { "|" Type } .
```

`Block` is defined in chapter 8.

[failures.handle.only_catch] **Approved.** Failures have exactly one handler, `catch`, and it is built in. Code can't write handlers for failures. A failure always ends the function that fails.

[failures.catch.result] **Approved.** `catch` before a call gives a Result. When the call returns `value`, the Result is `Result.Ok { value }`. When the call fails with `error`, the Result is `Result.Err { error }`.

[failures.catch.all] **Approved.** `catch` without a type list handles every failure of the call.

[failures.catch.error_type] **Draft.** The Result's error type is the one failure type that `catch` handles, or the union of them when it handles several. Forced by: a Result can hold a union of sum types as its failure (12.7).

[failures.catch.some] **Approved.** `catch<A>` handles only failures of type `A`. Several types are written `catch<A | B>`.

[failures.catch.rest] **Approved.** When `catch<...>` leaves failure types unhandled, those failures go on to the caller, and the line is also marked: `try catch<A> call(...)`. `try` comes before `catch`.

[failures.catch.block] **Approved.** `catch { ... }` handles the failures of every statement in the block and gives a Result. The block follows the rules of any block (chapter 8): it ends with `return value;`, or without `return` when its value is Unit ([bindings.block.unit]), and each of its statements contains at most one call that can fail.

```tero
// Valid
let outcome = catch {
  let customer = try Db.customer(customer_id);
  let invoice = try Db.invoice(invoice_id);
  return Notice { customer, invoice };
};
```

[failures.catch.unknown] **Provisional.** A type in `catch<...>` that the call can't fail with is a compile error. Same reason as [failures.try.extra].

[failures.catch.nothing] **Provisional.** It's a compile error to put `catch` before a call or block that can't fail. Machine work is the exception: it must use `catch` even when the operation can't fail ([machines.work.cant_fail]).

See [types.result.def].

[failures.result.data] **Approved.** A handled failure is ordinary data. It can be stored, sent, matched with the same patterns as any value (chapter 9), and failed with again (12.8).

See [matching.coverage.unions].

```tero
// Valid
type Outcome =
  | Sent
  | Refused { reason: String }
  | Retry;

needs Mailer
fn send_once(email: Email) -> Outcome {
  let sent = catch Mailer.send(email);
  return match sent {
    Result.Ok { ... } => Outcome.Sent,
    Result.Err { error: MailFailure.Rejected { reason } } => Outcome.Refused { reason },
    Result.Err { error: MailFailure.Unreachable } => Outcome.Retry,
  };
}
```

```tero
// Valid
type StoreFailure =
  | Missing { id: InvoiceId }
  | Locked;

effect Archive {
  fails StoreFailure
  save(email: Email) -> Unit;
}

needs Archive, Mailer
fails MailFailure, StoreFailure
fn deliver(email: Email) -> Unit {
  try Mailer.send(email);
  try Archive.save(email);
}

needs Archive, Mailer
fails StoreFailure
fn deliver_once(email: Email) -> Outcome {
  let delivered = try catch<MailFailure> deliver(email);
  return match delivered {
    Result.Ok { ... } => Outcome.Sent,
    Result.Err { error: MailFailure.Rejected { reason } } => Outcome.Refused { reason },
    Result.Err { error: MailFailure.Unreachable } => Outcome.Retry,
  };
}
```

```tero
// Invalid: [matching.coverage.complete]
needs Mailer
fn send_once(email: Email) -> Outcome {
  let sent = catch Mailer.send(email);
  return match sent {
    Result.Ok { ... } => Outcome.Sent,
    Result.Err { error: MailFailure.Rejected { reason } } => Outcome.Refused { reason },
  };
}
```

```tero
// Invalid: [failures.catch.rest]
needs Archive, Mailer
fails StoreFailure
fn deliver_once(email: Email) -> Outcome {
  let delivered = catch<MailFailure> deliver(email);
  return match delivered {
    Result.Ok { ... } => Outcome.Sent,
    Result.Err { error: MailFailure.Rejected { reason } } => Outcome.Refused { reason },
    Result.Err { error: MailFailure.Unreachable } => Outcome.Retry,
  };
}
```

## 12.7 Unions

Status: Provisional.

`UnionType` is defined in chapter 6 (6.4).

[failures.union.where] **Approved.** A union of sum types, such as `MailFailure | StoreFailure`, appears only as the error type of a Result and in the type list of `catch<...>`. A union anywhere else is a compile error.

[failures.union.members] **Approved.** Each member of a union is a sum type.

See [matching.coverage.unions].

[failures.union.identity] **Provisional.** `A | B` and `B | A` are the same type: the order of a union's members has no meaning. A union that names one type more than once is a compile error. *Note:* whether a member can be a type parameter isn't decided.

[failures.union.fail] **Provisional.** A value whose type is a union can be failed with directly, as `fail error;`, when the `fails` line lists every member. It is what `catch<A | B>` hands back.

```tero
// Valid
type PriceOutcome = {
  request: QuoteRequest,
  priced: Result<Decimal, SupplierFailure | TimedOut>,
};
```

```tero
// Invalid: [failures.union.where]
fn describe(failure: MailFailure | StoreFailure) -> Result<Unit, MailFailure | StoreFailure> {
  return Result.Err { error: failure };
}
```

## 12.8 Failing again

Status: Approved.

[failures.refail.form] **Approved.** A handled failure is failed with again by `fail error;`.

See [matching.coverage.sole_name].

```tero
// Valid
needs Mailer
fails MailFailure
fn send_or_retry(email: Email) -> Outcome {
  let sent = catch Mailer.send(email);
  return match sent {
    Result.Ok { ... } => Outcome.Sent,
    Result.Err { error: MailFailure.Rejected { ... } as rejected } => fail rejected,
    Result.Err { error: MailFailure.Unreachable } => Outcome.Retry,
  };
}
```

```tero
// Invalid: [matching.coverage.sole_name]
needs Mailer
fails MailFailure
fn send_or_retry(email: Email) -> Outcome {
  let sent = catch Mailer.send(email);
  return match sent {
    Result.Ok { ... } => Outcome.Sent,
    Result.Err { error: MailFailure.Unreachable } => Outcome.Retry,
    Result.Err { error } => fail error,
  };
}
```

## 12.9 Generic failures

Status: Provisional.

[failures.generic.param] **Approved.** A generic function can list a type parameter in its `fails` line: `fails E`.

[failures.generic.fill] **Approved.** Each use must fill `E` with a sum type. An implementation must check this when it compiles the whole program. Filling `E` with any other type is a compile error.

[failures.generic.union] **Provisional.** A use can't fill `E` with a union, and can't fill it with `Never`. The approved [failures.generic.fill] says "a sum type". Revisit Never if `map`-style helpers need it.

[failures.generic.report] **Provisional.** An implementation reports a breach of [failures.generic.fill] at the use, naming the type given for `E`. The rule is checked per use when the whole program is compiled.

```tero
// Valid
fails E
fn unwrap<T, E>(result: Result<T, E>) -> T {
  return match result {
    Result.Ok { value } => value,
    Result.Err { error } => fail error,
  };
}

fails MailFailure
fn sent_or_fail(sent: Result<Unit, MailFailure>) -> Unit {
  try unwrap(sent);
}
```

```tero
// Invalid: [failures.generic.fill]
fn label_of(label: Result<String, String>) -> Result<String, String> {
  return catch unwrap(label);
}
```

## 12.10 Function values and failures

Status: Approved.

See [expressions.function.effects].

[failures.lambda.no_fail] **Approved.** A function value can't fail. Inside a function value, every call that can fail is handled with `catch`, before the call or as a `catch` block, and the function value returns data, such as a Result. `try` or `fail` inside a function value is a compile error.

[failures.lambda.receiver] **Approved.** A call that receives a function value isn't marked because of that function value. It is marked only when the function or operation it calls can fail ([failures.try.can_fail]).

See [types.function.effects].

[failures.lambda.user_functions] **Approved.** A function written in Tero that calls a function parameter states nothing about that parameter's failures in its signature: a function value can't fail ([failures.lambda.no_fail]).

*Note:* to pass the failures of a list of Results on, a program calls `Result.all` ([prelude.result.all]) after the call that receives the function value.

```tero
// Valid
needs BusinessZone, Clock, Mailer
fails MailFailure
fn remind_all(invoices: Array<Invoice>) -> Array<Reminder> {
  let reminders = Array.map(invoices, (invoice) => catch remind(invoice));
  return try Result.all(reminders);
}
```

```tero
// Invalid: [failures.lambda.no_fail]
needs BusinessZone, Clock, Mailer
fails MailFailure
fn remind_all(invoices: Array<Invoice>) -> Array<Reminder> {
  return Array.map(invoices, (invoice) => try remind(invoice));
}
```

```tero
// Invalid: [failures.lambda.no_fail]
fails MailFailure
fn refuse_all(reasons: Array<String>) -> Array<Unit> {
  return Array.map(reasons, (reason) => fail MailFailure.Rejected { reason });
}
```

## 12.11 Code that runs elsewhere

Status: Approved.

[failures.elsewhere.none] **Approved.** Code that runs somewhere else can't fail: machine transitions, and function values, including function values that are stored and the work run by `Tasks.all`, `Tasks.first` and `Tasks.within` ([failures.lambda.no_fail]). Such code turns failures into data with `catch`.

[failures.elsewhere.machine] **Approved.** A machine can't fail. Its work always uses `catch` (chapter 13).

See [tasks.within.caller].

[failures.elsewhere.cleanup] **Approved.** A handler's cleanup block can't fail (chapter 11).

```tero
// Valid
needs Clock, Suppliers, Tasks
fn price_in_time(request: QuoteRequest) -> Result<Result<Decimal, SupplierFailure>, TimedOut> {
  return catch Tasks.within(Duration.seconds(2i), () => catch Suppliers.price(request.product, request.supplier));
}

needs Suppliers, Tasks
fn fastest_price(product: ProductId, suppliers: Array<SupplierId>) -> Result<Decimal, Array<SupplierFailure>> {
  return Tasks.first(suppliers, 3i, (supplier) => catch Suppliers.price(product, supplier));
}
```

```tero
// Invalid: [failures.lambda.no_fail]
needs Suppliers, Tasks
fn all_prices(product: ProductId, suppliers: Array<SupplierId>) -> Array<Decimal> {
  return Tasks.all(suppliers, 3i, (supplier) => try Suppliers.price(product, supplier));
}
```

## 12.12 Defects

Status: Provisional.

See [memory.defect.definition] and [memory.defect.unhandled].

[failures.defect.list] **Provisional.** The run-time conditions that are defects are: an Int or Decimal operation that overflows, a division by zero, a stack that runs out ([functions.recursion.stack]), a program that waits for ever ([host.run.stalled]), a duration with calendar units where an exact one is needed ([host.clock.exact_duration]), a limit below 1 ([tasks.limit.below_one]), NaN or infinity reaching text, and a call to `Never.unreachable` ([memory.defect.explicit]). Chapter 15 lists the rest.

```tero
// Valid
fn next_count(count: Int) -> Int {
  return count + 1i;
}
```

*Note:* `next_count(9_223_372_036_854_775_807i)` overflows, and that is a defect.

## 12.13 Built-in failure types

Status: Approved.

[failures.builtin.types] **Approved.** The prelude declares three failure types:

```tero
type TimedOut =
  | After { limit: Duration };

type MachineEnded =
  | Ended;

type TemporalFailure =
  | InvalidText { text: String }
  | UnknownTimeZone { name: String };
```

[failures.builtin.timed_out] **Approved.** `Tasks.within` fails with `TimedOut` when its time limit passes (chapter 14).

See [machines.ops.ended].

[failures.builtin.temporal] **Approved.** The `from` functions of the time types fail with `TemporalFailure`: `InvalidText` when the text can't be read, and `UnknownTimeZone` when it names a zone that the zone rules don't hold (chapter 17, [prelude.time.from]). Other misuse of the time types is a defect ([prelude.time.defect]).

The examples use the machine `Outbox` of chapter 13.

```tero
// Valid
needs Outbox
fails MachineEnded
fn confirm_later(outbox: Address<Outbox>, email: Email) -> Unit {
  try Outbox.send(outbox, OutboxEvent.Queue { email });
}
```

```tero
// Invalid: [failures.fails.complete]
needs Outbox
fn confirm_later(outbox: Address<Outbox>, email: Email) -> Unit {
  try Outbox.send(outbox, OutboxEvent.Queue { email });
}
```

The following calls to `String.length` can't fail. Neither mark is allowed ([failures.try.extra], [failures.catch.nothing]).

```tero
// Invalid: [failures.try.extra]
fn name_length(name: String) -> Int {
  return try String.length(name);
}
```

```tero
// Invalid: [failures.catch.nothing]
fn name_length(name: String) -> Result<Int, DbFailure> {
  return catch String.length(name);
}
```
