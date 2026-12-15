# 7. Expressions

Status: Open.

This chapter defines operators, calls, field access, pipes, string interpolation, function values, evaluation order and expression statements. Other chapters define the remaining forms:

- names, literals and strings: chapter 3, Lexical structure
- record values, variant values, collection values and function types: chapter 6, Types
- `let`, blocks and `return`: chapter 8, Bindings and blocks
- `match` and patterns: chapter 9, Matching
- `try`, `catch` and `fail`: chapter 12, Failures
- machine targets: chapter 13, Machines

The examples assume these declarations:

```tero
type InvoiceId = brand String;

type Invoice = {
  id: InvoiceId,
  amount: Decimal,
  due_date: Date,
  disputed: Bool,
};

type Cents = brand Int;

type MailFailure =
  | Rejected { reason: String }
  | Unreachable;
```

They also assume a function `fn Invoice.days_overdue(invoice: Invoice, today: Date) -> Int`, the `Clock` capability (chapter 16), a capability `BusinessZone` with the operation `current() -> TimeZone` (16.1), a capability `Mailer` with the operation `send(email: Email) -> Unit` that fails with `MailFailure`, and a free function `remind(invoice: Invoice) -> Reminder` that needs `BusinessZone, Clock, Mailer` and fails with `MailFailure` (chapter 10).

## 7.1 Expression forms

Status: Approved.

```
Expression    = UnaryExpr | Expression binary_op Expression | PipeExpr | FunctionValue .
UnaryExpr     = Operand | unary_op UnaryExpr .
binary_op     = "+" | "-" | "*" | "/" | "==" | "!=" | "<" | "<=" | ">" | ">=" | "and" | "or" .
unary_op      = "-" | "not" .
Operand       = Literal | snake_name | "(" Expression ")" | FieldAccess | Call | MarkedCall
              | RecordValue | VariantValue | CollectionValue | WithBlock | MatchExpr
              | FailExpr | Transition | "%" .
```

`Literal` and `snake_name` are in chapter 3. `RecordValue`, `VariantValue` and `CollectionValue` are in chapter 6. `MatchExpr` is in chapter 9. `MarkedCall` and `FailExpr` are in chapter 12. `Transition` (a machine target) is in chapter 13.

[expressions.form.value] **Approved.** Every form in the grammar above is an expression. It has a type and gives a value. This includes a `match` (chapter 9) and `fail`, whose type is Never (chapter 12). A block also has a type and gives a value, but it appears only where [bindings.block.only] allows (chapter 8).

[expressions.form.no_index] **Approved.** There is no index expression. A program reads an array item with `Array.get(items, index)`, which gives an `Option`, so reading past the end can't happen.

[expressions.form.parentheses] **Approved.** A parenthesised expression `( e )` has the value and type of `e`.

```tero
// Valid
fn first_invoice(invoices: Array<Invoice>) -> Option<Invoice> {
  return Array.get(invoices, 0i);
}
```

```tero
// Invalid: [expressions.form.no_index]
fn first_invoice(invoices: Array<Invoice>) -> Invoice {
  return invoices[0i];
}
```

## 7.2 Operators and precedence

Status: Approved.

| Operator | Operands | Result | Section |
|---|---|---|---|
| unary `-` | Int, Float, Decimal | the operand type | 7.3 |
| `+` `-` | two values of one number type, or of one brand | the operand type | 7.3 |
| `*` | two values of one number type | the operand type | 7.3 |
| `/` | `T` and `NonZero<T>`, `T` a number type | `T` | 7.3 |
| `==` `!=` | two values of one type that holds no function value | Bool | 7.4 |
| `<` `<=` `>` `>=` | two values of one ordered type ([expressions.comparison.ordering]) | Bool | 7.4 |
| `not` | Bool | Bool | 7.5 |
| `and` `or` | two Bools | Bool | 7.5 |
| `\|>` | a value and a call | the call's type | 7.8 |

[expressions.precedence.table] **Approved.** Operators bind in this order, from tightest to loosest:

| Level | Operators | Grouping |
|---|---|---|
| 1 | unary `-`, `not` | |
| 2 | `*`, `/` | left to right |
| 3 | `+`, `-` | left to right |
| 4 | `==`, `!=`, `<`, `<=`, `>`, `>=` | none |
| 5 | `and`, `or` | left to right, never mixed |
| 6 | `\|>` | left to right |

Calls, field access and literals bind tighter than every operator. `not a == b` means `(not a) == b`. `a + b |> f(%)` means `(a + b) |> f(%)`.

[expressions.precedence.associativity] **Approved.** A chain of one operator at levels 2, 3 and 5 groups from the left: `a - b - c` means `(a - b) - c`.

[expressions.precedence.chained_comparison] **Approved.** It's a compile error to chain comparison operators: `a < b < c` and `a == b == c` need parentheses.

[expressions.precedence.lambda_body] **Approved.** The body of an expression-bodied function value extends as far to the right as possible. In `(x) => x |> f(%) |> g(%)`, the whole pipe is the body.

[expressions.precedence.pipe_step] **Approved.** Because `|>` binds loosest, `a |> f(%) |> g(%) == b` reads as a step `g(%) == b`. That's a compile error, because a step must be a call ([expressions.pipe.steps]). Name the pipe's value with `let` first.

```tero
// Valid
let due = not invoice.disputed and days * 2i + grace > 30i;
```

```tero
// Invalid: [expressions.precedence.chained_comparison]
let inside = 1i < days < 30i;
```

[expressions.precedence.and_or] **Approved.** `and` and `or` have no binding strength relative to each other. See [expressions.logic.no_mixing].

## 7.3 Arithmetic

Status: Draft.

[expressions.arithmetic.operators] **Approved.** The arithmetic operators are binary `+`, `-`, `*`, `/` and unary `-`. They apply to Int, Float and Decimal.

[expressions.arithmetic.same_type] **Approved.** A program must give both operands of `+`, `-` and `*` the same type. There is no implicit conversion between number types.

[expressions.arithmetic.result_type] **Draft.** The result has the type of the operands. Forced by [expressions.arithmetic.same_type] and the rule that there are no implicit conversions.

[expressions.arithmetic.divisor] **Approved.** For `/`, a program must give the left operand a number type `T` and the divisor the type `NonZero<T>`. Division by zero is therefore a compile error. Chapter 6 defines `NonZero`.

[expressions.arithmetic.no_remainder] **Approved.** There is no remainder operator. A program computes the remainder with the function `Int.remainder(a, b)`. The `%` token means only the pipe placeholder (7.8).

See [memory.defect.overflow].

[expressions.arithmetic.negate_overflow] **Draft.** Unary `-` applied to the smallest Int is a defect. Forced by [memory.defect.overflow].

[expressions.arithmetic.float] **Provisional.** Float arithmetic is IEEE 754 binary64 arithmetic, and a Float result out of range is not a defect. Forced by the definition of Float as 64-bit IEEE and by overflow being a defect for integers only.

[expressions.arithmetic.int_division] **Approved.** Int division rounds toward zero: `-7i / 2i` is `-3i`. `Int.remainder(a, b)` has the sign of `a`: `Int.remainder(-7i, 2i)` is `-1i`. Dividing the smallest Int by `-1i` overflows, which is a defect ([memory.defect.overflow]).

See [types.decimal.precision].

[expressions.arithmetic.brand] **Approved.** `+` and `-` apply to two values of the same brand.

[expressions.arithmetic.brand_limits] **Draft.** `*`, `/` and unary `-` don't apply to brands. Forced by [expressions.arithmetic.brand], which lists only `+` and `-`.

[expressions.arithmetic.brand_inner] **Draft.** `+` and `-` on a brand need the wrapped type to support them. Forced by `+` and `-` being arithmetic on numbers.

[expressions.arithmetic.nonzero] **Provisional.** Arithmetic does not apply to `NonZero<T>`, because the result may be zero: `+`, `-`, `*`, `/` and unary `-` on it are compile errors. A program reads the value with `NonZero.value` first. Follows [types.nonzero.read] and the rule that conversions are never implicit.

[expressions.arithmetic.strings] **Approved.** Strings are joined only by interpolation (7.9). `+` on Strings is a compile error. A list of Strings is joined by a library function, `String.join(items, separator)` (chapter 17).

```tero
// Valid
fn Invoice.average(total: Decimal, count: NonZero<Decimal>) -> Decimal {
  return total / count;
}
```

```tero
// Valid
fn Cents.add(left: Cents, right: Cents) -> Cents {
  return left + right;
}
```

```tero
// Invalid: [expressions.arithmetic.divisor]
fn Invoice.average(total: Decimal, count: Decimal) -> Decimal {
  return total / count;
}
```

```tero
// Invalid: [expressions.arithmetic.same_type]
fn Invoice.raise(invoice: Invoice) -> Decimal {
  return invoice.amount + 1i;
}
```

```tero
// Invalid: [expressions.arithmetic.no_remainder]
fn week_day(days: Int) -> Int {
  return days % 7i;
}
```

```tero
// Invalid: [expressions.arithmetic.nonzero]
fn double(divisor: NonZero<Int>) -> Int {
  return divisor + divisor;
}
```

## 7.4 Comparison and equality

Status: Draft.

[expressions.comparison.operators] **Approved.** The comparison operators are `==`, `!=`, `<`, `<=`, `>` and `>=`.

[expressions.comparison.result] **Draft.** A comparison gives a Bool. Forced by the rule that a condition is matched as `true` or `false` (chapter 9).

[expressions.comparison.same_type] **Draft.** A program must give both operands of a comparison the same type. Forced by the rule that there are no implicit conversions.

[expressions.comparison.equality] **Approved.** `==` and `!=` are built in for all data, including brands. Equality compares field by field.

[expressions.comparison.variants] **Draft.** Two values of a sum type are equal only when they are the same variant and their fields are equal. Forced by [expressions.comparison.equality].

[expressions.comparison.collections] **Provisional.** `==` and `!=` on arrays, maps and sets compare content. Two arrays are equal when they have the same length and equal items at each position. Two maps are equal when they have the same keys and each key has an equal value in both. Two sets are equal when they have the same items. The order in which a map or a set was built doesn't matter. Items, keys and values are compared as [expressions.comparison.equality] states, so a collection inside a collection is compared by this rule too.

```tero
// Valid
fn collections_compare() -> Bool {
  let same_rows = #{1i: "x", 2i: "y"} == #{2i: "y", 1i: "x"};
  let same_order = [1i, 2i] == [2i, 1i];
  return same_rows != same_order;
}
```

*Note:* `same_rows` is `true` and `same_order` is `false`.

[expressions.comparison.functions] **Approved.** Functions can't be compared. `==` or `!=` on a function type is a compile error.

[expressions.comparison.function_fields] **Draft.** A program must not compare two values whose type holds a function value, at any depth. Forced by [expressions.comparison.equality], which compares field by field, and [expressions.comparison.functions].

[expressions.comparison.ordering] **Approved.** `<`, `<=`, `>` and `>=` are built in for `Int`, `Float`, `Decimal`, `String`, `Instant`, `ZonedDateTime`, `DateTime`, `Date`, `Time`, `YearMonth` and `Duration`, and for two values of the same brand whose wrapped type is one of these. On any other type, or on two different brands, they're a compile error. To order other values, a program calls a function, such as a compare function for sorting.

[expressions.comparison.time_order] **Approved.** The time types are ordered as Temporal's `compare` functions order them. `Date`, `Time`, `DateTime` and `YearMonth` are ordered by their place in the calendar and the day. `Instant` is ordered by moment. `ZonedDateTime` is ordered by its moment, whatever its zone. `MonthDay` and `TimeZone` have no ordering, as Temporal has no `compare` for them. Two values at the same place in the ordering, such as two `ZonedDateTime` values at one moment in different zones, are neither `<` nor `>` each other, and both `<=` and `>=` give `true`. This holds even when `==` gives `false` ([types.equality.time]).

[expressions.comparison.duration_order] **Approved.** Durations are ordered by length, as Temporal's `Duration.compare` without a reference date, with a day as 24 hours. Ordering a duration that has years, months or weeks is a defect, unless the two durations are equal unit by unit. Two durations of the same length are at the same place in the ordering ([expressions.comparison.time_order]): for `Duration.hours(1i)` and `Duration.minutes(60i)`, `<=` gives `true` and `==` gives `false`.

[expressions.comparison.string_order] **Provisional.** Strings are ordered by code point, with no locale: the first code point that differs decides, and a String comes before every longer String that starts with it ([prelude.string.order]).

[expressions.comparison.nan] **Provisional.** On `Float`, `==`, `!=`, `<`, `<=`, `>` and `>=` follow IEEE 754: a NaN isn't `==` to any value, itself included, `!=` gives `true` when an operand is NaN, every ordering operator gives `false` when an operand is NaN, and `0.0f == -0.0f` is `true`. A sort uses `Float.compare`, which is a total order ([prelude.float.compare]).

[expressions.comparison.more_ordering] **Approved.** See [expressions.comparison.ordering].

```tero
// Valid
fn Invoice.is_large(invoice: Invoice) -> Bool {
  return invoice.amount > 1_000.0d;
}
```

```tero
// Valid
fn Invoice.has_id(invoice: Invoice, id: InvoiceId) -> Bool {
  return invoice.id == id;
}
```

```tero
// Valid
fn Invoice.is_due(invoice: Invoice, today: Date) -> Bool {
  return invoice.due_date <= today;
}
```

```tero
// Invalid: [expressions.comparison.ordering]
fn Invoice.before(first: Invoice, second: Invoice) -> Bool {
  return first < second;
}
```

```tero
// Valid
fn Invoice.compare_amount(first: Invoice, second: Invoice) -> Ordering {
  return Decimal.compare(first.amount, second.amount);
}
```

*Note:* a compare function gives an `Ordering` ([prelude.ordering.compare]).

```tero
// Invalid: [expressions.comparison.functions]
fn same_check(check: (Invoice) => Bool, other: (Invoice) => Bool) -> Bool {
  return check == other;
}
```

## 7.5 Logic

Status: Draft.

[expressions.logic.operators] **Approved.** The logic operators are `and`, `or` and `not`.

[expressions.logic.bool] **Draft.** A program must give every operand of a logic operator the type Bool. Forced by the rule that there are no implicit conversions.

[expressions.logic.no_mixing] **Approved.** It's a compile error to use `and` and `or` in one expression without parentheses that group one of them.

[expressions.logic.short_circuit] **Approved.** `and` doesn't evaluate its right operand when the left operand is `false`. `or` doesn't evaluate its right operand when the left operand is `true`.

```tero
// Valid
fn Invoice.needs_review(invoice: Invoice, large: Bool, overdue: Bool) -> Bool {
  return (large and overdue) or invoice.disputed;
}
```

```tero
// Invalid: [expressions.logic.no_mixing]
fn Invoice.needs_review(invoice: Invoice, large: Bool, overdue: Bool) -> Bool {
  return large and overdue or invoice.disputed;
}
```

## 7.6 Calls

Status: Approved.

```
Call          = [ Namespace "." ] snake_name [ TypeArgs ] "(" [ ArgumentList ] ")" .
Namespace     = pascal_name [ TypeArgs ] .
ArgumentList  = Expression { "," Expression } [ "," ] .
```

`TypeArgs` is in chapter 6.

[expressions.call.positional] **Approved.** Arguments are positional. There are no named arguments. A program must give exactly one argument for each parameter, in order (chapter 10).

[expressions.call.qualified] **Approved.** A call to a function that belongs to a type, a capability or a machine is qualified by that type, capability or machine, the same way it is declared: `Invoice.days_overdue(invoice, today)`, `Clock.instant()`. A bare call to it is a compile error.

[expressions.call.bare] **Approved.** A function that belongs to no type is a free function. A call to it uses its bare name: `remind(invoice)`. Other modules import it by name (chapter 4).

[expressions.call.no_dot_call] **Approved.** There are no dot calls on values. A `.` after a value is always field access (7.7).

See [capabilities.tag.form], [types.generic.infer], [types.generic.explicit], [lexical.comma.multi_line] and [failures.try.marked].

[expressions.call.function_value] **Approved.** A function value held in a name is called with parentheses, like a function: `check(invoice)`. A declared function's name, such as `Invoice.total`, isn't a value: where a function value is expected, a program must write one, such as `(invoice) => Invoice.total(invoice)`. Constructors aren't function values either.

```tero
// Valid
needs Clock
fn Invoice.overdue_today(invoice: Invoice, zone: TimeZone) -> Int {
  return Invoice.days_overdue(invoice, Clock.date(zone));
}
```

```tero
// Valid
needs Clock
fn Invoice.overdue_today(invoice: Invoice, zone: TimeZone) -> Int {
  return Invoice.days_overdue(
    invoice,
    Clock.date(zone),
  );
}
```

```tero
// Invalid: [expressions.call.no_dot_call]
fn Invoice.overdue_on(invoice: Invoice, today: Date) -> Int {
  return invoice.days_overdue(today);
}
```

```tero
// Invalid: [lexical.comma.one_line]
fn Invoice.overdue_on(invoice: Invoice, today: Date) -> Int {
  return Invoice.days_overdue(invoice, today,);
}
```

## 7.7 Field access

Status: Provisional.

```
FieldAccess   = Operand "." snake_name .
```

[expressions.field.record] **Approved.** `value.field` reads a field of a record value. It's a compile error when the record type has no field of that name.

[expressions.field.brand] **Approved.** `value.value` reads the wrapped value of a brand.

See [types.opaque.build].

[expressions.field.sum] **Provisional.** `value.field` on a value of a sum type is a compile error, even when every variant has the field with the same type. A program reads a variant's fields with `match`, so one form reads them, and adding a variant can't silently change what is read.

```tero
// Valid
fn Invoice.label(invoice: Invoice) -> String {
  return invoice.id.value;
}
```

```tero
// Invalid: [expressions.field.record]
fn Invoice.total(invoice: Invoice) -> Decimal {
  return invoice.total;
}
```

```tero
// Invalid: [expressions.field.sum]
type Reading =
  | Direct { amount: Decimal }
  | Credit { amount: Decimal };

fn total(reading: Reading) -> Decimal {
  return reading.amount;
}
```

## 7.8 Pipes

Status: Draft.

```
PipeExpr      = Expression "|>" PipeStep "|>" PipeStep { "|>" PipeStep } .
PipeStep      = Call | MarkedCall .
```

[expressions.pipe.steps] **Approved.** A pipe passes a value through calls, top to bottom. Each step after `|>` is a complete call, which may be marked with `try` or `catch` (chapter 12).

[expressions.pipe.two_steps] **Approved.** A pipe must have at least two steps. A single step is written as a call.

[expressions.pipe.placeholder] **Approved.** `%` marks where the value from the step before goes. A program must write `%` exactly once in each step.

[expressions.pipe.placeholder_outside] **Draft.** It's a compile error to write `%` outside a pipe step. Forced by [expressions.pipe.placeholder], which gives `%` meaning only in a step.

See [failures.try.pipe].

[expressions.pipe.placeholder_depth] **Provisional.** `%` stands only as a whole argument of the step's call, exactly once. `%` inside a nested call, a field access such as `%.id`, or a function value is a compile error.

[expressions.pipe.head] **Approved.** Any expression that binds tighter than `|>` can be the head of a pipe without parentheses (see [expressions.precedence.table]).

```tero
// Valid
fn Invoice.overdue_ids(invoices: Array<Invoice>, today: Date) -> Array<InvoiceId> {
  return invoices
    |> Array.filter(%, (invoice) => Invoice.days_overdue(invoice, today) > 30i)
    |> Array.map(%, (invoice) => invoice.id);
}
```

```tero
// Invalid: [expressions.pipe.two_steps]
fn Invoice.ids(invoices: Array<Invoice>) -> Array<InvoiceId> {
  return invoices |> Array.map(%, (invoice) => invoice.id);
}
```

```tero
// Invalid: [expressions.pipe.placeholder]
fn Invoice.ids(invoices: Array<Invoice>) -> Array<InvoiceId> {
  return invoices
    |> Array.filter(invoices, (invoice) => invoice.disputed)
    |> Array.map(%, (invoice) => invoice.id);
}
```

```tero
// Invalid: [expressions.pipe.placeholder_outside]
fn Invoice.ids(invoices: Array<Invoice>) -> Array<InvoiceId> {
  return Array.map(%, (invoice) => invoice.id);
}
```

## 7.9 String interpolation

Status: Draft.

The form of an interpolation is `interpolation` in chapter 3 (3.9). An interpolation stands inside a double-quoted or backtick string (chapter 3). `\{` writes a literal `{`.

See [lexical.interpolation.form] and [lexical.interpolation.printable].

[expressions.interpolation.other_types] **Draft.** It's a compile error to print a value of a sum type, an Option, a Result, a collection or a function. Forced by [lexical.interpolation.printable]: none of these is a primitive, a brand or a time type.

See [lexical.interpolation.text].

```tero
// Valid
fn Invoice.late_note(invoice: Invoice, days: Int) -> String {
  return "{invoice.id} is {days} days late";
}
```

```tero
// Invalid: [lexical.interpolation.form]
fn Invoice.late_note(invoice: Invoice, today: Date) -> String {
  return "{Invoice.days_overdue(invoice, today)} days late";
}
```

```tero
// Invalid: [lexical.interpolation.printable]
fn Invoice.late_note(invoice: Invoice) -> String {
  return "late: {invoice}";
}
```

## 7.10 Function values

Status: Provisional.

```
FunctionValue = "(" [ ValueParameter { "," ValueParameter } [ "," ] ] ")" "=>" ( Expression | Block ) .
ValueParameter = snake_name | "_" .
```

[expressions.function.form] **Approved.** A function value has its parameters in parentheses, always, then `=>`, then an expression or a block: `(x) => x + 1i`, `(a, b) => a + b`, `() => Clock.instant()`. A block body ends as every block ends: with `return value;`, with `fail value;`, or with no `return` when its type is Unit (chapter 8).

[expressions.function.inferred] **Approved.** The parameter types and the result type of a function value are inferred. A function value has no type annotations.

[expressions.function.inference_fails] **Provisional.** A function value's parameter types are inferred only from where it is written, never from later uses. Two sources count. The first is the context it is written in: the parameter type of the function or operation it is passed to, as in `Array.map(items, (x) => x.n)`, or the type of the field, variant, array, map or result it is written into. The second is its own body: `(x) => x + 1i` fixes `x` as `Int`. Anything after the function value doesn't count, such as a later call of a `let`-bound function value. When these sources don't fix every parameter type, it is a compile error. So `let add = (a, b) => a + b;` is a compile error, whatever follows it, and so is `let size = (box) => box.n;`: a field read alone doesn't name a type.

[expressions.function.capture] **Approved.** A function value can use the values in scope where it is written. Values are immutable, so a captured value never changes.

[expressions.function.effects] **Approved.** A function value can use capabilities. Its capabilities belong to where it is written. The body that holds the function value lists them in its own `needs` line, unless a handler for a capability is in place there. The function value uses the handlers in place where it is written, not where it is called. Passing the value through another call does not change those handlers ([capabilities.with.region]). This holds for function values given to `Tasks.all`, `Tasks.first` and `Tasks.within`. A function value can't fail: it handles every call that can fail with `catch` and returns data, such as a Result ([failures.lambda.no_fail]).

See [failures.lambda.receiver], [capabilities.lambda.escape], [capabilities.lambda.escape_check], [names.scope.function_value] and [types.function.effects].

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
// Valid
fn Invoice.long_overdue(invoices: Array<Invoice>, today: Date) -> Array<Invoice> {
  return Array.filter(
    invoices,
    (invoice) => {
      let days = Invoice.days_overdue(invoice, today);
      return days > 30i;
    },
  );
}
```

```tero
// Invalid: [expressions.function.form]
fn Invoice.ids(invoices: Array<Invoice>) -> Array<InvoiceId> {
  return Array.map(invoices, invoice => invoice.id);
}
```

```tero
// Invalid: [expressions.function.inferred]
fn Invoice.ids(invoices: Array<Invoice>) -> Array<InvoiceId> {
  return Array.map(invoices, (invoice: Invoice) => invoice.id);
}
```

```tero
// Valid
fn bump_all(counts: Array<Int>) -> Array<Int> {
  return Array.map(counts, (n) => n + 1i);
}
```

```tero
// Invalid: [expressions.function.inference_fails]
fn total() -> Int {
  let add = (a, b) => a + b;
  return add(1i, 2i);
}
```

```tero
// Invalid: [capabilities.lambda.escape]
type Job = {
  run: () => Instant,
};

needs Clock
fn Job.now() -> Job {
  return Job { run: () => Clock.instant() };
}
```

## 7.11 Evaluation order

Status: Approved.

[expressions.order.pipe] **Approved.** The steps of a pipe run top to bottom. Each step runs after the step before it gives its value.

[expressions.order.operands] **Approved.** A program evaluates the operands of a binary operator, the arguments of a call, the field values of a record or variant value, and the items of a collection value from left to right, and statements from top to bottom.

[expressions.order.failure] **Approved.** When a call marked with `try` fails, nothing after it in the statement is evaluated. The function ends at once with the failure ([failures.try.passes_on]). Inside a `catch` block, the `catch` block ends instead and gives `Result.Err` ([failures.catch.block]). When a call marked with `catch` fails, evaluation goes on with the `Result.Err` value ([failures.catch.result]).

```tero
// Valid
needs Mailer
fails MailFailure
fn notify_both(first: Email, second: Email) -> Unit {
  try Mailer.send(first);
  try Mailer.send(second);
}
```

*Note:* when the first `send` fails, the second doesn't run.

## 7.12 Expression statements

Status: Approved.

[expressions.statement.unit_call] **Approved.** A call whose result is Unit can stand as a statement, ended with `;` ([bindings.block.drop]): `try Mailer.send(email);`, `Clock.wait(Duration.seconds(1i));`.

See [bindings.block.drop] and [bindings.match.statement].

```tero
// Valid
needs Mailer
fails MailFailure
fn notify(email: Email) -> Unit {
  try Mailer.send(email);
}
```