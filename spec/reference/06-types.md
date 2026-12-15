# 6. Types

Status: Draft.

This chapter states the types of Tero, how they're declared and built, and which built-in operations apply to them. Expressions that use values are in chapter 7, patterns in chapter 9 and failures in chapter 12. An example may use types declared in an earlier example of this chapter.

## 6.1 Type system basics

Status: Draft.

[types.static.checked] **Approved.** Types are checked at compile time. A program must be well typed.

[types.static.erased] **Approved.** Types are erased at run time. A program has no form that reads a type at run time, and there's no dynamic type such as `any`.

[types.value.immutable] **Approved.** Every value is immutable. An operation that changes a value makes a new value. A program has no form that changes a value in place.

[types.nominal] **Approved.** Typing is nominal. Two type declarations make two different types, even when their bodies are the same.

[types.conversion.none] **Approved.** There are no implicit conversions between types, including between number types. A program must convert a value with a visible call.

[types.subtype.none] **Draft.** There's no subtyping. A value of type `A` is accepted where type `B` is expected only when `A` and `B` are the same type. [failures.fail.never] is the one exception. Forced by [types.nominal] and [types.conversion.none].

[types.null.none] **Approved.** There's no null. A missing value is a value of `Option<T>` (6.11).

[types.infer.body] **Approved.** Function signatures are fully annotated (chapter 10). Types inside a body are inferred.

[types.infer.unresolved] **Draft.** It's a compile error when inference can't find exactly one type for an expression. The program then gives the type with a typed function, such as `Array.empty<Invoice>()`. Forced by [types.static.checked] and [bindings.let.notype] (chapter 8).

```tero
// Valid
type Euros = brand Decimal;
type Dollars = brand Decimal;

fn to_dollars(amount: Euros, rate: Decimal) -> Dollars {
  return Dollars { value: amount.value * rate };
}
```

```tero
// Invalid: [types.nominal]
fn to_dollars(amount: Euros) -> Dollars {
  return amount;
}
```

```tero
// Invalid: [expressions.arithmetic.same_type]
fn total(count: Int, price: Decimal) -> Decimal {
  return count * price;
}
```

## 6.2 Primitive types

Status: Approved.

| Type | Values |
|---|---|
| `Bool` | `true`, `false` |
| `Int` | 64-bit signed integers |
| `Float` | 64-bit IEEE 754 binary floating-point numbers |
| `Decimal` | exact decimal numbers, for money |
| `String` | UTF-8 text, read by code point |
| `Unit` | one value, `()`, with no information |
| `Never` | no values |

[types.primitive.set] **Approved.** The primitive types are exactly `Bool`, `Int`, `Float`, `Decimal`, `String`, `Unit` and `Never`.

[types.int.range] **Approved.** `Int` is a 64-bit signed integer. Integer overflow is a defect ([memory.defect.overflow]).

[types.float.ieee] **Approved.** `Float` is a 64-bit IEEE 754 binary floating-point number.

[types.decimal.exact] **Approved.** `Decimal` is an exact decimal number.

[types.decimal.precision] **Approved.** Decimal is a 128-bit decimal number with up to 28 significant digits and a scale, the number of decimal places, from 0 to 28. A literal with more than 28 decimal places is a compile error. `+`, `-` and `*` are exact while the result fits: a result with more than 28 digits or more than 28 decimal places doesn't fit, and is a defect. `/` rounds the result to 28 significant digits or to 28 decimal places, whichever gives fewer digits, half to even: `1.0d / 3.0d` is `0.3333333333333333333333333333d` and `1.0d / 3_000.0d` is `0.0003333333333333333333333333d`. A result too large to fit is a defect. Rounding to a number of decimal places is an explicit call: `Decimal.round(value, 2i)`.

[types.string.utf8] **Approved.** `String` holds UTF-8 text. It's read by code point.

[types.unit] **Approved.** `Unit` has exactly one value, written `()`. It carries no information.

[types.never] **Approved.** `Never` has no values. It's the type of code that doesn't return, such as `fail` (chapter 12).

See [failures.fail.never].

[types.prelude.time] **Approved.** The time types `Instant`, `ZonedDateTime`, `DateTime`, `Date`, `Time`, `YearMonth`, `MonthDay`, `Duration` and `TimeZone` are standard types in the prelude, not primitives. They follow the JavaScript Temporal API (chapter 17, 17.14).

```tero
// Valid
type MailFailure =
  | Rejected { reason: String }
  | Unreachable;

type Outcome =
  | Sent
  | Refused { reason: String };

fails MailFailure
fn outcome_of(sent: Result<Unit, MailFailure>) -> Outcome {
  return match sent {
    Result.Ok { ... } => Outcome.Sent,
    Result.Err { error: MailFailure.Rejected { reason } } => Outcome.Refused { reason },
    Result.Err { error: MailFailure.Unreachable as unreachable } => fail unreachable,
  };
}
```

```tero
// Invalid: [types.decimal.precision]
let tiny = 0.00000000000000000000000000001d;
```

## 6.3 Literals

Status: Draft.

The form of literal tokens, including digit grouping with `_`, is in chapter 3. This section gives their types.

See [lexical.number.suffix].

[types.literal.type] **Approved.** A literal has exactly one type:

| Literal | Type |
|---|---|
| `42i`, `1_000_000i` | `Int` |
| `10.5f` | `Float` |
| `1.0d`, `12_500.75d` | `Decimal` |
| `true`, `false` | `Bool` |
| `()` | `Unit` |
| `"text"`, backtick strings | `String` |

[types.literal.int.fraction] **Draft.** An `Int` literal with a fractional part, such as `1.5i`, is a compile error. Forced by [types.int.range]: an `Int` holds whole numbers only.

See [lexical.number.fraction_form] and [lexical.number.range].

```tero
// Valid
type Limits = {
  retries: Int,
  ratio: Float,
  fee: Decimal,
};

fn Limits.default() -> Limits {
  return Limits { retries: 3i, ratio: 0.5f, fee: 12_500.75d };
}
```

```tero
// Invalid: [lexical.number.suffix]
fn Limits.default() -> Limits {
  return Limits { retries: 3, ratio: 0.5f, fee: 12_500.75d };
}
```

```tero
// Invalid: [types.literal.type]
fn Limits.default() -> Limits {
  return Limits { retries: 3i, ratio: 0.5d, fee: 12_500.75d };
}
```

## 6.4 Type declarations and type expressions

Status: Provisional.

```
TypeDecl      = [ "opaque" ] "type" type_name [ TypeParams ] "=" TypeBody ";" .
TypeBody      = RecordType | SumType | BrandType .
TypeParams    = "<" type_name { "," type_name } [ "," ] ">" .

Type          = NamedType | FunctionType .
NamedType     = type_name [ TypeArgs ] .
TypeArgs      = "<" TypeArg { "," TypeArg } [ "," ] ">" .
TypeArg       = Type | UnionType .
UnionType     = NamedType "|" NamedType { "|" NamedType } .
FunctionType  = "(" [ Type { "," Type } [ "," ] ] ")" "=>" Type .
```

`RecordType` is in 6.5, `SumType` in 6.6 and `BrandType` in 6.8.

[types.decl.form] **Approved.** A type declaration is `type Name = body;`. The body is a record type, a sum type or a brand. The declaration ends with `;`.

See [names.case.pascal].

[types.alias.none] **Approved.** There are no type aliases. A type name always means a new type. A body that is only another type, such as `type Money = Decimal;`, is a compile error.

[types.decl.recursive] **Provisional.** A record type may refer to itself, directly or through other types, only through `Option`, `Array`, `Map`, `Set` or a sum type: `type Tree = { children: Array<Tree> };`. A record type that must contain itself with no way to end, such as a field of its own type or two records that hold each other as plain fields, is a compile error.

[types.decl.recursive_sum] **Provisional.** A sum type may refer to itself, directly or through other types, in the fields of any variant, as a linked list or an expression tree does.

```tero
// Valid
type Money = brand Decimal;

type Expression =
  | Number { value: Int }
  | Sum { left: Expression, right: Expression };

type Folder = {
  name: String,
  parent: Option<Folder>,
};
```

```tero
// Invalid: [types.decl.recursive]
type Folder = {
  name: String,
  parent: Folder,
};
```

```tero
// Invalid: [types.alias.none]
type Money = Decimal;
```

## 6.5 Records

Status: Draft.

```
RecordType   = "{" [ FieldDecl { "," FieldDecl } [ "," ] ] "}" .
FieldDecl    = field_name ":" Type .

RecordValue  = type_name "{" [ FieldInit { "," FieldInit } [ "," ] ] "}" .
FieldInit    = field_name [ ":" Expression ] | "..." Expression .
```

[types.record.fields] **Approved.** A record type has named fields. Each field is `name: Type`, and field names are `snake_case`.

See [names.space.member_unique] and [lexical.comma.multi_line].

[types.record.build] **Approved.** A record value is built with the type name and braces: `Invoice { id: next_id, amount: 120.0d, due_date }`.

[types.record.shorthand] **Approved.** A field whose value is a name equal to the field name is written once: `{ id }`. Writing `id: id` is a compile error.

[types.record.complete] **Draft.** A record value must give every field of its type, by name or through a spread. Forced by [types.null.none]: there are no default values.

[types.record.field.duplicate] **Draft.** Giving one field twice in a record value is a compile error. Forced by [types.record.build]: each field has one value.

[types.record.spread] **Approved.** `...value` in a record value copies the fields not listed from an existing value.

[types.record.spread.type] **Draft.** The value after `...` must have the type of the record being built. Forced by [types.nominal].

[types.record.spread.form] **Provisional.** A record value has at most one spread, and it is written last, after the fields it does not copy, as `...` is last in a record pattern: `Invoice { amount, ...invoice }`. A spread that copies nothing, because every field is written, is a compile error.

[types.record.read] **Approved.** `value.field` reads a field. A dot after a value is always a field (chapter 7).

[types.record.empty] **Approved.** A record type may have no fields: `type Primary = {};`. It's allowed wherever a record type is. *Note:* forced by [capabilities.tag.declare], which writes a tag this way.

[types.tuple.none] **Approved.** There are no tuples. A record does the same job with names.

```tero
// Valid
type InvoiceId = brand String;

type Invoice = {
  id: InvoiceId,
  amount: Decimal,
  due_date: Date,
};

type Primary = {};

fn Invoice.open(id: InvoiceId, due_date: Date) -> Invoice {
  return Invoice { id, amount: 120.0d, due_date };
}

fn Invoice.raise(invoice: Invoice, amount: Decimal) -> Invoice {
  return Invoice { amount, ...invoice };
}
```

```tero
// Invalid: [types.record.complete]
fn Invoice.open(id: InvoiceId) -> Invoice {
  return Invoice { id, amount: 120.0d };
}
```

```tero
// Invalid: [types.record.shorthand]
fn Invoice.open(id: InvoiceId, due_date: Date) -> Invoice {
  return Invoice { id: id, amount: 120.0d, due_date: due_date };
}
```

```tero
// Invalid: [types.record.spread.type]
type Draft = {
  id: InvoiceId,
  amount: Decimal,
};

fn Invoice.from_draft(draft: Draft, due_date: Date) -> Invoice {
  return Invoice { due_date, ...draft };
}
```

```tero
// Invalid: [types.record.spread.form]
fn with_two_spreads(invoice: Invoice, draft: Invoice) -> Invoice {
  return Invoice { ...invoice, ...draft };
}
```

```tero
// Invalid: [types.record.spread.form]
fn with_amount(invoice: Invoice, amount: Decimal) -> Invoice {
  return Invoice { ...invoice, amount };
}
```

```tero
// Invalid: [types.record.spread.form]
fn copy_everything(invoice: Invoice) -> Invoice {
  return Invoice {
    id: invoice.id,
    amount: invoice.amount,
    due_date: invoice.due_date,
    ...invoice,
  };
}
```

## 6.6 Sum types

Status: Draft.

```
SumType  = Variant { Variant } .
Variant  = "|" variant_name [ RecordType ] .
```

[types.sum.form] **Approved.** A sum type has one or more variants. Each variant starts with `|` and may carry fields in braces.

[types.sum.value] **Approved.** A value of a sum type is exactly one of its variants.

See [names.space.member_unique].

[types.sum.variant.notype] **Draft.** A variant isn't a type. A variant value has the type of its sum type. Forced by [types.subtype.none].

[types.sum.variant.empty] **Provisional.** `| Final {}` is a compile error. A variant without fields is written by its name alone. Follows [matching.variant.no_fields] and the one-form rule.

See [failures.type.sum].

```tero
// Valid
type Stage =
  | NotDue
  | Gentle
  | Firm
  | Final { sent_on: Date };
```

```tero
// Invalid: [types.sum.variant.notype]
fn Stage.sent_on(stage: Stage.Final) -> Date {
  return stage.sent_on;
}
```

```tero
// Invalid: [types.sum.variant.empty]
type Stage =
  | NotDue
  | Final {};
```

## 6.7 Qualified variants

Status: Draft.

```
VariantValue = type_name "." variant_name [ TypeArgs ] [ "{" [ VariantField { "," VariantField } [ "," ] ] "}" ] .
VariantField = field_name [ ":" Expression ] .
```

[types.variant.qualified] **Approved.** A variant is always qualified by its type, in values and in patterns. This includes the built-in types: `Option.Some { value }`, `Option.None`, `Result.Ok { value }`, `Result.Err { error }`. Machine states follow chapter 13.

[types.variant.nofields] **Approved.** A variant without fields is written without braces: `Stage.NotDue`.

[types.variant.build] **Draft.** A variant value with fields follows the rules for record values in 6.5 except for spreads ([types.variant.spread]). A program must give every field by name, and the shorthand `{ name }` applies. Forced by the shared brace form, as in `Option.Some { value }`.

[types.variant.spread] **Provisional.** A spread (`...value`) in a variant constructor is a compile error, even when `value` is the same variant. To reuse fields, match the value and build the variant by name. In a variant pattern, `...` still ignores the other fields ([matching.record.fields]).

[types.variant.generic] **Provisional.** The type arguments of a generic variant come from its context. When nothing in the context fixes them, a program must write them after the variant name: `Option.None<Invoice>`.

```tero
// Valid
fn Stage.closing(today: Date) -> Stage {
  return Stage.Final { sent_on: today };
}
```

```tero
// Invalid: [types.variant.qualified]
fn Stage.closing(today: Date) -> Stage {
  return Final { sent_on: today };
}
```

```tero
// Invalid: [types.variant.qualified]
fn first_amount(amounts: Array<Decimal>) -> Decimal {
  return match Array.get(amounts, 0i) {
    Some { value } => value,
    None => 0.0d,
  };
}
```

```tero
// Invalid: [types.variant.generic]
let nothing = Option.None;
```

```tero
// Valid
type Ticket =
  | Open { title: String, priority: Int }
  | Closed;

fn set_priority(ticket: Ticket, priority: Int) -> Ticket {
  return match ticket {
    Ticket.Open { title, ... } => Ticket.Open { title, priority },
    Ticket.Closed => Ticket.Closed,
  };
}
```

```tero
// Invalid: [types.variant.spread]
type Ticket =
  | Open { title: String, priority: Int }
  | Closed;

fn set_priority(ticket: Ticket, priority: Int) -> Ticket {
  return match ticket {
    Ticket.Open { ... } => Ticket.Open { priority, ...ticket },
    Ticket.Closed => Ticket.Closed,
  };
}
```

## 6.8 Brands

Status: Provisional.

```
BrandType = "brand" Type .
```

[types.brand.form] **Approved.** `type Name = brand T;` makes a new type that wraps one value of type `T`.

[types.brand.build] **Approved.** A brand value is built as `Name { value: v }`. Its value is read with `.value`.

[types.brand.distinct] **Approved.** A brand is a different type from the type it wraps and from every other brand ([types.nominal]).

See [expressions.comparison.equality] and [expressions.arithmetic.brand].

[types.brand.arith.result] **Provisional.** `+` and `-` on two values of one brand give a value of that brand.

See [expressions.arithmetic.brand_inner], [expressions.arithmetic.brand_limits] and [expressions.comparison.more_ordering].

[types.brand.inner] **Provisional.** A brand can wrap any type except a function type, so `brand Array<String>` and a brand of a record are allowed, and `brand (Int) => Int` is a compile error. A brand takes no type parameters: a generic brand is a compile error.

```tero
// Valid
fn InvoiceId.same(first: InvoiceId, second: InvoiceId) -> Bool {
  return first == second;
}

fn InvoiceId.text(id: InvoiceId) -> String {
  return id.value;
}
```

```tero
// Invalid: [types.brand.distinct]
fn Invoice.open(due_date: Date) -> Invoice {
  return Invoice { id: "inv_7", amount: 120.0d, due_date };
}
```

```tero
// Invalid: [expressions.arithmetic.brand_limits]
type Cents = brand Int;

fn Cents.product(first: Cents, second: Cents) -> Cents {
  return first * second;
}
```

```tero
// Invalid: [types.brand.inner]
type Handler = brand (Int) => Int;
```

```tero
// Invalid: [types.brand.inner]
type Wrapped<T> = brand T;
```

```tero
// Valid
type Tags = brand Array<String>;
type Labelled = brand Invoice;
```

## 6.9 Opaque types

Status: Draft.

[types.opaque.form] **Approved.** `opaque` before `type` makes an opaque type. It applies to a record type, `opaque type ValidInvoice = { ... };`, and to a brand, `opaque type InvoiceId = brand String;`.

[types.opaque.build] **Approved.** Only the module that declares an opaque type can build its values. Other modules can name the type and read its fields, or its `.value` for a brand. They get values only from the declaring module's functions, such as a validation function.

[types.opaque.spread] **Draft.** In another module, a record value with a spread of an opaque type is a compile error. Forced by [types.opaque.build]: a spread builds a new value.

[types.opaque.pattern] **Draft.** Another module can use a record pattern on an opaque type to read its fields (chapter 9). Forced by [types.opaque.build]: other modules can read the fields.

[types.opaque.sum] **Provisional.** `opaque` applies to a sum type. Only the module that declares it builds its variants, and other modules can match on them and read their fields, as [types.opaque.pattern] gives for a record. Mirrors [types.opaque.build].

```tero
// Valid
// In module billing/invoices:
opaque type ValidInvoice = {
  id: InvoiceId,
  amount: Decimal,
};
```

```tero
// Valid
// In module billing/reminders:
from "billing/invoices" import { ValidInvoice };

fn amount_of(invoice: ValidInvoice) -> Decimal {
  return invoice.amount;
}
```

```tero
// Invalid: [types.opaque.build]
// In module billing/reminders:
from "billing/invoices" import { ValidInvoice, InvoiceId };

fn assume_valid(id: InvoiceId) -> ValidInvoice {
  return ValidInvoice { id, amount: 1.0d };
}
```

## 6.10 Generics

Status: Draft.

`TypeParams` and `TypeArgs` are in 6.4. Type parameters on functions are in chapter 10.

[types.generic.params] **Approved.** Types and functions take type parameters in angle brackets, after the name: `type Page<T> = { ... };`, `fn first<T>(items: Array<T>) -> Option<T>`.

See [names.case.type_parameter].

[types.generic.noclass] **Approved.** There are no type classes, traits or constraints. Generic code can't call behaviour defined per type.

[types.generic.args.complete] **Draft.** A generic type written in a type must have all its type arguments: `Array<Invoice>`, not `Array`. Forced by [types.infer.body]: signatures are fully annotated.

[types.generic.infer] **Approved.** Inside a body, the type arguments of a call are inferred. Where nothing gives them, the call writes them after the function name: `Array.empty<Invoice>()`.

[types.generic.explicit] **Provisional.** A call, a record value or a variant value writes type arguments only where inference would otherwise fail: `Array.empty<Invoice>()`, `Option.None<Invoice>` and `Tagged<Invoice> { label }`. Inference reads the site as if the type arguments were left out. It uses the type that the place the site is written in expects, such as a returned value, a field or an argument, and the values the site gives, in any order, function values included. Each function value takes its parameter types from that context and from its own body, and a later use never counts ([expressions.function.inference_fails]). Type arguments that this reading already fixes are a compile error, and a program that writes type arguments writes all of them. A written argument is needed when a function value uses a type that nothing else gives before the function value ends, as in `run<Line>((line) => ...)`. Type arguments in a type, such as `Array<Invoice>`, are not affected ([types.generic.args.complete]). Follows [types.generic.infer] and the rule of one form: `[]` is the empty array where the context fixes its type.

See [modules.program.specialise].

[types.generic.equality] **Provisional.** `==` and `!=` are allowed on values whose type is a type parameter. It's a compile error when the program fills that type parameter with a type that holds a function value. An implementation must check this over the whole program.

*Note:* A type parameter listed in `fails` follows chapter 12.

```tero
// Valid
type Page<T> = {
  items: Array<T>,
  next: Option<String>,
};

fn first<T>(items: Array<T>) -> Option<T> {
  return Array.get(items, 0i);
}
```

```tero
// Valid
type Tagged<T> = { label: String };

fn label_of(tagged: Tagged<Invoice>) -> String {
  return tagged.label;
}

fn late_label() -> String {
  let tagged = Tagged<Invoice> { label: "late" };
  return label_of(tagged);
}

fn no_invoice() -> Option<Invoice> {
  let nothing = Option.None<Invoice>;
  return nothing;
}
```

```tero
// Valid
type Line = { amount: Decimal };

fn run<T>(_: (T) => Int, last: Int) -> Int {
  return last;
}

fn size(lines: Array<Line>) -> Int {
  let amounts = Array.map(lines, (line) => line.amount);
  let steps = run<Line>((line) => String.length(Decimal.to_string(line.amount)), 1i);
  return Array.length(amounts) + steps;
}
```

```tero
// Invalid: [types.generic.explicit]
fn draft_ids() -> Array<InvoiceId> {
  return Array.empty<InvoiceId>();
}
```

```tero
// Invalid: [types.generic.explicit]
type Line = { amount: Decimal };

fn count_amounts(lines: Array<Line>) -> Int {
  let amounts = Array.map<Line, Decimal>(lines, (line) => line.amount);
  return Array.length(amounts);
}
```

```tero
// Invalid: [types.generic.explicit]
fn first_amount(amounts: Array<Decimal>) -> Option<Decimal> {
  return Array.get<Decimal>(amounts, 0i);
}
```

```tero
// Invalid: [types.generic.explicit]
type Tagged<T> = { label: String };

fn late() -> Tagged<Invoice> {
  return Tagged<Invoice> { label: "late" };
}
```

```tero
// Invalid: [types.generic.explicit]
fn nothing() -> Option<Invoice> {
  return Option.None<Invoice>;
}
```

```tero
// Invalid: [types.generic.args.complete]
fn Page.items(page: Page) -> Array<Invoice> {
  return page.items;
}
```

```tero
// Invalid: [types.generic.noclass]
fn label<T>(item: T) -> String {
  return T.label(item);
}
```

## 6.11 Option and Result

Status: Approved.

The prelude declares:

```tero
type Option<T> =
  | Some { value: T }
  | None;

type Result<T, E> =
  | Ok { value: T }
  | Err { error: E };
```

[types.option.def] **Approved.** `Option<T>` is the sum type above. A missing value is always an `Option`.

[types.result.def] **Approved.** `Result<T, E>` is the sum type above. Its variants are always qualified ([types.variant.qualified]). `catch` turns the outcome of a call into a `Result` (chapter 12).

[types.option.wrap] **Approved.** A value of type `T` isn't a value of `Option<T>`. A program must build `Option.Some { value }` ([types.conversion.none]).

```tero
// Valid
fn label(found: Option<Invoice>) -> String {
  return match found {
    Option.Some { value } => value.id.value,
    Option.None => "none",
  };
}
```

```tero
// Invalid: [types.option.wrap]
fn find(invoice: Invoice) -> Option<Invoice> {
  return invoice;
}
```

## 6.12 Unions

Status: Approved.

`UnionType` is in 6.4.

[types.union.form] **Approved.** A union is written `A | B`, with two or more members.

See [failures.union.members], [failures.union.where], [matching.coverage.unions] and [failures.union.identity].

```tero
// Valid
type SupplierFailure =
  | Unavailable
  | Refused { reason: String };

type StockFailure =
  | OutOfStock
  | Discontinued;

type OrderOutcome = {
  supplier: String,
  placed: Result<Unit, SupplierFailure | StockFailure>,
};
```

```tero
// Invalid: [failures.union.where]
type OrderOutcome = {
  supplier: String,
  failure: SupplierFailure | StockFailure,
};
```

```tero
// Invalid: [failures.union.members]
type OrderOutcome = {
  supplier: String,
  placed: Result<Unit, SupplierFailure | String>,
};
```

*Note:* `Tasks.within` around a call that can fail gives a nested Result, such as `Result<Result<Decimal, SupplierFailure>, TimedOut>` (14.4), not a union.

## 6.13 Arrays, maps and sets

Status: Draft.

```
ArrayValue  = "[" [ ArrayItem { "," ArrayItem } [ "," ] ] "]" .
ArrayItem   = Expression | "..." Expression .
MapValue    = "#{" [ MapEntry { "," MapEntry } [ "," ] ] "}" .
MapEntry    = Expression ":" Expression .
SetValue    = "#[" [ Expression { "," Expression } [ "," ] ] "]" .
CollectionValue = ArrayValue | MapValue | SetValue .
```

[types.collection.kinds] **Approved.** The prelude has three collection types, all immutable: `Array<T>` (ordered), `Map<K, V>` (values by key) and `Set<T>` (unique values).

[types.array.literal] **Approved.** An array value is written `[1i, 2i]`, a map value `#{ "price": 10.0d, "tax": 0.2d }` and a set value `#["EUR", "USD"]`. The trailing-comma rule of [lexical.comma.multi_line] applies.

[types.collection.items] **Draft.** All items of an array or set value have one type, and all keys and all values of a map value have one type each. Forced by the single type parameters of `Array<T>`, `Set<T>` and `Map<K, V>`, and by [types.subtype.none].

[types.array.spread] **Approved.** `...items` in an array value puts the items of the array `items` at that place: `[first, ...rest]`.

[types.array.spread.count] **Provisional.** An array value may hold any number of spreads: `[...first, ...second]`. A map value and a set value have none: a spread in either is a compile error, and `Map.merge` and `Set.union` give the union. In a map, the order of spreads would silently decide which value wins.

[types.collection.empty] **Approved.** An empty array `[]` is allowed where the type is given, such as a field of a known record type. An empty collection whose type nothing gives is made with a typed function: `Map.empty<String, Decimal>()`.

[types.collection.empty.literal] **Provisional.** An empty array, map or set is written `[]`, `#{}` or `#[]` where the context fixes its type. Where nothing fixes the type, a program must use a typed function, such as `Map.empty<String, Decimal>()`.

See [expressions.form.no_index].

[types.map.key] **Provisional.** A map key or a set item may be of any type that `==` applies to. A type that holds a function value can't be a key or an item ([expressions.comparison.functions]).

[types.map.duplicate] **Provisional.** A key written twice as the same literal in a map value, or an item written twice as the same literal in a set value, is a compile error at the second one. When keys are not literals and two of them are equal at run time, the entry keeps its first position and takes the last value, and a repeated item is kept once. Follows [types.record.field.duplicate] and the rule against silent bugs.

[types.map.order] **Provisional.** Library functions visit map entries and set items in insertion order ([prelude.map.order], [prelude.set.order]).

```tero
// Valid
type Prices = {
  currencies: Set<String>,
  rates: Map<String, Decimal>,
  amounts: Array<Decimal>,
};

fn Prices.default() -> Prices {
  return Prices {
    currencies: #["EUR", "USD"],
    rates: #{ "price": 10.0d, "tax": 0.2d },
    amounts: [],
  };
}

fn Prices.add(prices: Prices, amount: Decimal) -> Prices {
  return Prices { amounts: [...prices.amounts, amount], ...prices };
}
```

```tero
// Invalid: [expressions.form.no_index]
fn first_amount(prices: Prices) -> Decimal {
  return prices.amounts[0i];
}
```

```tero
// Invalid: [types.collection.items]
fn amounts() -> Array<Decimal> {
  return [1.0d, 2.0f];
}
```

```tero
// Invalid: [types.array.spread.count]
fn combined(first: Map<String, Int>, second: Map<String, Int>) -> Map<String, Int> {
  return #{ ...first, ...second };
}
```

```tero
// Invalid: [types.map.duplicate]
let prices = #{ "lamp": 10i, "desk": 40i, "lamp": 12i };
```

## 6.14 Function types

Status: Approved.

`FunctionType` is in 6.4.

[types.function.form] **Approved.** A function type is written like a function value: `(Invoice) => Bool`, `() => Date`, `(Int, Int) => Int`.

[types.function.value] **Approved.** Functions are values. A function value can capture values from where it's written.

See [expressions.comparison.functions] and [expressions.call.function_value].

[types.function.effects] **Approved.** A function type carries no capabilities and no failures: `(Invoice) => Bool`. A function value can't fail ([failures.lambda.no_fail]), so a call to a function value can't fail and is never marked. *Note:* where a function value's capabilities belong is in [expressions.function.effects]. Which function values can be stored or returned is in [capabilities.lambda.escape] and [capabilities.lambda.escape_check].

```tero
// Valid
type Rule = {
  name: String,
  applies: (Invoice) => Bool,
};

fn Rule.above(limit: Decimal) -> Rule {
  return Rule { name: "above", applies: (invoice) => invoice.amount > limit };
}
```

```tero
// Invalid: [expressions.comparison.functions]
fn same_check(first: Rule, second: Rule) -> Bool {
  return first.applies == second.applies;
}
```

## 6.15 Non-zero types

Status: Provisional.

[types.nonzero.form] **Approved.** `NonZero<T>` is the type of values of `T` that aren't zero. `NonZero.from(n)` makes one and returns `Option<NonZero<T>>`, which is `Option.None` when `n` is zero.

See [expressions.arithmetic.divisor].

[types.nonzero.args] **Provisional.** `T` is `Int` or `Decimal`, the types where dividing by zero is a defect. A `NonZero<Float>` or a `NonZero` of a brand is a compile error: Float divides by IEEE ([prelude.float.ieee]), and brands have no `/` ([expressions.arithmetic.brand_limits]).

[types.nonzero.literal] **Provisional.** A number literal that isn't zero is accepted where `NonZero<T>` is expected: `total / 2i`. A `-` written directly before a non-zero number literal, with no white space between them, also counts as a literal here: `total / -2i`. A zero literal there, `-0i` included, is a compile error. `- 2i`, with white space, isn't a literal and is rejected.

[types.nonzero.read] **Provisional.** A program reads the `T` inside a `NonZero<T>` with `NonZero.value` ([prelude.nonzero.value]).

```tero
// Valid
fn average(total: Int, count: Int) -> Option<Int> {
  return match NonZero.from(count) {
    Option.Some { value } => Option.Some { value: total / value },
    Option.None => Option.None,
  };
}
```

```tero
// Invalid: [expressions.arithmetic.divisor]
fn average(total: Int, count: Int) -> Int {
  return total / count;
}
```

```tero
// Valid
fn negative_divisors() -> Array<Int> {
  return [7i / -2i, Int.remainder(-7i, -2i)];
}
```

```tero
// Invalid: [types.nonzero.args]
type Share = { by: NonZero<Float> };
```

## 6.16 Equality and ordering

Status: Draft.

See [expressions.comparison.equality], [expressions.comparison.same_type], [expressions.comparison.variants], [expressions.comparison.functions], [expressions.comparison.function_fields], [expressions.comparison.collections] and [expressions.comparison.nan].

[types.equality.decimal] **Provisional.** `==` on Decimal values compares their numeric value: `2.5d == 2.50d` is true. The scale affects only the text ([lexical.interpolation.text]).

[types.equality.time] **Draft.** `==` on two time values compares them field by field, as Temporal's `equals` does. Two `ZonedDateTime` values are equal when their moment and their zone are equal. Two durations are equal when each unit is equal: `PT1H` isn't equal to `PT60M`. Forced by: [expressions.comparison.equality].

See [expressions.comparison.ordering], [expressions.comparison.time_order], [expressions.comparison.duration_order], [expressions.comparison.string_order] and [expressions.comparison.more_ordering].

*Note:* The time types other than `MonthDay` and `TimeZone` have built-in ordering, as Temporal's `compare` functions order them (chapter 7).

[types.ordering.sort] **Approved.** Sorting values of any other type takes a compare function (chapter 17).

[types.equality.hook.none] **Approved.** A program can't define its own equality or ordering. There's no operator overloading and no function found by name.

```tero
// Valid
fn cheaper(first: Decimal, second: Decimal) -> Bool {
  return first < second;
}

fn same_stage(first: Stage, second: Stage) -> Bool {
  return first == second;
}

fn same_price() -> Bool {
  return 2.5d == 2.50d;
}
```

```tero
// Invalid: [expressions.comparison.ordering]
fn earlier(first: Stage, second: Stage) -> Bool {
  return first < second;
}
```

```tero
// Invalid: [expressions.comparison.function_fields]
fn same_rule(first: Rule, second: Rule) -> Bool {
  return first == second;
}
```