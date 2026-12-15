# 11. Capabilities and handlers

Status: Open.

This chapter defines capabilities, the effect declarations that name them, the handlers that give them meaning, and the forms that put handlers in place. Failing is the other kind of effect. Chapter 12 defines it.

## 11.1 Capabilities

Status: Approved.

See [host.reach.capability].

[capabilities.capability.operations] **Approved.** A capability is a named set of operations. Code that uses a capability calls its operations. That code doesn't define them. A handler defines them (11.5).

[capabilities.capability.sources] **Approved.** An effect declaration (11.2) declares a capability. A machine is also a capability (chapter 13), and so is the built-in `Tasks` (chapter 14).

See [host.reach.foreign].

## 11.2 Effect declarations

Status: Draft.

```
EffectDecl    = "effect" capability_name "{" { OperationDecl } "}" .
OperationDecl = [ FailsLine ] operation_name [ TypeParams ] "(" [ ParameterList ] ")" "->" Type ";" .
```

`capability_name` is PascalCase and `operation_name` is snake_case (chapter 5). `TypeParams` is defined in chapter 6. `ParameterList` is defined in chapter 10. `FailsLine` is defined in chapter 12.

[capabilities.effect.form] **Approved.** A capability is declared with `effect`, its name, and its operations in braces. The declaration ends at its closing `}`, with no `;`.

[capabilities.effect.operation] **Approved.** Each operation declaration ends with `;`. An operation declaration has no body.

[capabilities.effect.signature] **Draft.** An operation declaration must give the type of every parameter and the return type, including `-> Unit`. Forced by: signatures are fully annotated, and handler operations take their types from this declaration ([capabilities.handler.operation_types]).

[capabilities.effect.fails] **Approved.** An operation that can fail has a `fails` line directly above it. An operation without a `fails` line can't fail.

[capabilities.effect.only_failures] **Approved.** An effect declaration lists only failures. A program must not write a `needs` line above an effect declaration or above an operation. The capabilities that an implementation uses belong to its handler (11.5).

See [names.space.member_unique].

[capabilities.operation.generic] **Provisional.** An operation may take type parameters, written after its name as for a function: `get<T>(key: String) -> Option<T>;`. This holds for a program's own effect declarations and for the standard ones ([host.operation.generic]).

[capabilities.effect.generic] **Provisional.** An effect declaration takes no type parameters. Generic operations ([capabilities.operation.generic]) and tags (11.4) are enough.

```tero
// Valid
type MailFailure =
  | Rejected { reason: String }
  | Unreachable;

effect Mailer {
  fails MailFailure
  send(email: Email) -> Unit;
}

type DbFailure =
  | NotFound { id: InvoiceId }
  | Unreachable;

effect InvoiceStore {
  fails DbFailure
  find(id: InvoiceId) -> Invoice;
}
```

```tero
// Valid
effect Cache {
  get<T>(key: String) -> Option<T>;
}
```

```tero
// Invalid: [capabilities.effect.only_failures]
needs Postgres
effect InvoiceStore {
  find(id: InvoiceId) -> Invoice;
}
```

```tero
// Invalid: [capabilities.effect.signature]
effect InvoiceStore {
  find(id) -> Invoice;
}
```

```tero
// Invalid: [names.space.member_unique]
effect InvoiceStore {
  find(id: InvoiceId) -> Invoice;
  find(number: Int) -> Invoice;
}
```

```tero
// Invalid: [capabilities.effect.generic]
effect Store<T> {
  get() -> T;
}
```

## 11.3 Needing and calling capabilities

Status: Approved.

```
NeedsLine     = "needs" CapabilityRef { "," CapabilityRef } .
CapabilityRef = capability_name [ "<" tag_name ">" ] .
```

An operation call is a `Call` (7.6) whose namespace is a capability, with its tag if it has one: `Clock.now(zone)`, `Db<Primary>.find(id)`.

See [functions.lines.position].

[capabilities.needs.complete] **Approved.** A declaration's `needs` line must list every capability that its body uses, including machines and the capabilities of the code it calls, except those for which it puts a handler in place. Using a capability that isn't listed is a compile error.

[capabilities.needs.used] **Approved.** Listing a capability that the body doesn't use is a compile error.

[capabilities.needs.transitive] **Approved.** A body uses a capability when it calls one of the capability's operations, calls a function that needs it, puts in place a handler that needs it (11.6), or writes a function value that uses it (11.7). A use inside the region of a handler for that capability doesn't count: the handler provides it (11.6).

See [functions.lines.order_in_line].

[capabilities.call.qualified] **Approved.** An operation is called with its capability as the namespace: `Clock.instant()`. Arguments are positional. A call to a tagged capability includes the tag: `Db<Primary>.find(id)`.

See [failures.try.marked].

[capabilities.call.waits] **Approved.** A call to an operation waits until the operation returns, and other tasks keep running while it waits (chapter 14). There are no function colours: no `async` and no `await`.

```tero
// Valid
needs BusinessZone, Clock, Mailer
fails MailFailure
fn remind(invoice: Invoice) -> Reminder {
  let today = Clock.date(BusinessZone.current());
  let stage = Stage.for_days(Invoice.days_overdue(invoice, today));
  try Mailer.send(Reminder.email(invoice, stage));
  return Reminder { invoice_id: invoice.id, stage, sent_on: today };
}
```

```tero
// Invalid: [capabilities.needs.complete]
fn today(zone: TimeZone) -> Date {
  return Clock.date(zone);
}
```

```tero
// Invalid: [capabilities.needs.used]
needs Clock, Mailer
fn today(zone: TimeZone) -> Date {
  return Clock.date(zone);
}
```

## 11.4 Tagged capabilities

Status: Provisional.

[capabilities.tag.purpose] **Approved.** A capability can take a type tag. Several handlers of one capability can then be in place at once, one for each tag, such as a database tagged `Primary` and one tagged `Replica`.

[capabilities.tag.form] **Approved.** A tagged capability is written `Name<Tag>` in `needs` lines, in calls and after `for` in `with`: `Db<Primary>.find(id)`.

[capabilities.tag.listed] **Approved.** Each tagged capability is listed separately in a `needs` line. For the rules of 11.3, `Db<Primary>` and `Db<Replica>` are two capabilities.

[capabilities.tag.declare] **Approved.** A tag is an empty record type: `type Primary = {};`.

[capabilities.tag.install] **Approved.** A handler is put in place for a tag with `for` after the handler call, in both forms of `with`: `with memory_db() for Db<Primary>;` and `with memory_db() for Db<Replica> { ... };`. With setup that can fail: `with try postgres_db(url) for Db<Primary>;`. One handler can be put in place under several tags.

[capabilities.tag.one_per_with] **Provisional.** Each `with` puts a handler in place for one tag. To put the same handler in place under several tags, a program writes one `with` per tag. There's no form that names several tags at once.

[capabilities.tag.mixed] **Provisional.** A capability is either tagged or untagged, as its declaration states: one body can't need both `Db` and `Db<Primary>`. An untagged `Db` next to `Db<Primary>` invites the wrong handler.

```tero
// Valid
effect Db {
  fails DbFailure
  find(id: InvoiceId) -> Invoice;
}

needs Db<Primary>, Db<Replica>
fails DbFailure
fn compare_copies(id: InvoiceId) -> Bool {
  let primary = try Db<Primary>.find(id);
  let replica = try Db<Replica>.find(id);
  return primary == replica;
}
```

```tero
// Invalid: [capabilities.needs.complete]
needs Db<Primary>
fails DbFailure
fn read_replica(id: InvoiceId) -> Invoice {
  return try Db<Replica>.find(id);
}
```

## 11.5 Handlers

Status: Draft.

```
HandlerDecl   = [ NeedsLine ] [ FailsLine ] "handler" handler_name "(" [ ParameterList ] ")" "->" capability_name HandlerBody .
HandlerBody   = "{" { LetStatement } { OperationImpl } [ Cleanup ] "}" .
OperationImpl = operation_name "(" [ ValueParameter { "," ValueParameter } [ "," ] ] ")" Block .
Cleanup       = "cleanup" Block .
```

`handler_name` is snake_case (chapter 5). `LetStatement` and `Block` are defined in chapter 8, and `ValueParameter` in chapter 7.

The examples in this section assume a capability `Postgres` with the operations `connect(url: String) -> DbSession` and `find_invoice(session: DbSession, id: InvoiceId) -> Invoice` and `flush(session: DbSession) -> Unit`, which fail with `DbFailure`, and `close(session: DbSession) -> Unit`, which can't fail.

### Declaration

[capabilities.handler.form] **Approved.** A handler is declared with `handler`, its name, its parameters, and `->` followed by the capability it implements. The declaration ends at its closing `}`, with no `;`.

[capabilities.handler.body_order] **Approved.** A handler body has setup `let` statements first, then the operations, then an optional `cleanup` block. Any other order is a compile error.

[capabilities.handler.setup] **Approved.** The setup `let` statements run once, in order, when the handler is put in place.

[capabilities.handler.setup_statements] **Provisional.** Setup holds only `let` statements. Follows [capabilities.handler.body_order], which defines setup as `let` statements.

See [names.scope.handler_setup] and [names.scope.handler_parameter].

[capabilities.handler.needs] **Approved.** A handler may need other capabilities. Its `needs` line lists every capability that its setup, operations and cleanup use. The rules of 11.3 apply.

[capabilities.handler.not_self] **Approved.** A handler must not need the capability it implements.

[capabilities.handler.fails] **Approved.** The `fails` line above `handler` covers its setup only. Putting a handler whose setup can fail in place is marked as able to fail (11.6).

[capabilities.handler.stateless] **Approved.** A handler holds no mutable state. It can hold a machine's address, which is an immutable value, and send the machine events. A fake that records calls works this way. Its `needs` line then names the machine.

[capabilities.handler.machine_start] **Approved.** The code that puts a handler in place starts any machine the handler uses, and gives the handler the machine's address.

[capabilities.handler.machine_in_setup] **Provisional.** Handler setup can't start a machine: the code that puts the handler in place starts its machines. Follows [capabilities.handler.machine_start].

### Operations

[capabilities.handler.complete] **Draft.** A handler must implement every operation of its capability exactly once. A missing operation, an operation implemented twice, and an operation the capability doesn't declare are compile errors. Forced by: a call to the capability's operations made in the handler's region uses the handler ([capabilities.with.region]), except a call by a function value written outside the region, so each operation needs a meaning.

[capabilities.handler.operation_types] **Approved.** An operation is written without types. It takes its parameter types, its return type and its failures from the effect declaration. Writing a type on an operation's parameter or result is a compile error.

[capabilities.handler.operation_arity] **Draft.** An operation must name as many parameters as its declaration has. Forced by: [capabilities.handler.operation_types].

[capabilities.handler.parameter_names] **Provisional.** An operation's parameter names in a handler match the names of the effect declaration, in the same order, and `_` stands for one that isn't used. Follows [capabilities.handler.operation_types] (everything comes from the declaration) and the rule against silent bugs, such as swapped `from` and `to`.

[capabilities.handler.operation_body] **Draft.** An operation's body follows the rules of a function body (chapter 10): it ends with `return value;`, or with no `return` when the operation returns Unit. Forced by: an operation call behaves like an ordinary call ([capabilities.handler.returns_once]).

[capabilities.handler.operation_fails] **Approved.** An operation's body can fail only with the failures in the `fails` line of that operation's declaration.

[capabilities.handler.returns_once] **Approved.** Every operation call returns exactly once to the code that called it, like an ordinary call, unless it fails (chapter 12). There is no form to resume a caller twice, to not resume it, or to capture the rest of the caller's code.

### Cleanup

[capabilities.cleanup.runs] **Approved.** A handler's cleanup block runs once, when the handler's region ends: normally, by a failure, or by cancellation.

[capabilities.cleanup.needs] **Approved.** A cleanup block can use the capabilities that the handler needs.

[capabilities.cleanup.no_fail] **Approved.** A cleanup block can't fail. A `try` or `fail` in a cleanup block is a compile error. A call that can fail is handled with `catch`, and its Result is used or dropped with `let _ = ...;` ([bindings.block.drop]).

[capabilities.cleanup.unit] **Draft.** A cleanup block gives Unit and ends without `return`. Forced by: the approved handler form, where nothing receives a value from cleanup.

[capabilities.cleanup.only_handlers] **Approved.** A `cleanup` block exists only in handlers.

[capabilities.cleanup.setup_failed] **Provisional.** When a handler's setup fails, its cleanup block doesn't run.

[capabilities.cleanup.order] **Provisional.** When the regions of several handlers end at the same point, their cleanup blocks run in the reverse order of the `with` that put each handler in place: the handler put in place last is cleaned up first.

[capabilities.cleanup.defect] **Provisional.** The `cleanup` blocks of handlers in place don't run when a defect stops the program. Follows the choice of BACKEND.md section 11 that a stop is hard and runs no cleanups. A defect that stops one request inside the host server's boundary stays with [host.defect.response].

```tero
// Valid
needs Postgres
fails DbFailure
handler postgres_store(url: String) -> InvoiceStore {
  let session = try Postgres.connect(url);

  find(id) {
    return try Postgres.find_invoice(session, id);
  }

  cleanup {
    Postgres.close(session);
  }
}
```

```tero
// Valid
handler single_invoice_store(invoice: Invoice) -> InvoiceStore {
  let stored = invoice;

  find(id) {
    return match id == stored.id {
      true => stored,
      false => fail DbFailure.NotFound { id },
    };
  }
}
```

```tero
// Invalid: [capabilities.handler.complete]
handler empty_store() -> InvoiceStore {
}
```

```tero
// Invalid: [capabilities.handler.operation_types]
handler single_invoice_store(invoice: Invoice) -> InvoiceStore {
  let stored = invoice;

  find(id: InvoiceId) -> Invoice {
    return match id == stored.id {
      true => stored,
      false => fail DbFailure.NotFound { id },
    };
  }
}
```

```tero
// Invalid: [capabilities.handler.not_self]
needs InvoiceStore
handler cached_store() -> InvoiceStore {
  find(id) {
    return try InvoiceStore.find(id);
  }
}
```

```tero
// Invalid: [capabilities.cleanup.no_fail]
needs Postgres
fails DbFailure
handler postgres_store(url: String) -> InvoiceStore {
  let session = try Postgres.connect(url);

  find(id) {
    return try Postgres.find_invoice(session, id);
  }

  cleanup {
    try Postgres.flush(session);
  }
}
```

```tero
// Invalid: [capabilities.handler.setup_statements]
handler quiet() -> Greeter {
  with native_console();

  greet(name) {
    return ();
  }
}
```

## 11.6 Putting handlers in place

Status: Draft.

```
WithStatement = "with" [ "try" ] HandlerCall [ "for" CapabilityRef ] ";" .
WithBlock     = "with" [ "try" ] HandlerCall [ "for" CapabilityRef ] Block .
HandlerCall   = handler_name "(" [ ArgumentList ] ")" | MachineRun .
```

`MachineRun` is defined in chapter 13. `CapabilityRef` is in 11.3; after `for` it names a tagged capability (11.4). `for` is a keyword ([names.keyword.else_for]).

[capabilities.with.statement] **Approved.** `with handler(arguments);` as a statement puts the handler in place for the rest of the enclosing block.

[capabilities.with.block] **Approved.** `with handler(arguments) { ... }` puts the handler in place for that block only. The handler's cleanup block runs when the block ends.

[capabilities.with.statement_cleanup] **Draft.** For a `with` statement, the handler's cleanup block runs when the enclosing block ends. Forced by: [capabilities.cleanup.runs] and [capabilities.with.statement].

[capabilities.with.setup] **Draft.** The handler's setup runs when the `with` is reached, before any code in its region. Forced by: [capabilities.handler.setup].

[capabilities.with.region] **Approved.** The code that a `with` covers is the handler's region. Every call to the capability's operations made while the region runs uses that handler, including calls made by functions that the region calls, except a call made by a function value written outside the region, which uses the handlers in place where it was written ([expressions.function.effects]). It's a compile error for a function value to leave the region of a handler it uses, directly or through a captured function value. A function value that uses an outer handler may leave the region of an inner handler for the same capability.

[capabilities.with.provides] **Approved.** A body that puts a handler for a capability in place doesn't need that capability for uses inside the region ([capabilities.needs.transitive]).

[capabilities.with.handler_needs] **Draft.** Each capability that a handler needs must be available where the `with` is written: a handler for it is in place there, or the enclosing declaration's `needs` line lists it. The handler's setup, operations and cleanup use the handlers in place at that point. Forced by: [capabilities.handler.needs] and [capabilities.needs.transitive].

[capabilities.with.fails] **Approved.** When the handler's setup can fail, putting the handler in place is marked as able to fail. The failures go to the enclosing body (chapter 12).

[capabilities.with.fails_form] **Provisional.** Putting in place a handler whose setup can fail is written with `try` between `with` and the handler call: `with try postgres_store(url);`. `try with ...` is a compile error. `catch` can't apply to `with`; it's a compile error.

[capabilities.with.same_capability] **Provisional.** When code puts a handler in place for a capability that already has a handler in place, the inner handler replaces the outer one for the inner handler's region. Outside that region, the outer handler applies.

[capabilities.with.block_value] **Provisional.** A `with` block is an expression. It gives its block's value ([bindings.block.value]). A `with` block used as a statement ends with `;`.

[capabilities.with.placement] **Provisional.** A `with` statement can stand in every block of [bindings.block.uses]: a function body, a match arm block, a function-value body, a `with` block and a `catch` block. It can't stand in handler setup. Follows [capabilities.handler.setup_statements].

[capabilities.with.unused] **Provisional.** It's a compile error to put a handler in place when nothing in its region uses its capability. A use is a call to an operation of the capability, a call to a function or a machine that needs it, or a handler put in place in the region that needs it, where the handler in place for the capability is this one. A use after an inner `with` for the same capability belongs to the inner handler. A call through a function value written outside the region belongs to the handlers in place where it was written ([capabilities.with.region]). A handler group puts each of its handlers in place as if its lines stood at the `with` ([capabilities.group.install]), so each is checked. A handler for a capability that has no operation and that has a `cleanup` block is not checked: it exists for its cleanup ([capabilities.cleanup.runs]). Follows [names.unused.binding] and [names.unused.parameter].

```tero
// Valid
needs InvoiceStore
fails DbFailure
fn invoice_total(id: InvoiceId) -> Decimal {
  let invoice = try InvoiceStore.find(id);
  return invoice.amount;
}

fails DbFailure
fn fixture_total(invoice: Invoice) -> Decimal {
  with single_invoice_store(invoice);
  return try invoice_total(invoice.id);
}
```

```tero
// Invalid: [capabilities.needs.used]
needs InvoiceStore
fails DbFailure
fn fixture_total(invoice: Invoice) -> Decimal {
  with single_invoice_store(invoice);
  return try invoice_total(invoice.id);
}
```

```tero
// Valid
fails DbFailure
fn fixture_total(invoice: Invoice) -> Decimal {
  let total = with single_invoice_store(invoice) {
    return try invoice_total(invoice.id);
  };
  return total;
}
```

```tero
// Valid
needs Postgres
fails DbFailure
fn stored_total(url: String, id: InvoiceId) -> Decimal {
  with try postgres_store(url);
  return try invoice_total(id);
}
```

```tero
// Valid
fails MailFailure
fn send_test_mail(email: Email) -> Unit {
  with fake_mailer() {
    try Mailer.send(email);
  };
}
```

```tero
// Valid
effect Trace {}

needs Console
handler traced(label: String) -> Trace {
  cleanup {
    Console.print("end {label}");
  }
}

needs Console
fn traced_total(invoice: Invoice) -> Decimal {
  with traced("total");
  return invoice.amount;
}
```

```tero
// Invalid: [capabilities.with.unused]
fn quiet_total(invoice: Invoice) -> Decimal {
  with single_invoice_store(invoice);
  return invoice.amount;
}
```

```tero
// Invalid: [capabilities.with.unused]
fails DbFailure
fn shadowed_total(invoice: Invoice) -> Decimal {
  with single_invoice_store(invoice);
  with single_invoice_store(invoice);
  return try invoice_total(invoice.id);
}
```

```tero
// Invalid: [capabilities.with.unused]
needs Postgres
fails DbFailure
fn stored_quiet(url: String, invoice: Invoice) -> Decimal {
  with try postgres_store(url);
  return invoice.amount;
}
```

```tero
// Invalid: [capabilities.with.unused]
effect Mark {}

handler marked() -> Mark {
}

fn marked_total(invoice: Invoice) -> Decimal {
  with marked();
  return invoice.amount;
}
```

```tero
// Invalid: [capabilities.with.fails_form]
needs Postgres
fails DbFailure
fn stored_total(url: String, id: InvoiceId) -> Decimal {
  try with postgres_store(url);
  return try invoice_total(id);
}
```

```tero
// Valid
// heard() gives "ho!..."
effect Voice {
  speak(word: String) -> String;
}

handler quiet() -> Voice {
  speak(word) {
    return "{word}...";
  }
}

handler loud() -> Voice {
  speak(word) {
    return "{word}!";
  }
}

fn heard() -> String {
  with quiet();
  let say = (word) => Voice.speak(word);
  let result = with loud() {
    let shout = Voice.speak("ho");
    return say(shout);
  };
  return result;
}
```

## 11.6a Handler groups

Status: Provisional.

```
HandlerGroupDecl = [ NeedsLine ] [ FailsLine ] "handler" handler_name "(" [ ParameterList ] ")" "{" WithStatement { WithStatement } "}" .
```

[capabilities.group.form] **Approved.** A handler group is a `handler` declaration with no return capability whose body holds only `with` statements: `handler name(params) { with h1(...); with h2(...); }`. Each line puts one handler in place, written exactly as `with` is written anywhere else, including `for` tags and `try`. A group has no operations, no setup `let` lines and no cleanup of its own.

[capabilities.group.not_empty] **Provisional.** A handler group with no `with` line is a compile error.

[capabilities.group.install] **Approved.** `with name(...);` or `with name(...) { ... };` puts every handler in the group in place, in the order written, as if each `with` line stood where the group is put in place. Their cleanups run in reverse order.

[capabilities.group.try] **Approved.** A group lists the failures of its `with try` lines in its `fails` line, and the `with` that puts the group in place is marked with `try`.

[capabilities.group.needs] **Approved.** A group's `needs` line lists what its handlers need that the group doesn't provide itself, like a handler's.

The example assumes `remind` from 11.3, a handler `fixed_zone_named(name: String) -> BusinessZone` whose setup fails with `TemporalFailure`, a fake `fake_mailer() -> Mailer`, and a constant `late_invoice`.

```tero
// Valid
fails TemporalFailure
handler reminder_world(now: Instant) {
  with fake_clock(now);
  with try fixed_zone_named("Europe/Madrid");
  with fake_mailer();
}

test "a late invoice gets a firm reminder" {
  with try reminder_world(@2026-12-21T09:00:00Z);
  let reminder = try remind(late_invoice);
  try Expect.equal(reminder.stage, Stage.Firm);
}
```

```tero
// Invalid: [capabilities.group.not_empty]
handler empty_world() {
}
```

## 11.7 Function values and handlers

Status: Draft.

See [expressions.function.effects].

[capabilities.lambda.receiver] **Draft.** A function that receives a function value and calls it doesn't list the value's capabilities. Forced by: [expressions.function.effects].

[capabilities.lambda.escape] **Approved.** A function value stored in a record, a variant, a collection or a machine's context or state, or returned from a function, must use no capabilities. A generic call stores an argument, or the result of a callback, when the result type in the signature of the called function holds the type parameter of that argument or callback result inside a record, a variant, a collection or a function type. The call stores it even if the caller keeps the result only in a local binding. A result type that is that type parameter itself does not store it. The signature alone decides this, whatever the body does.

[capabilities.lambda.tasks] **Approved.** Function values run by `Tasks.all`, `Tasks.first` and `Tasks.within` aren't stored. They finish inside that call (chapter 14), so they use the handlers in place where they are written.

[capabilities.lambda.escape_check] **Approved.** Only a function value written at the place where it is stored or returned can be stored or returned. A parameter of function type can be called and passed as an argument. It's a compile error to store it, including through a generic call ([capabilities.lambda.escape]), or to return it. A generic call that gives the argument back as the type parameter itself does not store it. The caller may call the function value inside the region of each handler it uses ([capabilities.with.region]). An implementation must check this rule and [capabilities.lambda.escape] inside one function, with no whole-program analysis.

The next example uses `quote` from chapter 14.

```tero
// Valid
needs Clock, Suppliers, Tasks
fn fetch_prices(requests: Array<QuoteRequest>) -> PriceReport {
  return requests
    |> Tasks.all(%, 5i, (request) => quote(request))
    |> PriceReport.from(%);
}
```

```tero
// Invalid: [capabilities.lambda.escape]
type Job = {
  run: () => Instant,
};

needs Clock
fn make_job() -> Job {
  return Job { run: () => Clock.instant() };
}
```

```tero
// Valid
type Check = {
  applies: (Int) => Bool,
};

fn Check.above(limit: Int) -> Check {
  return Check { applies: (amount) => amount > limit };
}

fn Check.matching(amounts: Array<Int>, applies: (Int) => Bool) -> Array<Int> {
  return Array.filter(amounts, applies);
}
```

```tero
// Invalid: [capabilities.lambda.escape_check]
fn Check.from(applies: (Int) => Bool) -> Check {
  return Check { applies };
}
```

## 11.8 Entry point and host handlers

Status: Approved.

See [host.entry.main] and [host.entry.real_handlers].

[capabilities.main.fakes] **Approved.** Other code, such as tests, puts handlers written in Tero in place, such as fakes.

See [host.entry.handler_names] and [host.entry.signature].

```tero
// Valid
needs Console
fn greet() -> Unit {
  Console.print("hello");
}

fn main() -> ExitCode {
  with native_console();
  greet();
  return ExitCode.Success;
}
```

```tero
// Invalid: [host.entry.real_handlers]
fn greet_now() -> Unit {
  with native_console();
  greet();
}
```
