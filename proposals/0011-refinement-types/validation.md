# 0011 · Validation and decoding

[Proposal and open questions](README.md) · [Reference](../../spec/README.md)

Examples use [Port](README.md#decision-requested) and the [type system examples](architecture.md) for `Positive`, `Interval` and `Entry<T>`.

## Runtime validators

Use one prelude namespace for named, inline, generic and dependent refinements. No validator is generated in a user type's namespace.

```tero
// Valid under this proposal
fn validate(n: Int) -> Option<Positive> {
  return Refine.from(n);
}

fn within_limit(limit: Int, n: Int) -> Option<Int where (x) => x <= limit> {
  return Refine.from(n);
}

fn positive_or_one(n: Int) -> Positive {
  return match Refine.is<Positive>(n) {
    true => n,
    false => 1i,
  };
}
```

| Operation | Input and result |
|---|---|
| `Refine.from<T>(input)` | Check the candidate against `T`. Return the same value in `Option.Some` on success or `Option.None` on rejection. |
| `Refine.validate<T>(input)` | Require `Result<Unit, E>` for each outstanding check. Return `T` on success or raise a typed refinement failure at the first rejection. Mark the call with `try` or `catch` [failures.type.sum] [failures.try.marked]. Preserve the reason supplied by a typed predicate. |
| `Refine.is<T>(input)` | Return `Bool`. The true branch establishes `T` for the checked value. |

The candidate must have the underlying type. A validator cannot forge a brand or bypass [types.opaque.build]. Evaluate the candidate once. Use the predicate's actual dependencies at the call site. Specialize the check without run-time type reflection [types.static.erased] [modules.program.specialise].

Write the target explicitly only where inference needs it [types.generic.explicit]. `validate` gets it from the return type. `Refine.is` returns only `Bool`, so its target is explicit. A standalone binding can use `let checked = Refine.from<Positive>(n);` because later uses do not supply the target.

### Detailed failures

A predicate can return `Bool` for a yes-or-no decision or `Result<Unit, E>` for a decision with a typed reason [types.refinement.predicate] (proposed). Use one `where` clause in either case.

```tero
// Valid under this proposal
type NameFailure =
  | Empty
  | TooShort { minimum: Int }
  | TooLong { maximum: Int };

fails NameFailure
fn validate_name(name: String) -> Unit {
  match String.length(name) {
    0i => fail NameFailure.Empty,
    1i..=2i => fail NameFailure.TooShort { minimum: 3i },
    51i.. => fail NameFailure.TooLong { maximum: 50i },
    _ => (),
  };
}

type Name = String where (name) => catch validate_name(name);

fails NameFailure
fn checked_name(text: String) -> Name {
  return try Refine.validate(text);
}
```

The helper can fail. The predicate cannot: `catch` returns the outcome as data [failures.catch.result] [failures.lambda.no_fail]. For this target, `Refine.validate` passes on the original `NameFailure` value, including its payload [prelude.refine.validate] (proposed). No second evaluation is needed to learn the reason.

| Predicate returns | `Refine.is` | `Refine.from` | `Refine.validate` |
|---|---|---|---|
| `true` | `true` | `Option.Some` | Compile error: Boolean predicate |
| `false` | `false` | `Option.None` | Compile error: Boolean predicate |
| `Result.Ok { value: () }` | `true` | `Option.Some` | Validated value |
| `Result.Err { error }` | `false` | `Option.None` | Fail with the typed reason |

Check eligibility before evaluation. Calling `Refine.validate` on a Boolean refinement such as `Positive` is a compile error [prelude.refine.validate], even for a known positive literal. Point to the predicate and suggest `Refine.from` or `Refine.is`. The compiler never invents an error value.

Test `""`, `"Al"`, `"Ada"` and a 51-character string. All three operations must agree on acceptance. For `"Al"`, check the exact failure `NameFailure.TooShort { minimum: 3i }`. Reject `Result<Bool, E>` as a predicate result: it would introduce a second rejection channel inside `Result.Ok`.

### Redundant validation

Reject `Refine.validate` when the mandatory proof rules establish every requirement [prelude.refine.validate]. The call has no possible failure, so neither `try` nor `catch` applies [failures.try.extra] [failures.catch.nothing]. Removing the marker alone does not make the call valid. Use the value or constructor directly.

```tero
// Invalid: [failures.try.extra]
fn redundant(name: Name) -> Name {
  return try Refine.validate(name);
}
```

```tero
// Valid under this proposal
fn already_checked(name: Name) -> Name {
  return name;
}
```

Test the typed `Name` predicate above to isolate redundancy from the Boolean predicate restriction. Apply the same check to a record whose fields are all proven. Optimization cannot change eligibility.

### Mixed records

Determine the outstanding checks at the construction site [prelude.refine.construct]. A Boolean field predicate is allowed when the compiler has already established it. Only checks that can still reject the input need typed reasons. Apply this rule recursively, including dependent fields affected by a spread.

```tero
// Valid under this proposal
type LineItem = {
  name: Name,
  quantity: Positive,
};

fails NameFailure
fn create_item(name: String, quantity: Positive) -> LineItem {
  return try Refine.validate(LineItem { name, quantity });
}
```

The quantity is proven at entry. Only `Name` needs validation, so the call can fail with `NameFailure` alone.

```tero
// Invalid: [prelude.refine.validate] (proposed)
fails NameFailure
fn unchecked_item(name: String, quantity: Int) -> LineItem {
  return try Refine.validate(LineItem { name, quantity });
}
```

Point at `quantity`: the outstanding `Positive` check returns `Bool`. Establish positivity before the call or use `Refine.from` for the whole construction. Test that a branch proving `quantity > 0i` makes the same construction valid.

### Handling failures

`Refine.validate` follows ordinary failing-call rules [failures.try.marked]. Its possible failures are the distinct failure types of the outstanding checks, including nested checks. A type contributed by several fields appears once. The first rejection supplies the original failure value. No validation-specific wrapper is added.

For example, use `Name` above with a second typed refinement:

```tero
// Valid under this proposal
type QuantityFailure = | NotPositive;

fails QuantityFailure
fn validate_quantity(n: Int) -> Unit {
  match n > 0i {
    true => (),
    false => fail QuantityFailure.NotPositive,
  };
}

type Quantity = Int where (n) => catch validate_quantity(n);
type Purchase = { name: Name, quantity: Quantity };

fails NameFailure, QuantityFailure
fn create_purchase(name: String, quantity: Int) -> Purchase {
  return try Refine.validate(Purchase { name, quantity });
}

fn check_purchase(
  name: String,
  quantity: Int,
) -> Result<Purchase, NameFailure | QuantityFailure> {
  return catch Refine.validate(Purchase { name, quantity });
}
```

With `try` the enclosing function declares every propagated failure in its `fails` line [failures.try.passes_on]. With `catch` the call produces an ordinary `Result` whose error type is the caught type or union [failures.catch.result] [failures.catch.error_type]. Test an unmarked call, a missing failure in the signature, and two fields that both report `NameFailure`. In the last case `catch` has a single error type.

`Refine.validate` never adds a field path, index or wrapper. If `billing_name` and `shipping_name` both reject an empty string with `NameFailure.Empty`, callers receive exactly `NameFailure.Empty` in either case. Test both fields through `try` and `catch`. Applications that need to distinguish them can declare field-specific failure variants or carry a location in their own payload. JSON decoding reports paths through its existing `JsonFailure` contract [json.codec.decode].

### Checked record construction

Allow either a proof before construction or a constructor directly inside `Refine.from` or, for typed predicates, `Refine.validate` [prelude.refine.construct] (proposed).

```tero
// Valid under this proposal
fn interval_with_proof(minimum: Int, maximum: Int) -> Option<Interval> {
  return match maximum >= minimum {
    true => Option.Some { value: Interval { minimum, maximum } },
    false => Option.None,
  };
}

fn checked_interval(minimum: Int, maximum: Int) -> Option<Interval> {
  return Refine.from(Interval { minimum, maximum });
}
```

The first function proves the relationship before building the record. In the second, the constructor names the target. Evaluate the field inputs once in ordinary evaluation order, then validate outstanding predicates in dependency order. For `Refine.from`, return `Option.None` on rejection. Only on success construct the `Interval` and return it in `Option.Some`. No unchecked record exists as a Tero value.

Only refinement obligations can be deferred. Missing or duplicate fields, incorrect underlying types, nominal mismatches and inaccessible opaque constructors remain compile errors. A standalone `let candidate = Interval { minimum, maximum };` still requires proof at that statement. A later validator cannot make it legal. Test that both functions agree for equal, ordered and reversed bounds and that a failing dependent check never exposes a partial record.

### Nested checked construction

Extend the checked construction context through nested constructors and collection literals [prelude.refine.construct]. One outer `Refine.from` can discharge every outstanding refinement obligation in the construction tree. `Refine.validate` requires typed reasons for every outstanding check.

```tero
// Valid under this proposal
type Product = {
  name: String where (s) => String.length(s) > 0i,
  quantity: Positive,
};

type Order = { products: Array<Product> };

fn create_order(name: String, quantity: Int) -> Option<Order> {
  return Refine.from(Order {
    products: [
      Product { name, quantity },
    ],
  });
}
```

Evaluate inputs once, left to right [expressions.order.operands]. Skip proven checks. A rejection anywhere invalidates the whole construction: `Refine.from` returns `Option.None` and `Refine.validate` reports the first failure. No partially checked value can escape, including through a call: ordinary functions still require valid arguments before invocation. Test an empty name, a zero quantity, a valid order and a nested field with the wrong underlying type. Only the last case is a type error.

### Recursive validation

All three validators check nested requirements [prelude.refine.recursive] (proposed). Walk corresponding fields, active variant payloads, collection elements, map keys and values. Preserve nominal identity at each level. Check dependent conditions against the actual fields of the candidate.

```tero
// Valid under this proposal
fn validate_entries(
  entries: Map<String, Array<Entry<Int>>>,
) -> Option<Map<String, Array<Entry<Positive>>>> {
  return Refine.from(entries);
}
```

Here only the entry keys need checking. Stop at the first failure. On success, reuse the original data without rebuilding the map, arrays or records. Skip checks already proven. When the entire target is proven, `Refine.is` and `Refine.from` need no traversal and `Refine.validate` is redundant. A guarantee about array length alone does not establish a condition on its elements. An empty array satisfies every element requirement but fails a non-empty requirement.

For `Entry<Positive>`, compare `Refine.is` and `Refine.from` on empty input, a zero in the first or last entry, and valid nested data. Reject `Refine.validate` when it would need to check `Positive`. Repeat with `Entry<Name>` and verify that all three agree on acceptance. Verify that a successful `Refine.is` branch can use the original binding at the target type. Inspect lowering for redundant traversals and reconstruction [prelude.refine.recursive].

## Deserialization

Every producer of a refined value must establish its guarantees. `Json.decode` and `Json.to_value` check refinements recursively during decoding [json.codec.refined] (proposed). Decode the underlying values and establish dependencies before testing a dependent field, regardless of JSON member order. Never expose a partially validated record. Preserve opaque construction restrictions [json.codec.opaque].

```tero
// Valid under this proposal
from "@tero/json" import { Json, JsonFailure };

type Server = {
  host: String where (s) => String.length(s) > 0i,
  port: Port,
};

fails JsonFailure
fn decode_server(body: String) -> Server {
  return try Json.decode(body);
}
```

Decoding `{"host":"localhost","port":70000}` fails with `JsonFailure.Mismatch { path: "/port", expected: "Port" }`. Use the JSON Pointer of the failing value [json.codec.decode]. For the same server at index two of a `servers` array, report `/servers/2/port`. Encoding uses the underlying wire shape [json.codec.shape]. No refinement metadata is serialized.

Test both decoding entry points with valid and invalid nested values. Decode an `Interval` with `maximum` before `minimum` and in reverse order. Both orders must reject a maximum below the minimum at `/maximum`. Round-trip valid input and verify the wire shape [json.codec.refined].
