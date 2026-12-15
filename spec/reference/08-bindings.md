# 8. Bindings and blocks

Status: Open.

This chapter states how values are named with `let` and how blocks give a value. Patterns are in chapter 9, function bodies in chapter 10, `with` in chapter 11 and `fail` in chapter 12. Examples assume that the types and functions they name are declared as in chapter 6.

## 8.1 Let bindings

Status: Approved.

```
LetStatement = "let" Pattern "=" ( Expression | Block ) ";" .
```

[bindings.let.form] **Approved.** `let name = value;` names a value.

See [names.case.snake].

[bindings.let.immutable] **Approved.** A binding can't change. There's no `var`, no `mut` and no assignment.

[bindings.let.notype] **Approved.** A `let` has no type annotation. The type comes from the value. Where nothing gives the type, a typed function does: `Array.empty<Invoice>()` (chapter 6).

[bindings.let.pattern] **Approved.** `let` takes a pattern that can't fail (chapter 9): `let Invoice { id, amount, ... } = invoice;`. A pattern that can fail is a compile error.

```tero
// Valid
fn total(invoice: Invoice, tax: Decimal) -> Decimal {
  let Invoice { amount, ... } = invoice;
  let taxed = amount + tax;
  return taxed;
}
```

```tero
// Invalid: [bindings.let.immutable]
fn total(amount: Decimal, tax: Decimal) -> Decimal {
  let sum = amount;
  sum = sum + tax;
  return sum;
}
```

```tero
// Invalid: [bindings.let.notype]
fn total(amount: Decimal, tax: Decimal) -> Decimal {
  let sum: Decimal = amount + tax;
  return sum;
}
```

```tero
// Invalid: [bindings.let.pattern]
fn first_amount(amounts: Array<Decimal>) -> Decimal {
  let Option.Some { value } = Array.get(amounts, 0i);
  return value;
}
```

## 8.2 No shadowing

Status: Draft.

See [names.shadow.none], [names.scope.function_value], [names.shadow.function_value], [names.shadow.arms] and [names.shadow.top_level].

```tero
// Valid
fn overdue_ids(invoices: Array<Invoice>, today: Date) -> Array<InvoiceId> {
  return invoices
    |> Array.filter(%, (invoice) => Invoice.days_overdue(invoice, today) > 30i)
    |> Array.map(%, (invoice) => invoice.id);
}
```

```tero
// Invalid: [names.shadow.none]
fn total(amount: Decimal, tax: Decimal) -> Decimal {
  let amount = amount + tax;
  return amount;
}
```

```tero
// Invalid: [names.shadow.function_value]
fn larger_than(invoice: Invoice, invoices: Array<Invoice>) -> Array<Invoice> {
  let limit = invoice.amount;
  return Array.filter(invoices, (invoice) => invoice.amount > limit);
}
```

## 8.3 Unused names

Status: Provisional.

See [names.unused.binding] and [names.unused.parameter].

```tero
// Valid
fn amount_of(invoice: Invoice) -> Decimal {
  let Invoice { amount, ... } = invoice;
  return amount;
}
```

```tero
// Invalid: [names.unused.binding]
fn amount_of(invoice: Invoice) -> Decimal {
  let Invoice { id, amount, ... } = invoice;
  return amount;
}
```

## 8.4 Blocks

Status: Draft.

```
Block               = "{" { Statement } "}" .
Statement           = LetStatement | WithStatement | ReturnStatement | FailStatement | ExpressionStatement .
ReturnStatement     = "return" Expression ";" .
ExpressionStatement = Expression ";" .
```

`WithStatement` is in chapter 11. `FailStatement` is in chapter 12. `LetStatement` (8.1) takes a `Block` as its value, and `Arm` (9.1) and `FunctionValue` (7.10) take one as their value. `CheckStatement` (18.5) is a statement only of a test body and a suite case body.

[bindings.block.value] **Approved.** A block gives its value with `return value;` as its last statement.

[bindings.block.return.last] **Approved.** `return` can appear only as the last statement of a block. There's no early return.

[bindings.block.fail] **Approved.** A block whose last statement is `fail value;` needs no `return`.

[bindings.block.fail.type] **Draft.** A block whose last statement is `fail value;` has type `Never`. Forced by `fail` having type `Never` (chapter 12).

[bindings.block.type] **Draft.** A block that ends with `return value;` has the type of `value`. Forced by [bindings.block.value].

[bindings.block.uses] **Approved.** A block is used as a value in the value of a `let`, as a match arm's value (chapter 9) and as the body of a function value (chapter 7). A function body is a block (chapter 10).

[bindings.block.only] **Provisional.** A block can appear only where [bindings.block.uses] lists, and as the body of `catch { }` (12.6) and of `with handler() { }` (11.6). Anywhere else, such as a call argument or an operand of an operator, a block is a compile error.

[bindings.block.terminator] **Approved.** Every statement ends with `;`. A `let` whose value is a block ends with `;` after the `}`.

[bindings.block.unit] **Provisional.** A block of type `Unit` ends without `return`. This holds for every block: a function body, a match arm block, a `with` block and a function-value body. `return ();` is a compile error.

[bindings.block.drop] **Approved.** A call can stand alone as a statement only if it returns Unit. `catch` can never stand alone, because it gives a Result. To drop any other value on purpose, a program writes `let _ = value;`. Other expressions can't stand alone as statements.

[bindings.match.statement] **Approved.** A `match` whose every arm is Unit or a `fail` can stand as a statement. Its value is Unit. A block of type Unit can end with it.

[bindings.with.statement] **Provisional.** A `with` block whose type is Unit can stand as a statement: `with fake_clock(start) { ... };` (11.6).

```tero
// Valid
fails MailFailure
fn Response.require_accepted(response: Response) -> Unit {
  match response.status {
    200i..=299i => (),
    _ => fail MailFailure.Rejected { reason: response.body },
  };
}
```

[bindings.block.empty] **Provisional.** `{}` is a compile error: a block has at least one statement, and a Unit arm is written `()`. Follows [lexical.unit.literal] (`()` is the Unit value) and the `=> ()` form of this chapter.

See [names.scope.let].

```tero
// Valid
fn stage_of(invoice: Invoice, today: Date) -> Stage {
  let stage = {
    let days = Invoice.days_overdue(invoice, today);
    return Stage.for_days(days);
  };
  return stage;
}
```

```tero
// Valid
type FeeFailure =
  | Negative { amount: Decimal };

fails FeeFailure
fn fee(amount: Decimal) -> Decimal {
  return match amount < 0.0d {
    true => {
      fail FeeFailure.Negative { amount };
    },
    false => amount,
  };
}
```

```tero
// Invalid: [bindings.block.value]
fn fee(amount: Decimal) -> Decimal {
  let doubled = {
    let sum = amount + amount;
    sum;
  };
  return doubled;
}
```

```tero
// Invalid: [bindings.block.only]
fn fee(amount: Decimal) -> Decimal {
  return Decimal.abs({
    return amount;
  });
}
```

```tero
// Invalid: [bindings.block.return.last]
fn fee(amount: Decimal) -> Decimal {
  let doubled = amount + amount;
  return doubled;
  return amount;
}
```

```tero
// Invalid: [bindings.block.empty]
fn nothing() -> Unit {
}
```

## 8.5 Constants

Status: Approved.

```
ConstantDecl = "let" snake_name "=" Expression ";" .
```

[bindings.constant.form] **Approved.** `let name = value;` at the top level of a file declares a constant. It's visible in the module and can be imported like any top-level name.

[bindings.constant.value] **Approved.** A constant's value is built only from literals, constructors, other constants, calls to pure prelude functions (functions with no `needs` line), operators and string interpolation. An operator here is any operator that the expressions chapter defines on values allowed in a constant: unary and binary arithmetic, comparison and logic. Every operand, and every name in an interpolation, must itself be allowed in a constant. It's a compile error to call a user function or a capability operation in a constant's value. A value that would stop at run time, such as an `Int` overflow, is a compile error ([bindings.constant.compile_time]).

[bindings.constant.compile_time] **Approved.** An implementation works out each constant's value while compiling. A call that would fail, such as `TimeZone.from("Europe/Madird")`, is a compile error, so a constant's value needs no `try`. It's a compile error for constants to refer to each other in a cycle.

```tero
// Valid
let max_attempts = 3i;
let retry_delay = Duration.seconds(5i);
let madrid = TimeZone.from("Europe/Madrid");
```

```tero
// Invalid: [bindings.constant.value]
let today = Clock.date(madrid);
```

```tero
// Valid
let name = "Tero";
let low = -1i;
let seconds_per_hour = 60i * 60i;
let greeting = "Hello, {name}";
```

```tero
// Invalid: [bindings.constant.compile_time]
let bad = 9_223_372_036_854_775_807i + 1i;
```
