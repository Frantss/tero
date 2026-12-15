# 9. Matching

Status: Open.

This chapter defines `match`, patterns, guards, coverage and `let` with a pattern. Chapter 8 defines `let` and blocks. Chapter 13 defines the `on` lines and `work` arms of machines, which use the patterns of this chapter.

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

type MailFailure =
  | Rejected { reason: String }
  | Unreachable;
```

They also assume a capability `Mailer` with the operation `send(email: Email) -> Unit` that fails with `MailFailure`.

## 9.1 The match expression

Status: Provisional.

```
MatchExpr     = "match" Expression { "," Expression } "{" Arm { "," Arm } [ "," ] "}" .
Arm           = PatternRow [ Guard ] "=>" ( Expression | Block ) .
PatternRow    = Pattern { "," Pattern } .
Guard         = "when" Expression .
```

An arm's value can be a block (chapter 8, [bindings.block.only]).

[matching.match.expression] **Approved.** `match` is an expression. It gives the value of the arm that matches.

[matching.match.only_branching] **Approved.** `match` is the only branching form. There is no `if` and no conditional operator.

[matching.match.condition] **Approved.** A program branches on a condition by matching it as `true` or `false`.

[matching.match.scrutinee_literal] **Provisional.** A record value or a variant value with fields as the matched value is written in parentheses, and the form without them is a compile error. The `{` after a type name stays unambiguous, and there is one form.

```tero
// Valid
fn Invoice.size(invoice: Invoice) -> String {
  return match invoice.amount > 1_000.0d {
    true => "large",
    false => "small",
  };
}
```

```tero
// Invalid: [matching.match.scrutinee_literal]
fn paid(id: InvoiceId, amount: Decimal, due_date: Date) -> Bool {
  return match Invoice { id, amount, due_date } {
    Invoice { amount, ... } => amount > 0.0d,
  };
}
```

## 9.2 Arms

Status: Draft.

See [lexical.comma.multi_line].

[matching.arm.value] **Approved.** An arm's value is an expression. It may be a block, which ends as every block ends: with `return value;`, with `fail value;`, or with no `return` when its type is Unit (chapter 8).

[matching.arm.type] **Draft.** A program must give every arm's value the same type, except that an arm of type Never fits any type. Forced by the rule that there are no implicit conversions, and by `fail` having the type Never (chapter 12).

[matching.arm.order] **Draft.** Arms are tried top to bottom. The first arm whose patterns match and whose guard, if any, is true gives the value. Forced by [matching.guard.no_coverage]: a guarded arm needs a later arm for the same values.

[matching.arm.unreachable] **Approved.** It's a compile error for an arm to be unable to match, because earlier arms without `when` already match every value it matches. Machines have the same rule for `on` lines ([machines.on.unreachable]).

```tero
// Valid
fn Stage.label(stage: Stage) -> String {
  return match stage {
    Stage.NotDue => "not due",
    Stage.Gentle | Stage.Firm => "reminded",
    Stage.Final { ... } => "final",
  };
}
```

```tero
// Invalid: [lexical.comma.multi_line]
fn Stage.label(stage: Stage) -> String {
  return match stage {
    Stage.NotDue => "not due",
    Stage.Gentle | Stage.Firm => "reminded",
    Stage.Final { ... } => "final"
  };
}
```

```tero
// Invalid: [matching.arm.type]
fn Stage.label(stage: Stage) -> String {
  return match stage {
    Stage.NotDue => "not due",
    Stage.Gentle | Stage.Firm => 1i,
    Stage.Final { ... } => "final",
  };
}
```

## 9.3 Patterns

Status: Approved.

```
Pattern       = AltPattern [ "as" snake_name ] .
AltPattern    = SinglePattern { "|" SinglePattern } .
SinglePattern = "_" | snake_name | Literal | "-" NumberLiteral | RangePattern | VariantPattern
              | RecordPattern | ArrayPattern | TemplatePattern | TypePattern .
RangePattern  = RangeBound "..=" RangeBound | "..=" RangeBound | RangeBound ".." .
RangeBound    = [ "-" ] ( int_lit | decimal_lit ) .
NumberLiteral = int_lit | float_lit | decimal_lit .
VariantPattern = pascal_name "." pascal_name [ FieldPatterns ] .
RecordPattern = pascal_name FieldPatterns .
FieldPatterns = "{" [ FieldPattern { "," FieldPattern } [ "," "..." ] | "..." ] [ "," ] "}" .
FieldPattern  = snake_name [ ":" Pattern ] .
ArrayPattern  = "[" [ ArrayPatternItem { "," ArrayPatternItem } [ "," ] ] "]" .
ArrayPatternItem = Pattern | "..." [ snake_name ] .
TemplatePattern = string_lit .
TypePattern   = pascal_name .
```

`Literal`, `int_lit` and `string_lit` are in chapter 3.

[matching.pattern.kinds] **Approved.** The patterns are: literals (`0i`, `"EUR"`, `true`); inclusive ranges (`1i..=13i`), also open-ended (`..=0i`, `30i..`); variants (`Stage.Final { sent_on }`); records (`Invoice { id, ... }`); arrays (`[first, ...rest]`); or-patterns (`Stage.Gentle | Stage.Firm`); `as`, which names the whole value; string templates (`"inv_{number}"`); a name; and `_`.

[matching.pattern.name] **Approved.** A name pattern matches any value and binds it. `_` matches any value and binds nothing. Where a name or `_` may stand is limited by 9.10.

See [names.scope.arm] and [names.shadow.none].

```tero
// Valid
fn Stage.sent(stage: Stage, today: Date) -> Bool {
  return match stage {
    Stage.Final { sent_on } => sent_on == today,
    Stage.NotDue | Stage.Gentle | Stage.Firm => false,
  };
}
```

```tero
// Invalid: [names.shadow.none]
fn Stage.sent(stage: Stage, sent_on: Date) -> Bool {
  return match stage {
    Stage.Final { sent_on } => sent_on == sent_on,
    Stage.NotDue | Stage.Gentle | Stage.Firm => false,
  };
}
```

## 9.4 Literal and range patterns

Status: Provisional.

[matching.literal.match] **Approved.** A literal pattern matches a value equal to the literal.

[matching.literal.float] **Provisional.** A Decimal literal is a pattern and a Float literal is not. A Float literal pattern is a compile error, because binary rounding and NaN make Float equality patterns misleading. Follows the rule against silent bugs. A Decimal literal pattern matches by numeric value, as `==` does ([types.equality.decimal]): `2.5d` matches `2.50d`, and `-0.0d` matches `0.0d`.

See [lexical.number.negative].

[matching.range.forms] **Approved.** A range pattern is inclusive. `a..=b` matches every value from `a` to `b`, both included. `..=b` matches every value up to `b`, included. `a..` matches every value from `a`, included. There is no exclusive range.

[matching.range.types] **Provisional.** A range pattern is for Int and Decimal values only. Both bounds are literals of one type, and that type is the type of the matched value. A range pattern with a Float bound or a String bound is a compile error. Follows [matching.literal.float] for Float: binary rounding and NaN make Float ranges misleading. A Decimal range matches by numeric value, so `1.0d..=2.00d` matches `2.0d`. The scale of a bound has no effect.

[matching.range.empty] **Provisional.** `a..=b` with `a` greater than `b` is a compile error. For Decimal bounds, the numeric values are compared, so `2.0d..=1.50d` is an error and `1.0d..=1.00d` is not. Follows [matching.arm.unreachable]: a pattern that can't match is an error.

```tero
// Valid
fn Stage.for_days(days: Int, today: Date) -> Stage {
  return match days {
    ..=0i => Stage.NotDue,
    1i..=13i => Stage.Gentle,
    14i..=29i => Stage.Firm,
    30i.. => Stage.Final { sent_on: today },
  };
}
```

```tero
// Invalid: [matching.range.empty]
fn bucket(days: Int) -> String {
  return match days {
    30i..=10i => "never",
    _ => "other",
  };
}
```

```tero
// Valid
fn Invoice.band(invoice: Invoice) -> String {
  return match invoice.amount {
    0.0d => "free",
    0.01d..=99.99d => "small",
    100.0d.. => "large",
    _ => "other",
  };
}
```

```tero
// Invalid: [matching.range.empty]
fn Invoice.band(invoice: Invoice) -> String {
  return match invoice.amount {
    2.0d..=1.50d => "never",
    _ => "other",
  };
}
```

```tero
// Invalid: [matching.range.types]
fn bucket(rate: Float) -> String {
  return match rate {
    0.0f..=0.5f => "low",
    _ => "high",
  };
}
```

```tero
// Invalid: [matching.range.types]
fn bucket(code: String) -> String {
  return match code {
    "a"..="m" => "first half",
    _ => "second half",
  };
}
```

## 9.5 Variant and record patterns

Status: Draft.

See [types.variant.qualified].

[matching.variant.no_fields] **Approved.** A variant without fields is matched by its qualified name alone: `Stage.NotDue`.

[matching.variant.braces] **Provisional.** A variant with fields is matched with braces, `Stage.Final { ... }`, and `Stage.Final` without them is a compile error. Follows [matching.variant.no_fields] and [matching.record.all_fields].

[matching.record.fields] **Approved.** In a record or variant pattern, `...` ignores the fields that are not listed.

[matching.record.all_fields] **Draft.** A record or variant pattern without `...` must list every field. Forced by [matching.record.fields]: `...` is the form that leaves fields out.

[matching.record.shorthand] **Approved.** A field written alone, `{ sent_on }`, binds the field's value to a name equal to the field name. `field: Pattern` matches the field's value against the pattern, which may be a name: `{ email: queued }`.

[matching.record.field_order] **Provisional.** The fields of a record or variant pattern may be listed in any order, as the fields of a record value may be. The name of a field, not its place in the pattern, decides which field a pattern matches, so the order changes neither what matches nor what a name binds. The other rules hold as before: a pattern without `...` lists every field ([matching.record.all_fields]), a name is bound once ([names.shadow.none]), and the values of a record value are still evaluated in the order they are written ([expressions.order.operands]). Record values have no order rule either, so this adds no restriction to them.

[matching.brand.pattern] **Provisional.** A brand is matched as it is built ([types.brand.build]): `InvoiceId { value }` binds the wrapped value and `InvoiceId { value: p }` matches it with the pattern `p`.

```tero
// Valid
fn Stage.sent_on(stage: Stage) -> Option<Date> {
  return match stage {
    Stage.Final { sent_on } => Option.Some { value: sent_on },
    Stage.NotDue | Stage.Gentle | Stage.Firm => Option.None,
  };
}
```

```tero
// Valid
fn Invoice.label(invoice: Invoice) -> String {
  return match invoice {
    Invoice { due_date, amount, id } => "{id} owes {amount} on {due_date}",
  };
}

fn Invoice.rebuilt(invoice: Invoice) -> Invoice {
  return match invoice {
    Invoice { due_date, id, amount: 0.0d } => Invoice { due_date, amount: 0.0d, id },
    Invoice { due_date, id, amount } => Invoice { amount, due_date, id },
  };
}
```

```tero
// Invalid: [types.variant.qualified]
fn Stage.sent_on(stage: Stage) -> Option<Date> {
  return match stage {
    Final { sent_on } => Option.Some { value: sent_on },
    Stage.NotDue | Stage.Gentle | Stage.Firm => Option.None,
  };
}
```

```tero
// Invalid: [matching.record.all_fields]
fn Invoice.key(invoice: Invoice) -> InvoiceId {
  return match invoice {
    Invoice { id } => id,
  };
}
```

```tero
// Invalid: [matching.variant.braces]
type Reading =
  | Direct { amount: Decimal }
  | Credit { amount: Decimal };

fn amount_of(reading: Reading) -> Decimal {
  return match reading {
    Reading.Direct => 0.0d,
    Reading.Credit { amount } => amount,
  };
}
```

## 9.6 Array patterns

Status: Provisional.

[matching.array.forms] **Approved.** `[]` matches an empty array. `[p1, p2]` matches an array of exactly that many items, each matching its pattern. `[p1, ...rest]` matches an array with at least the listed items and binds the remaining items, as an array, to `rest`.

[matching.array.rest_position] **Provisional.** An array pattern has at most one `...`, and it may stand anywhere among the items: `[first, ...rest]`, `[...init, last]` and `[first, ..., last]`. The items before `...` match from the front of the array and the items after it match from the back. A name after `...` binds the items between them, as an array, and `...` without a name binds nothing. An array pattern with two `...` is a compile error. So `[first, ..., last]` matches an array of two items or more, and `[...init, last]` matches an array of one item or more.

```tero
// Valid
fn Invoice.total(invoices: Array<Invoice>, sum: Decimal) -> Decimal {
  return match invoices {
    [first, ...rest] => Invoice.total(rest, sum + first.amount),
    [] => sum,
  };
}
```

```tero
// Valid
fn Invoice.total_from_end(invoices: Array<Invoice>, sum: Decimal) -> Decimal {
  return match invoices {
    [...init, last] => Invoice.total_from_end(init, sum + last.amount),
    [] => sum,
  };
}
```

```tero
// Valid
fn Invoice.range(amounts: Array<Decimal>) -> String {
  return match amounts {
    [] => "none",
    [only] => "only {only}",
    [first, ..., last] => "from {first} to {last}",
  };
}
```

```tero
// Invalid: [matching.array.rest_position]
fn Invoice.ends(amounts: Array<Decimal>) -> Decimal {
  return match amounts {
    [first, ...middle, ...rest] => first,
    _ => 0.0d,
  };
}
```

## 9.7 Or-patterns and as

Status: Draft.

[matching.or.alternatives] **Approved.** `p1 | p2` matches a value that matches `p1` or `p2`.

[matching.or.same_names] **Draft.** Every alternative of an or-pattern must bind the same names, with the same types. Forced by [names.scope.arm] and the rule that unused names are compile errors: the arm's value can use a name only if every alternative binds it.

[matching.as.binds] **Approved.** `p as name` matches what `p` matches and binds the whole matched value to `name`.

[matching.as.type] **Approved.** A name bound with `as` has the type of the value at that position. When the position's type is a union of failure types and the pattern names one member's variants, or the member type itself (`Result.Err { error: StoreFailure as failure }`), the name has that member's type.

[matching.type.pattern] **Provisional.** At a position whose type is a union of failure types, the name of one member type is a pattern: `Result.Err { error: StoreFailure as failure }`. It matches every value of that member. A type pattern at any other position is a compile error.

[matching.as.precedence] **Provisional.** `as` binds loosest in a pattern. `p1 | p2 as name` names the whole or-pattern, as the grammar in 9.3 shows.

```tero
// Valid
needs Mailer
fails MailFailure
fn send_or_skip(email: Email) -> Bool {
  let sent = catch Mailer.send(email);
  return match sent {
    Result.Ok { ... } => true,
    Result.Err { error: MailFailure.Unreachable } => false,
    Result.Err { error: MailFailure.Rejected { ... } as rejected } => fail rejected,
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
fn deliver_or_skip(email: Email) -> Bool {
  let delivered = catch deliver(email);
  return match delivered {
    Result.Ok { ... } => true,
    Result.Err { error: MailFailure.Unreachable } => false,
    Result.Err { error: MailFailure.Rejected { ... } } => false,
    Result.Err { error: StoreFailure as failure } => fail failure,
  };
}
```

```tero
// Invalid: [matching.type.pattern]
fn describe(stage: Stage) -> String {
  return match stage {
    Stage as whole => Stage.label(whole),
  };
}
```

```tero
// Invalid: [matching.or.same_names]
fn Stage.sent_on(stage: Stage, today: Date) -> Date {
  return match stage {
    Stage.Final { sent_on } | Stage.Firm => sent_on,
    Stage.NotDue | Stage.Gentle => today,
  };
}
```

## 9.8 String templates

Status: Provisional.

[matching.template.binds] **Approved.** A string pattern that holds `{name}` placeholders is a template. It matches a String whose text fits the template, and it binds each `{name}` to the String that stands in its place.

[matching.template.separated] **Approved.** A program must separate any two placeholders with literal text.

[matching.template.shortest] **Approved.** Placeholders are filled from left to right. Each takes the shortest text that lets the rest of the template match.

[matching.template.empty] **Provisional.** A placeholder may match empty text: `"inv_{number}"` matches `"inv_"` and binds `number` to `""`.

[matching.template.alone] **Provisional.** A template that holds only one placeholder and no literal text, such as `"{text}"`, is a compile error: it is a name pattern in disguise, and the name is written instead. Follows the one-form rule.

*Note:* with `"{name}@{domain}"`, the text `"a@b@c"` binds `name` to `"a"` and `domain` to `"b@c"`.

```tero
// Valid
fn InvoiceId.number(id: InvoiceId) -> Option<String> {
  return match id.value {
    "inv_{number}" => Option.Some { value: number },
    _ => Option.None,
  };
}
```

```tero
// Invalid: [matching.template.separated]
fn InvoiceId.number(id: InvoiceId) -> Option<String> {
  return match id.value {
    "{prefix}{number}" => Option.Some { value: number },
    _ => Option.None,
  };
}
```

## 9.9 Guards

Status: Draft.

[matching.guard.form] **Approved.** `when condition` after an arm's patterns adds a guard. The arm is chosen only when its patterns match and the condition is true.

[matching.guard.bool] **Draft.** A program must give a guard the type Bool. Forced by the rule that there are no implicit conversions.

[matching.guard.no_coverage] **Approved.** A guarded arm never counts toward covering every case.

[matching.guard.effects] **Provisional.** A guard must use no capabilities and must contain no call that can fail. A guard that does is a compile error.

```tero
// Valid
fn Stage.sent_today(stage: Stage, today: Date) -> Bool {
  return match stage {
    Stage.Final { sent_on } when sent_on == today => true,
    Stage.Final { ... } => false,
    Stage.NotDue | Stage.Gentle | Stage.Firm => false,
  };
}
```

```tero
// Invalid: [matching.guard.no_coverage]
fn Stage.sent_today(stage: Stage, today: Date) -> Bool {
  return match stage {
    Stage.Final { sent_on } when sent_on == today => true,
    Stage.NotDue | Stage.Gentle | Stage.Firm => false,
  };
}
```

```tero
// Invalid: [matching.template.alone]
fn text_of(text: String) -> String {
  return match text {
    "{rest}" => rest,
    _ => "",
  };
}
```

## 9.10 Covering every case

Status: Draft.

[matching.coverage.complete] **Approved.** A `match` must cover every case. It's a compile error when a value of the matched type, or a combination of values in a match on several values, matches no unguarded arm.

[matching.coverage.by_values] **Draft.** An implementation must decide coverage over the values of the types: the match covers every case when each possible value, or combination of values, matches the patterns of at least one unguarded arm. Forced by [matching.coverage.complete].

[matching.coverage.no_wildcard_variants] **Approved.** A program must not use `_` at a position whose type is a sum type, at any depth. `_` can't stand for the variants of a sum type. `let _ = value;`, which drops a value of any type ([bindings.block.drop]), is the one exception.

[matching.coverage.listed_variants] **Approved.** After arms for some variants of a sum type, the remaining variants are listed by name.

[matching.coverage.sole_name] **Approved.** A name can stand for a whole sum-type value only when it's the only arm for that position.

[matching.coverage.position] **Provisional.** A position is one place in the pattern tree. It's reached from the matched value by one path of record fields, variant fields and, in a match on several values, the index of the value. Positions are the same when their paths are the same, in every arm and in every alternative of an or-pattern. A name or `_` may cover a sum-type value at a position only when no other arm tests a variant at that same position.

[matching.coverage.ignored_fields] **Approved.** `...` in a record or variant pattern ignores the other fields, except the `error` field of `Result.Err`. In an `Err` arm, the pattern must name the failure's variants, or bind `error` to a name that is then used. `Result.Err { ... }` is a compile error.

[matching.coverage.wildcard_numbers] **Approved.** `_` is allowed at a position whose type is a number type or String.

[matching.coverage.wildcard_other] **Provisional.** `_` is allowed at any position whose type isn't a sum type, including Bool, Unit, a record, a brand, an array, a map, a set and the time types (chapter 17).

[matching.coverage.int] **Approved.** Int literal and range patterns count toward covering every case. Ranges that together cover every Int need no `_`.

[matching.coverage.int_bounds] **Draft.** `..=b` covers every Int from the smallest 64-bit Int to `b`, and `a..` covers every Int from `a` to the largest. Forced by Int being 64-bit signed and by [matching.coverage.by_values].

[matching.coverage.decimal] **Draft.** Decimal literal and range patterns count toward covering every case, as Int ones do, and cover the values they match by numeric value ([matching.literal.float], [matching.range.types]). The values are the Decimals of [types.decimal.precision]: at most 28 significant digits and a scale from 0 to 28. Two bounds leave a gap only when a Decimal lies strictly between them, so the gap depends on the digits that remain: `..=0.9999999999999999999999999999d` and `1.0d..` leave no gap, and `..=0.9d` and `1.0d..` leave `0.95d`. `..=b` covers every Decimal from the smallest one, minus twenty-eight nines (`-9999999999999999999999999999` with scale 0), to `b`, and `a..` covers every Decimal from `a` to the largest one, twenty-eight nines. Forced by [matching.coverage.by_values] and the limits of Decimal.

[matching.coverage.arrays] **Draft.** `[]` and `[name, ...rest]` together cover every array. Forced by [matching.array.forms] and [matching.coverage.by_values].

[matching.coverage.unions] **Approved.** When a Result's error type is a union of sum types (chapter 12), the match covers every variant of every sum type in the union, kind by kind. Each pattern names a variant qualified by its own type. A new variant in any of them makes every match that misses it a compile error.

[matching.coverage.type_pattern] **Provisional.** For coverage, a type pattern ([matching.type.pattern]) covers every variant of its member type. In an `Err` arm it satisfies [matching.coverage.ignored_fields], because it decides the error by its type.

[matching.coverage.final_states] **Approved.** When the value matched is the state of a snapshot that `done` gives, only the machine's final states are cases (chapter 13).

```tero
// Valid
fn Stage.is_final(stage: Stage) -> Bool {
  return match stage {
    Stage.Final { ... } => true,
    Stage.NotDue | Stage.Gentle | Stage.Firm => false,
  };
}
```

```tero
// Invalid: [matching.coverage.no_wildcard_variants]
fn Stage.is_final(stage: Stage) -> Bool {
  return match stage {
    Stage.Final { ... } => true,
    _ => false,
  };
}
```

```tero
// Invalid: [matching.coverage.ignored_fields]
needs Mailer
fn send_or_skip(email: Email) -> Bool {
  let sent = catch Mailer.send(email);
  return match sent {
    Result.Ok { ... } => true,
    Result.Err { ... } => false,
  };
}
```

```tero
// Invalid: [matching.coverage.sole_name]
fn Stage.is_firm(stage: Stage) -> Bool {
  return match stage {
    Stage.Final { ... } => false,
    other => other == Stage.Firm,
  };
}
```

```tero
// Invalid: [matching.coverage.complete]
fn Stage.is_final(stage: Stage) -> Bool {
  return match stage {
    Stage.Final { ... } => true,
    Stage.NotDue | Stage.Gentle => false,
  };
}
```

```tero
// Valid
fn Invoice.sign(invoice: Invoice) -> String {
  return match invoice.amount {
    ..=-0.0000000000000000000000000001d => "credit",
    0.0d => "zero",
    0.0000000000000000000000000001d.. => "debt",
  };
}
```

```tero
// Invalid: [matching.coverage.complete]
fn Invoice.sign(invoice: Invoice) -> String {
  return match invoice.amount {
    ..=0.9d => "under one",
    1.0d.. => "one or more",
  };
}
```

```tero
// Invalid: [matching.arm.unreachable]
fn Invoice.band(invoice: Invoice) -> String {
  return match invoice.amount {
    1.0d => "one",
    1.00d => "also one",
    _ => "other",
  };
}
```

```tero
// Invalid: [matching.coverage.complete]
fn Stage.for_days(days: Int, today: Date) -> Stage {
  return match days {
    1i..=13i => Stage.Gentle,
    14i..=29i => Stage.Firm,
    30i.. => Stage.Final { sent_on: today },
  };
}
```

## 9.11 Several values

Status: Provisional.

[matching.several.form] **Approved.** `match a, b { ... }` matches several values at once. Each arm lists one pattern per value, in the same order, separated by commas.

[matching.several.count] **Approved.** A program must write in each arm exactly as many patterns as there are values.

See [matching.coverage.complete].

[matching.several.or_rows] **Provisional.** `|` joins patterns at one position only. In a match on several values `,` separates the patterns of a row and `|` binds tighter than `,`, so `0i | 1i, 0i` is two patterns, and `0i | 1i` is an ordinary or-pattern in the first column. No form joins whole rows: a program writes one arm for each row. A row written with `|` between its patterns has more patterns than values and breaks [matching.several.count]. Follows [matching.or.alternatives]: an or-pattern stays inside one position.

```tero
// Valid
fn Stage.next(stage: Stage, days: Int, today: Date) -> Stage {
  return match stage, days {
    Stage.NotDue, ..=0i => Stage.NotDue,
    Stage.NotDue, 1i.. => Stage.Gentle,
    Stage.Gentle, _ => Stage.Firm,
    Stage.Firm, _ => Stage.Final { sent_on: today },
    Stage.Final { sent_on }, _ => Stage.Final { sent_on },
  };
}
```

```tero
// Valid
fn rush(days: Int, hours: Int) -> Bool {
  return match days, hours {
    0i | 1i, 0i..=8i => true,
    _, _ => false,
  };
}
```

```tero
// Invalid: [matching.several.count]
fn rush(days: Int, hours: Int) -> Bool {
  return match days, hours {
    0i, 0i | 1i, 1i => true,
    _, _ => false,
  };
}
```

```tero
// Invalid: [matching.several.count]
fn Stage.next(stage: Stage, days: Int) -> Stage {
  return match stage, days {
    Stage.NotDue => Stage.Gentle,
    Stage.Gentle, _ => Stage.Firm,
    Stage.Firm, _ => Stage.Firm,
    Stage.Final { sent_on }, _ => Stage.Final { sent_on },
  };
}
```

## 9.12 Patterns in let

Status: Draft.

See [bindings.let.pattern].

[matching.let.definition] **Draft.** A pattern can't fail when it matches every value of the type of the value on the right. It's a compile error to write a `let` pattern that can fail. Forced by [bindings.let.pattern] and [matching.coverage.by_values].

```tero
// Valid
fn Invoice.summary(invoice: Invoice) -> String {
  let Invoice { id, amount, ... } = invoice;
  return "{id} owes {amount}";
}
```

```tero
// Invalid: [matching.let.definition]
fn Stage.sent_on(stage: Stage) -> Date {
  let Stage.Final { sent_on } = stage;
  return sent_on;
}
```