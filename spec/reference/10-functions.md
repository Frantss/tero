# 10. Functions

Status: Draft.

This chapter defines function declarations, the `needs` and `fails` lines, type namespaces, parameters, the function body, recursion and the entry point. Function values are in chapter 7. Capabilities and handlers are in chapter 11. Failures, `try` and `catch` are in chapter 12.

The examples assume these declarations:

```tero
type InvoiceId = brand String;

type Invoice = {
  id: InvoiceId,
  amount: Decimal,
  due_date: Date,
};

type Stage =
  | NotDue
  | Gentle
  | Firm
  | Final { sent_on: Date };

type Reminder = {
  invoice_id: InvoiceId,
  stage: Stage,
  sent_on: Date,
};

type MailFailure =
  | Rejected { reason: String }
  | Unreachable;
```

They also assume the `Clock` capability (chapter 16), a capability `BusinessZone` with the operation `current() -> TimeZone` (16.1), a capability `Mailer` with the operation `send(email: Email) -> Unit` that fails with `MailFailure`, and the functions `fn Invoice.days_overdue(invoice: Invoice, today: Date) -> Int`, `fn Stage.for_days(days: Int) -> Stage` and `fn Reminder.email(invoice: Invoice, stage: Stage) -> Email`.

## 10.1 Declarations

Status: Provisional.

```
FunctionDecl  = [ NeedsLine ] [ FailsLine ] "fn" [ pascal_name "." ] snake_name [ TypeParams ]
                "(" [ ParameterList ] ")" "->" Type Block .
```

`Type` and `TypeParams` are in chapter 6. `Block` is in chapter 8.

[functions.declaration.form] **Approved.** A function declaration starts with `fn`, then the name, the parameters in parentheses, `->`, the return type and a block.

[functions.declaration.annotated] **Approved.** A function signature is fully annotated. A program must write the type of every parameter and the return type, including `-> Unit`.

See [lexical.end.block_declaration].

[functions.declaration.no_overloading] **Approved.** There is no overloading. It's a compile error to declare two functions with the same name in one module's free functions or in one type namespace.

[functions.declaration.nested] **Provisional.** A `fn` declaration appears only at the top level of a file. A `fn` declaration inside a block is a compile error.

```tero
// Valid
fn Invoice.is_overdue(invoice: Invoice, today: Date) -> Bool {
  return Invoice.days_overdue(invoice, today) > 0i;
}
```

```tero
// Invalid: [functions.declaration.annotated]
fn Invoice.is_overdue(invoice: Invoice, today: Date) {
  return Invoice.days_overdue(invoice, today) > 0i;
}
```

```tero
// Invalid: [lexical.end.block_declaration]
fn Invoice.is_overdue(invoice: Invoice, today: Date) -> Bool {
  return Invoice.days_overdue(invoice, today) > 0i;
};
```

## 10.2 The needs and fails lines

Status: Provisional.

```
NeedsLine     = "needs" CapabilityRef { "," CapabilityRef } .
FailsLine     = "fails" Type { "," Type } .
```

`CapabilityRef` is in chapter 11. Chapters 11 and 13 use the same lines above `handler`, operations in `effect`, and `machine`.

[functions.lines.position] **Approved.** A `needs` line stands on its own line directly above a function, handler or machine declaration. A `fails` line stands on its own line directly above a function, handler or operation declaration, after the `needs` line if there is one.

[functions.lines.only_when_needed] **Approved.** Each line appears only when it has something to list. A program must not write an empty `needs` or `fails` line.

See [lexical.end.signature_lines], [capabilities.needs.complete], [capabilities.needs.used], [capabilities.tag.form], [failures.fails.complete] and [failures.fails.used].

[functions.lines.order_in_line] **Provisional.** The names of a `needs` line, and the types of a `fails` line, come in alphabetical order, and a name that is repeated in a line is a compile error. Follows the one-form and duplicate-is-error rules.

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
// Invalid: [functions.lines.position]
fails MailFailure
needs BusinessZone, Clock, Mailer
fn remind(invoice: Invoice) -> Reminder {
  let today = Clock.date(BusinessZone.current());
  let stage = Stage.for_days(Invoice.days_overdue(invoice, today));
  try Mailer.send(Reminder.email(invoice, stage));
  return Reminder { invoice_id: invoice.id, stage, sent_on: today };
}
```

```tero
// Invalid: [capabilities.needs.complete]
fn Invoice.overdue_today(invoice: Invoice, zone: TimeZone) -> Int {
  return Invoice.days_overdue(invoice, Clock.date(zone));
}
```

```tero
// Invalid: [capabilities.needs.used]
needs Clock
fn Invoice.is_overdue(invoice: Invoice, today: Date) -> Bool {
  return Invoice.days_overdue(invoice, today) > 0i;
}
```

```tero
// Invalid: [functions.lines.order_in_line]
needs Tasks, Clock
fn pause() -> Unit {
  return ();
}
```

## 10.3 Type namespaces

Status: Provisional.

[functions.namespace.declare] **Approved.** A type is also a namespace for functions. `fn Invoice.days_overdue(invoice: Invoice, today: Date) -> Int` belongs to `Invoice`.

See [expressions.call.qualified].

[functions.namespace.parameters] **Approved.** A function in a type namespace may take any parameters. It need not take a value of its type: `fn Stage.for_days(days: Int) -> Stage`.

See [expressions.call.bare] and [modules.import.type_namespace].

[functions.namespace.owner_module] **Provisional.** Only the module that declares a type may declare functions in its namespace. A function in the namespace of a type from another module, or of a prelude type such as `Array`, is a compile error.

[functions.namespace.other_kinds] **Provisional.** A capability and a machine have no `fn` namespace. A `fn` declared in the namespace of a capability or a machine is a compile error. A function in the namespace of a generic type declares its own type parameters after its name: `fn Page.first<T>(page: Page<T>) -> Option<T>`.

```tero
// Valid
fn Stage.for_days(days: Int) -> Stage {
  return match days {
    ..=0i => Stage.NotDue,
    1i..=13i => Stage.Gentle,
    14i.. => Stage.Firm,
  };
}
```

```tero
// Invalid: [functions.declaration.no_overloading]
fn Stage.for_days(days: Int) -> Stage {
  return match days {
    ..=13i => Stage.Gentle,
    14i.. => Stage.Firm,
  };
}

fn Stage.for_days(days: Int, today: Date) -> Stage {
  return match days {
    ..=29i => Stage.Firm,
    30i.. => Stage.Final { sent_on: today },
  };
}
```

## 10.4 Parameters

Status: Approved.

```
ParameterList = Parameter { "," Parameter } [ "," ] .
Parameter     = ( snake_name | "_" ) ":" Type .
```

[functions.parameter.form] **Approved.** A parameter is written `name: Type`.

[functions.parameter.required] **Approved.** Every parameter is required. There are no default parameters and no optional parameters.

[functions.parameter.no_patterns] **Approved.** A parameter is a name, never a pattern. To take a value apart, a function takes the parameter and uses `let` with a pattern (chapter 9).

See [lexical.comma.multi_line], [names.shadow.none] and [names.unused.parameter].

```tero
// Valid
fn Invoice.summary(invoice: Invoice) -> String {
  let Invoice { id, amount, ... } = invoice;
  return "{id} owes {amount}";
}
```

```tero
// Valid
fn Reminder.build(
  invoice: Invoice,
  stage: Stage,
  today: Date,
) -> Reminder {
  return Reminder { invoice_id: invoice.id, stage, sent_on: today };
}
```

```tero
// Invalid: [functions.parameter.required]
fn Invoice.is_late(invoice: Invoice, today: Date, limit: Int = 30i) -> Bool {
  return Invoice.days_overdue(invoice, today) > limit;
}
```

```tero
// Invalid: [functions.parameter.no_patterns]
fn Invoice.summary(Invoice { id, amount, ... }: Invoice) -> String {
  return "{id} owes {amount}";
}
```

## 10.5 Generic functions

Status: Provisional.

See [types.generic.params], [types.generic.noclass], [types.generic.equality] and [failures.generic.param].

```tero
// Valid
fn first<T>(items: Array<T>) -> Option<T> {
  return Array.get(items, 0i);
}
```

## 10.6 Body and return

Status: Draft.

[functions.body.block] **Approved.** A function body is a block (chapter 8). The value of its final `return` is the function's result.

[functions.body.unit] **Approved.** A function whose return type is Unit ends without `return`.

See [bindings.block.unit] and [bindings.block.fail].

[functions.body.return_type] **Draft.** The value of the final `return` must have the declared return type. Forced by [functions.declaration.annotated] and the rule that there are no implicit conversions.

```tero
// Valid
needs Mailer
fails MailFailure
fn notify(email: Email) -> Unit {
  try Mailer.send(email);
}
```

```tero
// Invalid: [bindings.block.value]
fn Invoice.is_overdue(invoice: Invoice, today: Date) -> Bool {
  let overdue = Invoice.days_overdue(invoice, today) > 0i;
}
```

## 10.7 Recursion and tail calls

Status: Draft.

[functions.recursion.allowed] **Approved.** A function may call itself, directly or through other functions.

[functions.recursion.stack] **Approved.** A call that isn't a tail call uses stack space, and a program may recurse this way. Running out of stack is a defect.

[functions.tail.guaranteed] **Approved.** A tail call uses no stack space. An implementation must guarantee this for every tail call, whatever the depth.

[functions.tail.position] **Draft.** Tail position is defined by these steps:

1. the function body is in tail position;
2. when a block is in tail position, the value of its final `return` is in tail position;
3. when a block of type Unit is in tail position, its last statement is in tail position if it's a call statement or a `match` statement ([bindings.match.statement]);
4. when a `match` is in tail position, each arm's value is in tail position.

The block of a `catch` is never in tail position ([failures.catch.block]). A call in tail position, unmarked or marked `try` ([functions.tail.marked]), is a tail call. A call marked `catch` isn't. Forced by the rules that there is no loop form, that repetition is recursion with guaranteed tail calls, that `match` is the only branching form and that a Unit block ends without `return` ([bindings.block.unit]): a recursive loop needs a call in a `match` arm, or at the end of a Unit body, to be a tail call.

[functions.tail.marked] **Provisional.** A call marked `try` in tail position is a tail call. *Note:* a call marked `catch` isn't a tail call ([functions.tail.position]).

[functions.tail.else] **Provisional.** `try call else (error) => value` in tail position is a tail call ([failures.try.else]).

[functions.tail.pipe] **Provisional.** When a pipe is in tail position, its last step is in tail position. A last step that is an unmarked call or a call marked `try` is a tail call ([expressions.pipe.steps]).

[functions.tail.handlers] **Provisional.** A call in tail position is not a tail call while a `with` of the same function is in effect, because the handler is removed and its cleanup runs after the call. Follows [functions.tail.marked], where `catch` isn't a tail call because work follows it.

[functions.tail.function_values] **Provisional.** A call through a function value is a tail call under the same conditions as a call to a named function ([functions.tail.position], [functions.tail.handlers]). The guarantee in [functions.tail.guaranteed] applies even when the two kinds of call alternate.

```tero
// Valid
fn Invoice.total(invoices: Array<Invoice>, sum: Decimal) -> Decimal {
  return match invoices {
    [first, ...rest] => Invoice.total(rest, sum + first.amount),
    [] => sum,
  };
}
```

*Note:* in the example above, `Invoice.total(rest, sum + first.amount)` is a tail call, so the function runs in constant stack space for any number of invoices.

```tero
// Valid
fn Invoice.count_large(invoices: Array<Invoice>, count: Int) -> Int {
  return match invoices {
    [first, ...rest] => rest
      |> Array.drop_while(%, (invoice) => invoice.amount < first.amount)
      |> Invoice.count_large(%, count + 1i),
    [] => count,
  };
}
```

*Note:* in the example above, the last step of the pipe, `Invoice.count_large(%, count + 1i)`, is a tail call ([functions.tail.pipe]).

## 10.8 The entry point

Status: Provisional.

See [host.entry.main], [host.entry.real_handlers], [host.entry.count], [host.entry.signature] and [host.entry.handler_names].

```tero
// Valid
fn main() -> ExitCode {
  return run_reminders();
}
```

```tero
// Invalid: [host.entry.main]
fn main(arguments: Array<String>) -> ExitCode {
  return run_reminders();
}
```

Both examples assume a free function `fn run_reminders() -> ExitCode`.