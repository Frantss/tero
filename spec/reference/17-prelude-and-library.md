# 17. Prelude and library

Status: Draft.

The prelude is the set of names that every module can use without an import. This chapter lists them and the functions in the namespace of each prelude type. The standard modules that a program imports, such as `"@tero/host"` and `"@tero/json"`, are in chapter 19.

Signatures are written as function declarations (chapter 10). A rule marked Draft, Provisional or Approved fixes only what it states.

## 17.1 Contents and conventions

Status: Provisional.

[prelude.contents] **Provisional.** The prelude holds only built-in types and their operations: the primitive types `Bool`, `Int`, `Float`, `Decimal`, `String`, `Unit` and `Never`, and `Option`, `Result`, `Array`, `Map`, `Set`, `Ordering`, `Entry`, `Partition`, `Split`, `Outcomes`, `NonZero`, the time types `Instant`, `ZonedDateTime`, `DateTime`, `Date`, `Time`, `YearMonth`, `MonthDay`, `Duration` and `TimeZone` (17.14), `ExitCode`, `Address`, `Snapshot`, `FinalSnapshot`, `Machine`, `Tasks`, `TimedOut`, `MachineEnded` and `TemporalFailure`. A program imports every other name (chapter 4). *Note:* this rule was Approved without `Ordering`, `Entry`, `Partition`, `Split` and `Outcomes` (17.12). With them added, it's Provisional.

[prelude.no_import] **Approved.** Prelude names are in scope in every file without an import.

[prelude.name_clash] **Provisional.** A program must not declare a top-level name that the prelude uses. It's a compile error.

```tero
// Valid
fn first_invoice(invoices: Array<Invoice>) -> Option<Invoice> {
  return Array.get(invoices, 0i);
}
```

### Conventions

[prelude.library.namespace] **Provisional.** Every library function is in the namespace of the type it's about. A function that takes a value of that type takes it first, so the function works as a pipe step: `items |> Array.filter(%, test)`. A function that makes a value, such as `Array.empty`, or that works on an array of the type's values, such as `Int.sum`, is also in that type's namespace.

[prelude.library.tables] **Provisional.** Each section lists its functions in a table with the signature, the meaning and the tier of each function. A signature that starts with `fails E` has that `fails` line above `fn`. The meaning column is normative, with the rules after the table. In the meaning column, "out of range" means that the function gives `Option.None`.

[prelude.library.tiers] **Provisional.** Each function has a tier. **Core**: in nearly every surveyed standard library, and common programs need it. **Common**: in most surveyed libraries. **Nice**: useful, and in few libraries. An implementation provides the functions of all three tiers, Core first. *Note:* the tiers record the survey that chose the functions. When the library is revisited, Nice functions are the first candidates to remove.

[prelude.library.function_values] **Provisional.** A library function that visits items calls the function value it receives once for each item, in item order, unless its row or rule says otherwise. A compare function may be called any number of times, in any order. *Note:* a function value can't fail ([failures.lambda.no_fail]), but it may use capabilities ([expressions.function.effects]).

[prelude.library.eager] **Provisional.** Every library function is eager: it gives a complete value. There is no lazy sequence or iterator type. A program reads a large input piece by piece through capability operations, such as `Fs.read_line` (19.4).

[prelude.library.out_of_range] **Provisional.** A function that reads one item by position or by key gives `Option.None` when there is no such item. A function that takes a part of a range clamps the range to the value. A call with an argument that is wrong for every value, such as a radix of `1i`, is a defect. Each section states which functions do which.

[prelude.number.convert] **Provisional.** A conversion between `Int`, `Float` and `Decimal` is in the namespace of the source type, and its name says the result type: `Int.to_decimal(count)`, `Float.to_int(ratio)`. A conversion to an exact type that can lose information gives an `Option`: `Float.to_int`, `Float.to_decimal` and `Decimal.to_int` give `Option.None` when no exact result exists. A conversion to `Float` gives the nearest `Float`: `Int.to_float`, `Decimal.to_float`. No conversion rounds on its own. Rounding is a separate call: `Float.to_int(Float.round(ratio))`. There are no conversion functions in the namespace of the target type, such as `Decimal.from_int`.

[prelude.number.text] **Provisional.** A function that parses text into a number or a `Bool` gives an `Option`: `Option.None` when the text doesn't have the value's form. A parser whose failure has a useful reason fails instead: the time `from` functions ([prelude.time.from]) and `Json.parse` ([json.parse.failure]). The `to_string` function of a number type gives the same text as interpolation ([lexical.interpolation.text]).

[prelude.number.aggregate] **Provisional.** The sum, product, smallest and largest of an array of numbers are functions in the number type's namespace that take the array: `Int.sum(counts)`, `Decimal.largest(amounts)`. There's no `Array.sum`: generic code can't call number operations ([types.generic.noclass]).

[prelude.number.clamp] **Provisional.** `clamp(value, low, high)` gives `low` when `value` is below `low`, `high` when it's above `high`, and `value` otherwise. A `low` greater than `high` is a defect.

```tero
// Valid
fn line_amount(quantity: Int, price: Decimal) -> Decimal {
  return Int.to_decimal(quantity) * price;
}
```

```tero
// Invalid: [prelude.number.convert]
fn line_amount(quantity: Int, price: Decimal) -> Decimal {
  return Decimal.from_int(quantity) * price;
}
```

### Never

| Function | Meaning | Tier |
|---|---|---|
| `fn Never.unreachable(reason: String) -> Never` | Stops the program with the given reason and the call's source position ([memory.defect.explicit]) | Core |

## 17.2 Bool

Status: Provisional.

`Bool` is defined in chapter 6. `and`, `or` and `not` are operators (7.5). Interpolation prints a `Bool`.

| Function | Meaning | Tier |
|---|---|---|
| `fn Bool.to_string(value: Bool) -> String` | `"true"` or `"false"` | Common |
| `fn Bool.parse(text: String) -> Option<Bool>` | the Bool that `text` names | Common |

[prelude.bool.parse] **Provisional.** `Bool.parse` accepts exactly `"true"` and `"false"`. Any other text, such as `"True"` or `" true"`, gives `Option.None`.

```tero
// Valid
fn flag(text: String) -> Bool {
  return Option.value_or(Bool.parse(text), false);
}
```

## 17.3 Int

Status: Provisional.

`Int` is a 64-bit signed integer ([types.int.range]).

| Function | Meaning | Tier |
|---|---|---|
| `fn Int.to_string(value: Int) -> String` | decimal digits, as interpolation | Core |
| `fn Int.parse(text: String) -> Option<Int>` | the Int that `text` writes in decimal ([prelude.int.parse]) | Core |
| `fn Int.to_string_radix(value: Int, radix: Int) -> String` | digits in base `radix` ([prelude.int.radix]) | Nice |
| `fn Int.parse_radix(text: String, radix: Int) -> Option<Int>` | the Int that `text` writes in base `radix` | Nice |
| `fn Int.abs(value: Int) -> Int` | the absolute value | Core |
| `fn Int.min(value: Int, other: Int) -> Int` | the smaller value | Core |
| `fn Int.max(value: Int, other: Int) -> Int` | the larger value | Core |
| `fn Int.clamp(value: Int, low: Int, high: Int) -> Int` | `value` limited to `low` to `high` ([prelude.number.clamp]) | Common |
| `fn Int.compare(value: Int, other: Int) -> Ordering` | numeric order, as `<` ([prelude.ordering.compare_functions]) | Core |
| `fn Int.sign(value: Int) -> Int` | `-1i`, `0i` or `1i` | Common |
| `fn Int.remainder(value: Int, divisor: NonZero<Int>) -> Int` | remainder with the sign of `value` ([prelude.int.division]) | Core |
| `fn Int.modulo(value: Int, divisor: NonZero<Int>) -> Int` | remainder with the sign of `divisor` | Common |
| `fn Int.floor_divide(value: Int, divisor: NonZero<Int>) -> Int` | quotient rounded toward negative infinity | Nice |
| `fn Int.power(base: Int, exponent: Int) -> Int` | `base` multiplied by itself `exponent` times | Common |
| `fn Int.is_even(value: Int) -> Bool` | `value` is divisible by 2 | Common |
| `fn Int.is_odd(value: Int) -> Bool` | `value` isn't divisible by 2 | Common |
| `fn Int.sum(items: Array<Int>) -> Int` | the sum of the items | Core |
| `fn Int.product(items: Array<Int>) -> Int` | the product of the items | Common |
| `fn Int.smallest(items: Array<Int>) -> Option<Int>` | the smallest item | Core |
| `fn Int.largest(items: Array<Int>) -> Option<Int>` | the largest item | Core |
| `fn Int.to_float(value: Int) -> Float` | the nearest Float ([prelude.number.convert]) | Core |
| `fn Int.to_decimal(value: Int) -> Decimal` | the same number, exact, with no decimal places | Core |
| `fn Int.max_value() -> Int` | 2^63 - 1 | Common |
| `fn Int.min_value() -> Int` | -2^63 | Common |
| `fn Int.bit_and(value: Int, other: Int) -> Int` | bitwise and ([prelude.int.bits]) | Common |
| `fn Int.bit_or(value: Int, other: Int) -> Int` | bitwise or | Common |
| `fn Int.bit_xor(value: Int, other: Int) -> Int` | bitwise exclusive or | Common |
| `fn Int.bit_not(value: Int) -> Int` | every bit inverted | Common |
| `fn Int.shift_left(value: Int, count: Int) -> Int` | bits moved `count` places up | Common |
| `fn Int.shift_right(value: Int, count: Int) -> Int` | bits moved `count` places down, keeping the sign | Common |
| `fn Int.add_checked(value: Int, other: Int) -> Option<Int>` | `value + other`, or `Option.None` on overflow ([prelude.int.checked]) | Nice |
| `fn Int.subtract_checked(value: Int, other: Int) -> Option<Int>` | `value - other`, or `Option.None` on overflow | Nice |
| `fn Int.multiply_checked(value: Int, other: Int) -> Option<Int>` | `value * other`, or `Option.None` on overflow | Nice |
| `fn Int.gcd(value: Int, other: Int) -> Int` | the greatest common divisor ([prelude.int.gcd]) | Nice |

See [expressions.arithmetic.no_remainder].

[prelude.int.remainder_divisor] **Provisional.** The divisor of `Int.remainder` has the type `NonZero<Int>`: `fn Int.remainder(value: Int, divisor: NonZero<Int>) -> Int`.

[prelude.int.parse] **Provisional.** `Int.parse` accepts an optional `-` followed by one or more digits `0` to `9`, and nothing else: no `+`, no white space and no `_`. Text whose value is outside the range of `Int` gives `Option.None`. `Int.parse_radix` accepts an optional `-` followed by one or more digits of the radix. The digits from 10 up are the letters `a` to `z`, in either case.

[prelude.int.radix] **Provisional.** `Int.to_string_radix` writes the digits from 10 up as the lower-case letters `a` to `z`, and a negative value with a leading `-`. A radix outside 2 to 36, given to `Int.to_string_radix` or `Int.parse_radix`, is a defect.

[prelude.int.division] **Provisional.** `Int.remainder` has the sign of `value`: `Int.remainder(-7i, 2i)` is `-1i`. `Int.modulo` has the sign of `divisor`: `Int.modulo(-7i, 2i)` is `1i`. `Int.floor_divide` rounds toward negative infinity: `Int.floor_divide(-7i, 2i)` is `-4i`. A result outside the range of `Int`, such as `Int.floor_divide(Int.min_value(), -1i)`, is a defect ([memory.defect.overflow]).

[prelude.int.defects] **Provisional.** These calls are defects: `Int.abs` of `Int.min_value()`; `Int.power` with a negative exponent, or with a result outside the range of `Int`; `Int.shift_left` and `Int.shift_right` with a `count` outside 0 to 63.

`Int.sum` starts at `0i` and adds each item from left to right. `Int.product` starts at `1i` and multiplies by each item from left to right. An implementation must check the result of each addition or multiplication. The first result outside the range of `Int` is a defect, even if later items would bring the result back into range. This includes a later `0i` in a product.

[prelude.int.bits] **Provisional.** The bit functions treat an `Int` as 64-bit two's complement. `Int.shift_left` drops the bits moved past bit 63, and it isn't a defect. `Int.shift_right` keeps the sign: `Int.shift_right(-8i, 1i)` is `-4i`.

[prelude.int.checked] **Provisional.** `Int.add_checked`, `Int.subtract_checked` and `Int.multiply_checked` give `Option.None` where `+`, `-` and `*` would be an overflow defect.

[prelude.int.gcd] **Provisional.** `Int.gcd` gives the greatest common divisor as a value of 0 or more. `Int.gcd(0i, 0i)` is `0i`. A result of 2^63, which `Int` can't hold, is a defect.

[prelude.int.empty] **Provisional.** For an empty array, `Int.sum` gives `0i`, `Int.product` gives `1i`, and `Int.smallest` and `Int.largest` give `Option.None`.

```tero
// Valid
fn is_even(count: Int) -> Bool {
  return Int.remainder(count, 2i) == 0i;
}
```

*Note:* `2i` is accepted as a `NonZero<Int>` ([types.nonzero.literal]).

```tero
// Invalid: [expressions.arithmetic.no_remainder]
fn is_even(count: Int) -> Bool {
  return count % 2i == 0i;
}
```

```tero
// Valid
fn port_or_default(text: String) -> Int {
  return Option.value_or(Int.parse(text), 8_080i);
}
```

## 17.4 Float

Status: Provisional.

`Float` is an IEEE 754 binary64 number ([types.float.ieee]).

| Function | Meaning | Tier |
|---|---|---|
| `fn Float.to_string(value: Float) -> String` | the text of [lexical.interpolation.text]: the shortest digits that read back as the same value, in plain decimal notation with `.0` kept, and an exponent form from 10^21 or below 10^-6 | Core |
| `fn Float.parse(text: String) -> Option<Float>` | the Float that `text` writes ([prelude.float.text]) | Core |
| `fn Float.to_fixed(value: Float, decimals: Int) -> String` | text with exactly `decimals` digits after the point ([prelude.float.to_fixed]) | Common |
| `fn Float.abs(value: Float) -> Float` | the absolute value | Core |
| `fn Float.sign(value: Float) -> Float` | `-1.0f`, `0.0f` or `1.0f`; NaN for NaN; a zero keeps its sign | Core |
| `fn Float.min(value: Float, other: Float) -> Float` | the smaller value; NaN when either is NaN | Core |
| `fn Float.max(value: Float, other: Float) -> Float` | the larger value; NaN when either is NaN | Core |
| `fn Float.clamp(value: Float, low: Float, high: Float) -> Float` | `value` limited to `low` to `high` ([prelude.number.clamp]) | Common |
| `fn Float.compare(value: Float, other: Float) -> Ordering` | IEEE 754 total order ([prelude.float.compare]) | Core |
| `fn Float.floor(value: Float) -> Float` | rounded toward negative infinity | Core |
| `fn Float.ceil(value: Float) -> Float` | rounded toward positive infinity | Core |
| `fn Float.truncate(value: Float) -> Float` | rounded toward zero | Core |
| `fn Float.round(value: Float) -> Float` | rounded to the nearest whole value, half away from zero | Core |
| `fn Float.to_int(value: Float) -> Option<Int>` | the Int, for a finite whole value in range ([prelude.float.convert]) | Core |
| `fn Float.to_decimal(value: Float) -> Option<Decimal>` | the Decimal equal to `Float.to_string(value)`, by value ([prelude.float.convert]) | Common |
| `fn Float.sqrt(value: Float) -> Float` | the square root | Core |
| `fn Float.exp(value: Float) -> Float` | e raised to `value` | Core |
| `fn Float.ln(value: Float) -> Float` | the natural logarithm | Core |
| `fn Float.power(base: Float, exponent: Float) -> Float` | `base` raised to `exponent` | Core |
| `fn Float.log10(value: Float) -> Float` | the base-10 logarithm | Common |
| `fn Float.log2(value: Float) -> Float` | the base-2 logarithm | Common |
| `fn Float.sin(value: Float) -> Float` | the sine, in radians | Common |
| `fn Float.cos(value: Float) -> Float` | the cosine, in radians | Common |
| `fn Float.tan(value: Float) -> Float` | the tangent, in radians | Common |
| `fn Float.asin(value: Float) -> Float` | the arc sine, in radians | Common |
| `fn Float.acos(value: Float) -> Float` | the arc cosine, in radians | Common |
| `fn Float.atan(value: Float) -> Float` | the arc tangent, in radians | Common |
| `fn Float.atan2(y: Float, x: Float) -> Float` | the angle of the point (`x`, `y`), in radians | Common |
| `fn Float.pi() -> Float` | π | Common |
| `fn Float.e() -> Float` | e | Common |
| `fn Float.is_nan(value: Float) -> Bool` | `value` is NaN | Common |
| `fn Float.is_finite(value: Float) -> Bool` | `value` is neither NaN nor infinite | Common |
| `fn Float.nan() -> Float` | a NaN | Nice |
| `fn Float.infinity() -> Float` | positive infinity | Nice |
| `fn Float.sum(items: Array<Float>) -> Float` | the sum, added left to right ([prelude.float.aggregate]) | Core |
| `fn Float.product(items: Array<Float>) -> Float` | the product, multiplied left to right | Nice |
| `fn Float.smallest(items: Array<Float>) -> Option<Float>` | the smallest item by `Float.compare` | Core |
| `fn Float.largest(items: Array<Float>) -> Option<Float>` | the largest item by `Float.compare` | Core |
| `fn Float.hypot(value: Float, other: Float) -> Float` | the square root of the sum of the squares | Nice |
| `fn Float.cbrt(value: Float) -> Float` | the cube root | Nice |

[prelude.float.ieee] **Provisional.** The Float functions follow IEEE 754 binary64 arithmetic. A result that has no real value is NaN, not `Option.None` and not a defect: `Float.sqrt(-1.0f)` is NaN. `Float.ln(0.0f)` is negative infinity.

[prelude.float.text] **Provisional.** `Float.parse` accepts an optional `-`, one or more digits, an optional `.` followed by one or more digits, and an optional exponent: `e` or `E`, an optional sign, and one or more digits. It accepts nothing else: no `+` at the start, no white space, no `_`, no `NaN` and no infinity. It reads every text that `Float.to_string` writes: `1000.0`, `0.001`, `1.0e21` and `1.5e-10`. Text whose value is too large for a finite Float gives `Option.None`. Text with more digits than a Float holds gives the nearest Float.

[prelude.float.to_fixed] **Provisional.** `Float.to_fixed(value, decimals)` writes `value` with exactly `decimals` digits after the point, rounded half to even, and no exponent. With `0i` decimals there's no point. A negative `decimals` is a defect. NaN and the infinities are written as `Float.to_string` writes them.

[prelude.float.round] **Provisional.** `Float.round` rounds half away from zero: `Float.round(2.5f)` is `3.0f`, and `Float.round(-2.5f)` is `-3.0f`.

[prelude.float.compare] **Provisional.** `Float.compare` orders by the totalOrder predicate of IEEE 754: `-0.0f` comes before `0.0f`, and a NaN comes after positive infinity. `Float.smallest` and `Float.largest` use this order. *Note:* a sort needs a total order, or its result depends on the input order.

[prelude.float.convert] **Provisional.** `Float.to_int` gives `Option.Some` only for a finite whole value inside the range of `Int`: `Float.to_int(2.5f)` is `Option.None`. `Float.to_decimal` gives the Decimal that is equal to the Float's shortest text ([lexical.interpolation.text]), written without an exponent and with at least one fraction digit; it doesn't parse that text, so the exponent form of a Float doesn't matter: `Float.to_decimal(0.1f)` is `Option.Some { value: 0.1d }` and `Float.to_decimal(1.0e21f)` is `Option.Some` of `1000000000000000000000.0d`. It gives `Option.None` for NaN, for the infinities, and when the digits and the scale don't fit a Decimal (28 digits, scale 0 to 28): `Float.to_decimal(1.0e-30f)` is `Option.None`.

[prelude.float.aggregate] **Provisional.** `Float.sum` and `Float.product` combine the items from left to right, so the result is that of `+` or `*` in item order. For an empty array, `Float.sum` gives `0.0f`, `Float.product` gives `1.0f`, and `Float.smallest` and `Float.largest` give `Option.None`.

```tero
// Valid
fn rounded_score(score: Float) -> Option<Int> {
  return Float.to_int(Float.round(score));
}
```

```tero
// Invalid: [types.subtype.none]
fn rounded_score(score: Float) -> Int {
  return Float.to_int(Float.round(score));
}
```

## 17.5 Decimal

Status: Provisional.

`Decimal` is an exact decimal number with up to 28 significant digits ([types.decimal.precision]).

| Function | Meaning | Tier |
|---|---|---|
| `fn Decimal.to_string(value: Decimal) -> String` | digits, with the scale kept: `2.50` ([prelude.decimal.text]) | Core |
| `fn Decimal.parse(text: String) -> Option<Decimal>` | the Decimal that `text` writes | Core |
| `fn Decimal.abs(value: Decimal) -> Decimal` | the absolute value | Core |
| `fn Decimal.sign(value: Decimal) -> Decimal` | `-1.0d`, `0.0d` or `1.0d` | Core |
| `fn Decimal.min(value: Decimal, other: Decimal) -> Decimal` | the smaller value | Core |
| `fn Decimal.max(value: Decimal, other: Decimal) -> Decimal` | the larger value | Core |
| `fn Decimal.clamp(value: Decimal, low: Decimal, high: Decimal) -> Decimal` | `value` limited to `low` to `high` ([prelude.number.clamp]) | Common |
| `fn Decimal.compare(value: Decimal, other: Decimal) -> Ordering` | numeric order ([prelude.decimal.compare]) | Core |
| `fn Decimal.round(value: Decimal, places: Int) -> Decimal` | rounded to `places` decimal places, half to even ([prelude.decimal.round]) | Core |
| `fn Decimal.round_half_up(value: Decimal, places: Int) -> Decimal` | rounded to `places` decimal places, half away from zero | Common |
| `fn Decimal.floor(value: Decimal) -> Decimal` | the whole number toward negative infinity | Core |
| `fn Decimal.ceil(value: Decimal) -> Decimal` | the whole number toward positive infinity | Core |
| `fn Decimal.truncate(value: Decimal) -> Decimal` | the whole number toward zero | Core |
| `fn Decimal.to_int(value: Decimal) -> Option<Int>` | the Int, for a whole value in range ([prelude.decimal.convert]) | Core |
| `fn Decimal.to_float(value: Decimal) -> Float` | the nearest Float | Common |
| `fn Decimal.scale(value: Decimal) -> Int` | the number of decimal places kept ([prelude.decimal.scale]) | Nice |
| `fn Decimal.normalize(value: Decimal) -> Decimal` | the same number without trailing zeros | Nice |
| `fn Decimal.sum(items: Array<Decimal>) -> Decimal` | the sum of the items | Core |
| `fn Decimal.smallest(items: Array<Decimal>) -> Option<Decimal>` | the first smallest item | Common |
| `fn Decimal.largest(items: Array<Decimal>) -> Option<Decimal>` | the first largest item | Common |
| `fn Decimal.power(base: Decimal, exponent: Int) -> Decimal` | `base` multiplied by itself `exponent` times ([prelude.decimal.power]) | Nice |

[prelude.decimal.text] **Provisional.** `Decimal.to_string` writes the digits with the scale kept, a leading `-` for a negative value, and no exponent: `Decimal.to_string(2.50d)` is `"2.50"`. `Decimal.parse` accepts an optional `-`, one or more digits, and an optional `.` followed by one or more digits. It accepts nothing else: no exponent, no `+`, no white space and no `_`. It keeps the scale: `Decimal.parse("2.50")` gives `2.50d`. Text with more than 28 significant digits, or more than 28 digits after the point, gives `Option.None`.

[prelude.decimal.round] **Provisional.** `Decimal.round(value, places)` rounds to `places` decimal places, half to even, and the result has exactly `places` decimal places: `Decimal.round(2.345d, 2i)` is `2.34d`, and `Decimal.round(2.5d, 2i)` is `2.50d`. `Decimal.round_half_up` rounds half away from zero: `Decimal.round_half_up(2.345d, 2i)` is `2.35d`, and `Decimal.round_half_up(-2.345d, 2i)` is `-2.35d`. A `places` outside 0 to 28 is a defect. `Decimal.floor`, `Decimal.ceil` and `Decimal.truncate` give a value with no decimal places: `Decimal.to_string(Decimal.floor(2.7d))` is `"2"`. *Note:* invoices and tax rules often require half away from zero.

[prelude.decimal.compare] **Provisional.** `Decimal.compare` compares by number: `1.0d` and `1.00d` are `Equal`. When two values are `Equal`, `Decimal.min`, `Decimal.max` and `Decimal.clamp` give `value`, and `Decimal.smallest` and `Decimal.largest` give the first of them. *Note:* whether `1.0d == 1.00d` is [types.equality.decimal].

[prelude.decimal.convert] **Provisional.** `Decimal.to_int` gives `Option.Some` only for a whole value inside the range of `Int`: `Decimal.to_int(2.00d)` is `Option.Some { value: 2i }`, and `Decimal.to_int(2.5d)` is `Option.None`. `Decimal.to_float` gives the nearest Float.

[prelude.decimal.scale] **Provisional.** `Decimal.scale` gives the number of decimal places a value keeps: `Decimal.scale(2.50d)` is `2i`. `Decimal.normalize` removes trailing zeros after the point: `Decimal.normalize(1.50d)` is `1.5d`, and `Decimal.normalize(2.00d)` has no decimal places.

[prelude.decimal.power] **Provisional.** `Decimal.power(base, exponent)` multiplies with `*`, so it's exact while the result fits. A negative exponent is a defect, and a result too large to fit is a defect ([types.decimal.precision]). `Decimal.power(base, 0i)` is one, with no decimal places.

[prelude.decimal.empty] **Provisional.** For an empty array, `Decimal.sum` gives `0.0d`, and `Decimal.smallest` and `Decimal.largest` give `Option.None`. A sum too large to fit is a defect.

```tero
// Valid
fn invoice_total(lines: Array<Decimal>, tax_rate: Decimal) -> Decimal {
  let subtotal = Decimal.sum(lines);
  return Decimal.round_half_up(subtotal + subtotal * tax_rate, 2i);
}
```

```tero
// Valid
fn amount_or_zero(text: String) -> Decimal {
  return Option.value_or(Decimal.parse(text), 0.0d);
}
```

## 17.6 String

Status: Provisional.

`String` holds UTF-8 text, read by code point ([types.string.utf8]).

| Function | Meaning | Tier |
|---|---|---|
| `fn String.length(text: String) -> Int` | the number of code points ([prelude.string.code_points]) | Core |
| `fn String.byte_length(text: String) -> Int` | the number of UTF-8 bytes | Common |
| `fn String.is_empty(text: String) -> Bool` | `text` is `""` | Core |
| `fn String.code_points(text: String) -> Array<String>` | one String for each code point ([prelude.string.character]) | Core |
| `fn String.code_point_value(text: String) -> Option<Int>` | the scalar value, when `text` is one code point ([prelude.string.scalar]) | Common |
| `fn String.from_code_point_value(value: Int) -> Option<String>` | the one-code-point String for a scalar value | Common |
| `fn String.get(text: String, index: Int) -> Option<String>` | the code point at `index` | Common |
| `fn String.first(text: String) -> Option<String>` | the first code point | Common |
| `fn String.last(text: String) -> Option<String>` | the last code point | Common |
| `fn String.slice(text: String, start: Int, end: Int) -> String` | the code points from `start` up to `end`, clamped ([prelude.string.ranges]) | Core |
| `fn String.take(text: String, count: Int) -> String` | the first `count` code points | Common |
| `fn String.drop(text: String, count: Int) -> String` | `text` without the first `count` code points | Common |
| `fn String.contains(text: String, part: String) -> Bool` | `part` is in `text` ([prelude.string.empty_part]) | Core |
| `fn String.starts_with(text: String, prefix: String) -> Bool` | `text` starts with `prefix` | Core |
| `fn String.ends_with(text: String, suffix: String) -> Bool` | `text` ends with `suffix` | Core |
| `fn String.index_of(text: String, part: String) -> Option<Int>` | the code point index of the first `part` | Common |
| `fn String.split(text: String, separator: String) -> Array<String>` | the parts between separators ([prelude.string.split]) | Core |
| `fn String.split_once(text: String, separator: String) -> Option<Split<String>>` | the text before and after the first separator | Common |
| `fn String.lines(text: String) -> Array<String>` | the lines of `text` | Common |
| `fn String.words(text: String) -> Array<String>` | the parts between runs of white space | Common |
| `fn String.join(items: Array<String>, separator: String) -> String` | the items with `separator` between each two ([expressions.arithmetic.strings]) | Core |
| `fn String.trim(text: String) -> String` | `text` without white space at both ends ([prelude.string.white_space]) | Core |
| `fn String.trim_start(text: String) -> String` | `text` without white space at the start | Core |
| `fn String.trim_end(text: String) -> String` | `text` without white space at the end | Core |
| `fn String.strip_prefix(text: String, prefix: String) -> Option<String>` | the rest, when `text` starts with `prefix` | Common |
| `fn String.strip_suffix(text: String, suffix: String) -> Option<String>` | the rest, when `text` ends with `suffix` | Common |
| `fn String.to_upper(text: String) -> String` | upper case ([prelude.string.case]) | Core |
| `fn String.to_lower(text: String) -> String` | lower case | Core |
| `fn String.replace(text: String, part: String, with_text: String) -> String` | every `part` replaced, left to right, without overlaps | Core |
| `fn String.replace_first(text: String, part: String, with_text: String) -> String` | the first `part` replaced | Nice |
| `fn String.repeat(text: String, count: Int) -> String` | `count` copies of `text`; `""` when `count` is `0i` or less | Core |
| `fn String.pad_start(text: String, length: Int, fill: String) -> String` | `fill` added in front until `length` code points ([prelude.string.pad]) | Common |
| `fn String.pad_end(text: String, length: Int, fill: String) -> String` | `fill` added at the end until `length` code points | Common |
| `fn String.reverse(text: String) -> String` | the code points in reverse order | Common |
| `fn String.compare(text: String, other: String) -> Ordering` | code point order, as `<` ([prelude.string.order]) | Core |
| `fn String.is_letter(text: String) -> Bool` | not empty, and every code point is a Unicode letter ([prelude.string.classes]) | Common |
| `fn String.is_digit(text: String) -> Bool` | not empty, and every code point is `0` to `9` | Common |
| `fn String.is_whitespace(text: String) -> Bool` | not empty, and every code point is white space | Common |
| `fn String.count(text: String, part: String) -> Int` | the number of `part` in `text`, without overlaps | Nice |
| `fn String.equals_ignoring_case(text: String, other: String) -> Bool` | equal after Unicode simple case folding | Nice |
| `fn String.normalize(text: String) -> String` | Unicode Normalization Form C ([prelude.string.unicode]) | Nice |
| `fn String.graphemes(text: String) -> Array<String>` | the user-perceived characters | Nice |
| `fn String.capitalize(text: String) -> String` | the first code point in upper case, the rest in lower case | Nice |

[prelude.string.functions] **Provisional.** The `String` functions are the functions in this table. The parsing and formatting of numbers are in the number namespaces (17.2 to 17.5). Strings are joined by interpolation or `String.join`, never by `+` ([expressions.arithmetic.strings]).

[prelude.string.code_points] **Provisional.** Lengths and indices of a String count code points: `String.length`, `String.get`, `String.slice`, `String.take`, `String.drop`, `String.index_of` and `String.pad_start`. `String.byte_length` counts UTF-8 bytes. Indices start at `0i`. *Note:* reading by index takes time in proportion to the index. User-perceived characters are `String.graphemes`.

[prelude.string.character] **Provisional.** There's no character type. A single code point is a String of length 1: `String.code_points("año")` is `["a", "ñ", "o"]`. A pattern matches it as a string literal. `String.code_point_value` gives its number.

[prelude.string.scalar] **Provisional.** `String.code_point_value(text)` gives `Option.None` unless `text` is exactly one code point. `String.from_code_point_value(value)` gives `Option.None` for a value below 0, for a surrogate from 0xD800 to 0xDFFF, and for a value above 0x10FFFF.

[prelude.string.order] **Provisional.** `String.compare` and the operators `<`, `<=`, `>` and `>=` order Strings by code point: the first code point that differs decides, and a String comes before every longer String that starts with it. This is the same order as UTF-8 byte order. It uses no locale. *Note:* locale-aware ordering can be a package.

[prelude.string.case] **Provisional.** `String.to_upper`, `String.to_lower` and `String.capitalize` use the default case mappings of Unicode, with no locale. A mapping can change the length: `String.to_upper("straße")` is `"STRASSE"`. `String.equals_ignoring_case` compares the Strings after Unicode simple case folding of each code point.

[prelude.string.ranges] **Provisional.** `String.get`, `String.first`, `String.last` and `String.index_of` give `Option.None` when there's no such code point. `String.slice`, `String.take` and `String.drop` clamp their range to the String: a negative count or index counts as `0i`, a count or index past the end counts as the length, and `String.slice` with `end` at or before `start` gives `""`. A negative index never counts from the end.

[prelude.string.empty_part] **Provisional.** An empty `part` is found at every position: `String.contains(text, "")` is `true`, `String.index_of(text, "")` gives `0i`, `String.count(text, "")` is `String.length(text) + 1i`, and `String.replace(text, "", with_text)` puts `with_text` before each code point and at the end.

[prelude.string.split] **Provisional.** `String.split` gives one more part than there are separators, so `String.split("", ",")` is `[""]` and `String.split("a,,b", ",")` is `["a", "", "b"]`. With an empty separator, it gives the code points. `String.split_once` gives `Option.None` when the separator isn't in `text`. `String.lines` splits at `"\n"` and at `"\r\n"`, and a line break at the end doesn't add an empty line: `String.lines("a\nb\n")` is `["a", "b"]`, and `String.lines("")` is `[]`. `String.words` gives no empty parts.

[prelude.string.white_space] **Provisional.** White space is the code points with the Unicode property White_Space. `String.trim`, `String.trim_start`, `String.trim_end`, `String.words` and `String.is_whitespace` use it.

[prelude.string.classes] **Provisional.** A letter is a code point in the Unicode general category L. `String.is_digit` accepts only `0` to `9`. `String.is_letter`, `String.is_digit` and `String.is_whitespace` give `false` for `""`.

[prelude.string.pad] **Provisional.** `String.pad_start(text, length, fill)` adds copies of `fill` in front of `text`, cutting the last copy, until the result has `length` code points. `String.pad_end` adds them at the end. When `text` already has `length` code points or more, the result is `text`. An empty `fill` is a defect.

[prelude.string.unicode] **Provisional.** `String.normalize` gives Unicode Normalization Form C, so that composed and decomposed forms of the same text are `==`. `String.graphemes` splits at the extended grapheme cluster boundaries of Unicode Standard Annex #29. `String.reverse` reverses code points, not graphemes.

```tero
// Valid
fn initials(name: String) -> String {
  return name
    |> String.words(%)
    |> Array.filter_map(%, (word) => String.first(word))
    |> String.join(%, "");
}
```

```tero
// Valid
fn currency_code(text: String) -> Option<String> {
  let code = String.to_upper(String.trim(text));
  return match String.length(code) == 3i {
    true => Option.Some { value: code },
    false => Option.None,
  };
}
```

```tero
// Invalid: [expressions.form.no_index]
fn first_letter(name: String) -> String {
  return name[0i];
}
```

## 17.7 Option

Status: Provisional.

`Option<T>` is `Some { value: T } | None` ([types.option.def]).

| Function | Meaning | Tier |
|---|---|---|
| `fn Option.map<T, U>(option: Option<T>, change: (T) => U) -> Option<U>` | `change` applied to the value | Core |
| `fn Option.and_then<T, U>(option: Option<T>, next: (T) => Option<U>) -> Option<U>` | `next` applied to the value | Core |
| `fn Option.value_or<T>(option: Option<T>, fallback: T) -> T` | the value, or `fallback` | Core |
| `fn Option.value_or_else<T>(option: Option<T>, fallback: () => T) -> T` | the value, or the result of `fallback`, called only for `Option.None` | Common |
| `fn Option.or<T>(option: Option<T>, other: Option<T>) -> Option<T>` | `option` when it's `Option.Some`, else `other` | Common |
| `fn Option.is_some<T>(option: Option<T>) -> Bool` | `option` is `Option.Some` | Core |
| `fn Option.is_none<T>(option: Option<T>) -> Bool` | `option` is `Option.None` | Core |
| `fn Option.to_result<T, E>(option: Option<T>, error: E) -> Result<T, E>` | `Result.Ok` with the value, or `Result.Err` with `error` | Common |
| `fn Option.filter<T>(option: Option<T>, test: (T) => Bool) -> Option<T>` | `option` when its value passes `test`, else `Option.None` | Common |
| `fn Option.flatten<T>(option: Option<Option<T>>) -> Option<T>` | the inner Option | Common |
| `fn Option.values<T>(options: Array<Option<T>>) -> Array<T>` | the values of the `Option.Some` items, in order | Common |
| `fn Option.all<T>(options: Array<Option<T>>) -> Option<Array<T>>` | all the values, or `Option.None` when any item is `Option.None` | Common |
| `fn Option.to_array<T>(option: Option<T>) -> Array<T>` | zero or one item | Nice |
| `fn Option.zip_with<A, B, C>(first: Option<A>, second: Option<B>, combine: (A, B) => C) -> Option<C>` | `combine` applied to both values, when both are `Option.Some` | Nice |

[prelude.option.functions] **Provisional.** The `Option` functions are the functions in this table, and the `Result` functions are the functions in the table of 17.8.

[prelude.option.no_expect] **Provisional.** No library function stops the program when an Option is `Option.None`. A program gets the value with `Option.value_or`, `Option.value_or_else` or `match`, or fails with `Option.to_result` and `Result.or_fail`. *Note:* a defect from a missing value is the kind of bug that `Option` exists to prevent. Tests use the checks of `"@tero/test"` (chapter 18).

[prelude.option.all] **Provisional.** `Option.all` gives `Option.Some` with the values in item order when every item is `Option.Some`. For an empty array it gives `Option.Some { value: [] }`.

```tero
// Valid
type ConfigFailure =
  | Missing { name: String };

fails ConfigFailure
fn required(values: Map<String, String>, name: String) -> String {
  return match Map.get(values, name) {
    Option.Some { value } => value,
    Option.None => fail ConfigFailure.Missing { name },
  };
}
```

```tero
// Invalid: [failures.try.marked]
fails ConfigFailure
fn required(values: Map<String, String>, name: String) -> String {
  let found = Option.to_result(Map.get(values, name), ConfigFailure.Missing { name });
  return Result.or_fail(found);
}
```

## 17.8 Result

Status: Provisional.

`Result<T, E>` is `Ok { value: T } | Err { error: E }` ([types.result.def]). A failure passes on with `try`. These functions handle a Result as data.

| Function | Meaning | Tier |
|---|---|---|
| `fails E fn Result.all<T, E>(results: Array<Result<T, E>>) -> Array<T>` | the values, or fails with the first error ([prelude.result.all]) | Core |
| `fails E fn Result.or_fail<T, E>(result: Result<T, E>) -> T` | the value, or fails with the error ([prelude.result.or_fail]) | Core |
| `fn Result.map<T, U, E>(result: Result<T, E>, change: (T) => U) -> Result<U, E>` | `change` applied to the value | Core |
| `fn Result.map_error<T, E, F>(result: Result<T, E>, change: (E) => F) -> Result<T, F>` | `change` applied to the error | Core |
| `fn Result.and_then<T, U, E>(result: Result<T, E>, next: (T) => Result<U, E>) -> Result<U, E>` | `next` applied to the value | Core |
| `fn Result.or_else<T, E, F>(result: Result<T, E>, recover: (E) => Result<T, F>) -> Result<T, F>` | `recover` applied to the error | Common |
| `fn Result.value_or<T, E>(result: Result<T, E>, fallback: T) -> T` | the value, or `fallback` | Core |
| `fn Result.is_ok<T, E>(result: Result<T, E>) -> Bool` | `result` is `Result.Ok` | Core |
| `fn Result.is_err<T, E>(result: Result<T, E>) -> Bool` | `result` is `Result.Err` | Core |
| `fn Result.value<T, E>(result: Result<T, E>) -> Option<T>` | the value as an Option | Common |
| `fn Result.error<T, E>(result: Result<T, E>) -> Option<E>` | the error as an Option | Common |
| `fn Result.partition<T, E>(results: Array<Result<T, E>>) -> Outcomes<T, E>` | all the values and all the errors ([prelude.result.partition]) | Common |
| `fn Result.values<T, E>(results: Array<Result<T, E>>) -> Array<T>` | the values of the `Result.Ok` items only | Nice |
| `fn Result.flatten<T, E>(result: Result<Result<T, E>, E>) -> Result<T, E>` | the inner Result | Nice |

[prelude.result.all] **Provisional.** The prelude has `Result.all`:

```
fails E
fn Result.all<T, E>(results: Array<Result<T, E>>) -> Array<T>
```

It gives the values of the results in item order. When one or more results are `Result.Err`, it fails with the first error in item order. *Note:* a function value can't fail ([failures.lambda.no_fail]), so a list of Results from `Array.map` or `Tasks.all` becomes a failure again through `Result.all`.

[prelude.result.or_fail] **Provisional.** `Result.or_fail(result)` gives the value of `Result.Ok`, and fails with the error of `Result.Err`. *Note:* it's the generic `unwrap` of [failures.generic.param].

[prelude.result.partition] **Provisional.** `Result.partition` gives an `Outcomes` record: `values` holds the values of the `Result.Ok` items and `errors` the errors of the `Result.Err` items, each in item order.

```tero
// Valid
fn first_amount(invoices: Array<Invoice>) -> Decimal {
  return match Array.get(invoices, 0i) {
    Option.Some { value } => value.amount,
    Option.None => 0.0d,
  };
}
```

```tero
// Valid
needs Suppliers, Tasks
fails SupplierFailure
fn all_prices(product: ProductId, suppliers: Array<SupplierId>) -> Array<Decimal> {
  let prices = Tasks.all(suppliers, 3i, (supplier) => catch Suppliers.price(product, supplier));
  return try Result.all(prices);
}
```

```tero
// Valid
needs Suppliers, Tasks
fn price_report(product: ProductId, suppliers: Array<SupplierId>) -> Outcomes<Decimal, SupplierFailure> {
  let prices = Tasks.all(suppliers, 3i, (supplier) => catch Suppliers.price(product, supplier));
  return Result.partition(prices);
}
```

## 17.9 Array

Status: Provisional.

`Array<T>` is ordered and immutable. Indices are `Int` and start at `0i`. Array values with spread also add items: `[...items, item]`, `[item, ...items]`, `[...items, ...other]` (6.13). The functions exist for pipe steps.

### Make

| Function | Meaning | Tier |
|---|---|---|
| `fn Array.empty<T>() -> Array<T>` | the empty array ([prelude.array.empty]) | Core |
| `fn Array.range(start: Int, end: Int) -> Array<Int>` | `start` up to but not including `end` ([prelude.array.range]) | Core |
| `fn Array.repeat<T>(item: T, count: Int) -> Array<T>` | `count` copies of `item` | Core |
| `fn Array.generate<T>(count: Int, make: (Int) => T) -> Array<T>` | `make(0i)` to `make(count - 1i)` | Common |
| `fn Array.unfold<S, T>(seed: S, next: (S) => Option<Entry<T, S>>) -> Array<T>` | items made until `next` gives `Option.None` ([prelude.array.unfold]) | Nice |

### Read

| Function | Meaning | Tier |
|---|---|---|
| `fn Array.length<T>(items: Array<T>) -> Int` | the number of items | Core |
| `fn Array.is_empty<T>(items: Array<T>) -> Bool` | `items` has no items | Core |
| `fn Array.get<T>(items: Array<T>, index: Int) -> Option<T>` | the item at `index` ([prelude.array.get_signature]) | Core |
| `fn Array.first<T>(items: Array<T>) -> Option<T>` | the first item | Core |
| `fn Array.last<T>(items: Array<T>) -> Option<T>` | the last item | Core |
| `fn Array.contains<T>(items: Array<T>, item: T) -> Bool` | an item is `==` to `item` ([prelude.array.equality]) | Core |
| `fn Array.index_of<T>(items: Array<T>, item: T) -> Option<Int>` | the index of the first item `==` to `item` | Common |
| `fn Array.find<T>(items: Array<T>, test: (T) => Bool) -> Option<T>` | the first item that passes `test`; stops calling `test` at that item | Core |
| `fn Array.find_index<T>(items: Array<T>, test: (T) => Bool) -> Option<Int>` | the index of the first item that passes `test`; stops calling `test` at that item | Core |
| `fn Array.find_last<T>(items: Array<T>, test: (T) => Bool) -> Option<T>` | the last item that passes `test` | Common |
| `fn Array.find_map<T, U>(items: Array<T>, pick: (T) => Option<U>) -> Option<U>` | the first `Option.Some` that `pick` gives | Common |
| `fn Array.any<T>(items: Array<T>, test: (T) => Bool) -> Bool` | an item passes `test`; `false` for an empty array; stops calling `test` at the first item that passes | Core |
| `fn Array.all<T>(items: Array<T>, test: (T) => Bool) -> Bool` | every item passes `test`; `true` for an empty array; stops calling `test` at the first item that fails | Core |
| `fn Array.count<T>(items: Array<T>, test: (T) => Bool) -> Int` | the number of items that pass `test` | Common |

### Transform

| Function | Meaning | Tier |
|---|---|---|
| `fn Array.map<T, U>(items: Array<T>, change: (T) => U) -> Array<U>` | `change` applied to each item, in order ([prelude.array.map]) | Core |
| `fn Array.map_indexed<T, U>(items: Array<T>, change: (T, Int) => U) -> Array<U>` | as `map`, with each item's index | Core |
| `fn Array.filter<T>(items: Array<T>, test: (T) => Bool) -> Array<T>` | the items that pass `test`, in order | Core |
| `fn Array.filter_map<T, U>(items: Array<T>, pick: (T) => Option<U>) -> Array<U>` | the `Option.Some` values that `pick` gives, in order | Common |
| `fn Array.flat_map<T, U>(items: Array<T>, change: (T) => Array<U>) -> Array<U>` | `change` applied to each item, with the arrays joined | Core |
| `fn Array.flatten<T>(items: Array<Array<T>>) -> Array<T>` | the inner arrays joined | Core |
| `fn Array.reduce<T, A>(items: Array<T>, initial: A, combine: (A, T) => A) -> A` | left fold ([prelude.array.reduce_order]) | Core |
| `fn Array.reduce_right<T, A>(items: Array<T>, initial: A, combine: (A, T) => A) -> A` | right fold | Nice |
| `fn Array.scan<T, A>(items: Array<T>, initial: A, combine: (A, T) => A) -> Array<A>` | each step of `reduce` | Nice |
| `fn Array.each<T>(items: Array<T>, act: (T) => Unit) -> Unit` | `act` called once for each item, in order ([prelude.array.each]) | Core |
| `fn Array.each_indexed<T>(items: Array<T>, act: (T, Int) => Unit) -> Unit` | as `each`, with each item's index | Common |
| `fn Array.reverse<T>(items: Array<T>) -> Array<T>` | the items in reverse order | Core |
| `fn Array.intersperse<T>(items: Array<T>, separator: T) -> Array<T>` | `separator` between each two items | Nice |

### Add, remove and change

| Function | Meaning | Tier |
|---|---|---|
| `fn Array.append<T>(items: Array<T>, item: T) -> Array<T>` | `item` added at the end | Core |
| `fn Array.prepend<T>(items: Array<T>, item: T) -> Array<T>` | `item` added at the start | Common |
| `fn Array.concat<T>(items: Array<T>, other: Array<T>) -> Array<T>` | `items`, then `other` | Core |
| `fn Array.insert_at<T>(items: Array<T>, index: Int, item: T) -> Option<Array<T>>` | `item` added before `index`; `index` may be the length ([prelude.array.index]) | Common |
| `fn Array.remove_at<T>(items: Array<T>, index: Int) -> Option<Array<T>>` | `items` without the item at `index` | Common |
| `fn Array.set_at<T>(items: Array<T>, index: Int, item: T) -> Option<Array<T>>` | `item` in place of the item at `index` | Common |
| `fn Array.update_at<T>(items: Array<T>, index: Int, change: (T) => T) -> Option<Array<T>>` | `change` applied to the item at `index` | Nice |

### Parts

| Function | Meaning | Tier |
|---|---|---|
| `fn Array.take<T>(items: Array<T>, count: Int) -> Array<T>` | the first `count` items, or fewer ([prelude.array.clamp]) | Core |
| `fn Array.drop<T>(items: Array<T>, count: Int) -> Array<T>` | `items` without the first `count` items | Core |
| `fn Array.take_while<T>(items: Array<T>, test: (T) => Bool) -> Array<T>` | the items from the start while they pass `test`; stops calling `test` at the first item that fails | Core |
| `fn Array.drop_while<T>(items: Array<T>, test: (T) => Bool) -> Array<T>` | the items after those of `take_while`; stops calling `test` at the first item that fails, and copies the rest without calling it | Core |
| `fn Array.take_last<T>(items: Array<T>, count: Int) -> Array<T>` | the last `count` items, or fewer | Nice |
| `fn Array.drop_last<T>(items: Array<T>, count: Int) -> Array<T>` | `items` without the last `count` items | Nice |
| `fn Array.slice<T>(items: Array<T>, start: Int, end: Int) -> Array<T>` | the items from `start` up to `end`, clamped | Core |
| `fn Array.split_at<T>(items: Array<T>, index: Int) -> Split<Array<T>>` | the items `before` and `after` `index`, clamped | Common |
| `fn Array.partition<T>(items: Array<T>, test: (T) => Bool) -> Partition<T>` | the items that pass `test`, and the rest, both in order | Core |
| `fn Array.chunk<T>(items: Array<T>, size: NonZero<Int>) -> Array<Array<T>>` | groups of `size` items in a row; the last may be shorter ([prelude.array.groups]) | Common |
| `fn Array.window<T>(items: Array<T>, size: NonZero<Int>) -> Array<Array<T>>` | every run of `size` items next to each other | Common |
| `fn Array.chunk_by<T>(items: Array<T>, same: (T, T) => Bool) -> Array<Array<T>>` | runs of items where `same` holds for each two neighbours | Nice |

### Combine

| Function | Meaning | Tier |
|---|---|---|
| `fn Array.zip_with<A, B, C>(first: Array<A>, second: Array<B>, combine: (A, B) => C) -> Array<C>` | `combine` applied to the items at each index; stops at the shorter array | Core |
| `fn Array.group_by<T, K>(items: Array<T>, key: (T) => K) -> Map<K, Array<T>>` | the items by key ([prelude.array.keys]) | Common |
| `fn Array.index_by<T, K>(items: Array<T>, key: (T) => K) -> Map<K, T>` | one item for each key; a later item replaces an earlier one | Nice |
| `fn Array.count_by<T, K>(items: Array<T>, key: (T) => K) -> Map<K, Int>` | how many items have each key | Nice |
| `fn Array.unique<T>(items: Array<T>) -> Array<T>` | the first of each set of `==` items, in order | Common |
| `fn Array.unique_by<T, K>(items: Array<T>, key: (T) => K) -> Array<T>` | the first item for each key, in order | Nice |

### Order

| Function | Meaning | Tier |
|---|---|---|
| `fn Array.sort<T>(items: Array<T>, compare: (T, T) => Ordering) -> Array<T>` | the items in the order of `compare`; stable ([prelude.array.sort]) | Core |
| `fn Array.min_by<T>(items: Array<T>, compare: (T, T) => Ordering) -> Option<T>` | the first smallest item ([prelude.array.extremes]) | Core |
| `fn Array.max_by<T>(items: Array<T>, compare: (T, T) => Ordering) -> Option<T>` | the first largest item | Core |
| `fn Array.is_sorted<T>(items: Array<T>, compare: (T, T) => Ordering) -> Bool` | no item is `Greater` than the next | Nice |
| `fn Array.binary_search<T>(items: Array<T>, probe: (T) => Ordering) -> Option<Int>` | the index of an item where `probe` gives `Equal`, in a sorted array | Nice |

See [expressions.form.no_index].

[prelude.array.get_signature] **Provisional.** `fn Array.get<T>(items: Array<T>, index: Int) -> Option<T>`. It gives `Option.None` when no element has that index. Forced by: `Int` is the only integer type, and [expressions.form.no_index] makes reading past the end impossible.

[prelude.array.empty] **Provisional.** `fn Array.empty<T>() -> Array<T>`. Forced by: an approved example writes `Array.empty<Invoice>()` for an empty array whose type nothing else gives.

[prelude.array.map] **Provisional.** `Array.map(items, f)` gives a new array with `f` applied to each element, in order. `Array.filter(items, f)` gives the elements for which `f` gives `true`, in order. Forced by: approved examples use both in pipes with these meanings.

[prelude.array.reduce] **Approved.** The prelude has `Array.reduce`. Repetition over a collection uses functions such as `map`, `filter` and `reduce`.

[prelude.array.signatures] **Provisional.** The full signatures of `Array.map`, `Array.filter` and `Array.reduce` are the signatures in the tables of this section.

See [types.function.effects].

[prelude.array.functions] **Provisional.** The `Array` functions are the functions in the tables of this section. Sums and the smallest or largest number are in the number namespaces ([prelude.number.aggregate]). `String.join` joins Strings.

[prelude.array.index] **Provisional.** `Array.get`, `Array.insert_at`, `Array.remove_at`, `Array.set_at` and `Array.update_at` give `Option.None` when `index` is below `0i` or at or past the length. `Array.insert_at` also accepts an `index` equal to the length, and then adds `item` at the end. A negative index never counts from the end.

[prelude.array.clamp] **Provisional.** `Array.take`, `Array.drop`, `Array.take_last`, `Array.drop_last`, `Array.slice` and `Array.split_at` clamp to the array: a negative count or index counts as `0i`, and a count or index past the end counts as the length. `Array.slice` with `end` at or before `start` gives an empty array.

[prelude.array.range] **Provisional.** `Array.range(start, end)` doesn't include `end`: `Array.range(0i, Array.length(items))` gives every index of `items`. It gives an empty array when `end` is at or before `start`. `Array.repeat` and `Array.generate` give an empty array when `count` is `0i` or less.

[prelude.array.unfold] **Provisional.** `Array.unfold(seed, next)` calls `next(seed)`. When it gives `Option.Some { value: entry }`, `entry.key` is the next item and `entry.value` is the seed of the next call. When it gives `Option.None`, the array ends.

[prelude.array.reduce_order] **Provisional.** The `combine` function of `Array.reduce`, `Array.reduce_right` and `Array.scan` takes the accumulator first and the item second. `Array.reduce` and `Array.scan` visit the items from first to last, and `Array.reduce_right` from last to first. `Array.scan` gives the accumulator after each item, so its result has as many items as `items`.

[prelude.array.each] **Provisional.** `Array.each` and `Array.each_indexed` exist to run a capability operation once for each item, such as printing each line. Their function value gives `Unit`.

[prelude.array.equality] **Provisional.** `Array.contains`, `Array.index_of` and `Array.unique` compare items with `==`, and the functions that take a `key` compare keys with `==`. They follow [types.generic.equality]: filling `T` or `K` with a type that holds a function value is a compile error.

[prelude.array.groups] **Provisional.** A negative `size` given to `Array.chunk` or `Array.window` is a defect. `Array.window` gives an empty array when `items` has fewer than `size` items.

[prelude.array.keys] **Provisional.** `Array.group_by` gives a map whose keys are in the order in which each key was first seen ([prelude.map.order]), and the items of each group in item order. `Array.index_by` keeps the last item for each key, at the position where the key was first seen. `Array.count_by` gives its keys in first-seen order. `Array.unique_by` keeps the first item for each key.

[prelude.array.sort] **Provisional.** `Array.sort(items, compare)` is a stable sort: items that `compare` finds `Equal` keep their order. When `compare` isn't a consistent order, the result holds the same items in an order that isn't specified, and it isn't a defect. Every sort takes a compare function, also for types with built-in ordering: `Array.sort(counts, (first, second) => Int.compare(first, second))`. A declared function isn't a value ([expressions.call.function_value]). *Note:* this applies [types.ordering.sort].

[prelude.array.sort_by] **Provisional.** There's no `Array.sort_by(items, key)`. A program sorts by a key with a compare function: `Array.sort(invoices, (first, second) => Date.compare(first.due_date, second.due_date))`. *Note:* a built-in `Array.sort_by<T, K>`, where `K` must have built-in ordering and is checked over the whole program as [types.generic.equality] is, is a candidate when programs show the need.

[prelude.array.extremes] **Provisional.** `Array.min_by` and `Array.max_by` give the first of the smallest or largest items, and `Option.None` for an empty array. `Array.binary_search(items, probe)` expects `probe` to give `Less` for the items before the one it seeks and `Greater` for the items after it. When `items` isn't sorted that way, it gives an index or `Option.None` that isn't specified, and it isn't a defect.

```tero
// Valid
fn draft_ids() -> Array<InvoiceId> {
  let ids = Array.empty<InvoiceId>();
  return ids;
}
```

```tero
// Invalid: [expressions.form.no_index]
fn first_invoice(invoices: Array<Invoice>) -> Invoice {
  return invoices[0i];
}
```

```tero
// Valid
fn by_due_date(invoices: Array<Invoice>) -> Array<Invoice> {
  return Array.sort(invoices, (first, second) => Date.compare(first.due_date, second.due_date));
}

fn by_amount_then_id(invoices: Array<Invoice>) -> Array<Invoice> {
  return Array.sort(
    invoices,
    (first, second) => {
      let by_amount = Decimal.compare(first.amount, second.amount);
      return Ordering.then(by_amount, String.compare(first.id.value, second.id.value));
    },
  );
}
```

```tero
// Invalid: [prelude.ordering.compare]
fn by_due_date(invoices: Array<Invoice>) -> Array<Invoice> {
  return Array.sort(invoices, (first, second) => first.due_date < second.due_date);
}
```

```tero
// Valid
from "@tero/host" import { Console };

needs Console
fn print_all(lines: Array<String>) -> Unit {
  Array.each(lines, (line) => Console.print(line));
}
```

## 17.10 Map

Status: Provisional.

`Map<K, V>` holds values by key. Keys follow [types.map.key].

| Function | Meaning | Tier |
|---|---|---|
| `fn Map.empty<K, V>() -> Map<K, V>` | the empty map ([prelude.map.empty]) | Core |
| `fn Map.from_array<K, V>(entries: Array<Entry<K, V>>) -> Map<K, V>` | the entries; a later entry replaces an earlier one with the same key | Core |
| `fn Map.size<K, V>(map: Map<K, V>) -> Int` | the number of entries | Core |
| `fn Map.is_empty<K, V>(map: Map<K, V>) -> Bool` | `map` has no entries | Core |
| `fn Map.get<K, V>(map: Map<K, V>, key: K) -> Option<V>` | the value at `key` | Core |
| `fn Map.has<K, V>(map: Map<K, V>, key: K) -> Bool` | `key` is in `map` | Core |
| `fn Map.insert<K, V>(map: Map<K, V>, key: K, value: V) -> Map<K, V>` | `map` with `value` at `key`, replacing an old value | Core |
| `fn Map.remove<K, V>(map: Map<K, V>, key: K) -> Map<K, V>` | `map` without `key`; the same map when `key` isn't in it | Core |
| `fn Map.update<K, V>(map: Map<K, V>, key: K, initial: V, change: (V) => V) -> Map<K, V>` | `change` applied to the value at `key`, or `initial` when there's none ([prelude.map.update]) | Common |
| `fn Map.alter<K, V>(map: Map<K, V>, key: K, change: (Option<V>) => Option<V>) -> Map<K, V>` | `change` decides the value at `key`; `Option.None` removes it | Nice |
| `fn Map.keys<K, V>(map: Map<K, V>) -> Array<K>` | the keys, in order ([prelude.map.order]) | Core |
| `fn Map.values<K, V>(map: Map<K, V>) -> Array<V>` | the values, in key order | Core |
| `fn Map.entries<K, V>(map: Map<K, V>) -> Array<Entry<K, V>>` | the entries, in order | Core |
| `fn Map.filter<K, V>(map: Map<K, V>, test: (K, V) => Bool) -> Map<K, V>` | the entries that pass `test` | Core |
| `fn Map.map_values<K, V, W>(map: Map<K, V>, change: (K, V) => W) -> Map<K, W>` | the same keys, with `change` applied to each value | Common |
| `fn Map.reduce<K, V, A>(map: Map<K, V>, initial: A, combine: (A, K, V) => A) -> A` | a fold over the entries, in order | Common |
| `fn Map.each<K, V>(map: Map<K, V>, act: (K, V) => Unit) -> Unit` | `act` called once for each entry, in order | Common |
| `fn Map.merge<K, V>(map: Map<K, V>, other: Map<K, V>) -> Map<K, V>` | the entries of both; `other` wins on a shared key ([prelude.map.merge]) | Core |
| `fn Map.merge_with<K, V>(map: Map<K, V>, other: Map<K, V>, combine: (K, V, V) => V) -> Map<K, V>` | the entries of both; `combine` gives the value of a shared key | Common |
| `fn Map.find<K, V>(map: Map<K, V>, test: (K, V) => Bool) -> Option<Entry<K, V>>` | the first entry that passes `test`; stops calling `test` at that entry | Nice |
| `fn Map.take<K, V>(map: Map<K, V>, keys: Set<K>) -> Map<K, V>` | only the entries whose key is in `keys` | Nice |
| `fn Map.drop<K, V>(map: Map<K, V>, keys: Set<K>) -> Map<K, V>` | the entries whose key isn't in `keys` | Nice |
| `fn Map.key_set<K, V>(map: Map<K, V>) -> Set<K>` | the keys, as a set | Nice |

[prelude.map.empty] **Provisional.** `fn Map.empty<K, V>() -> Map<K, V>`. Forced by: an approved example writes `Map.empty<String, Decimal>()`.

[prelude.map.functions] **Provisional.** The `Map` functions are the functions in this table. The types that can be keys are stated in [types.map.key].

[prelude.map.order] **Provisional.** Maps keep insertion order. Every function that gives keys, values or entries, or that visits them, does so in the order in which each key was first inserted. Inserting a key that is already in the map replaces its value and keeps its place. A key removed and inserted again goes to the end. `Map.from_array` keeps each key at the place of its first entry and gives it the value of its last entry. A map value `#{ ... }` has its entries in the order written. *Note:* key order would need an ordering on every key type, which Tero doesn't have, and an order that isn't specified makes tests and JSON output change between runs.

[prelude.map.update] **Provisional.** `Map.update(map, key, initial, change)` inserts `initial` when `key` isn't in `map`, and otherwise replaces the value with `change(value)`. `Map.alter(map, key, change)` calls `change` with the value at `key` as an Option. When `change` gives `Option.None`, the key is removed. Otherwise the key gets the new value.

[prelude.map.merge] **Provisional.** `Map.merge` and `Map.merge_with` keep the entries of `map` in their order, then add the keys of `other` that `map` doesn't have, in the order of `other`. On a key in both maps, `Map.merge` takes the value of `other`, and `Map.merge_with` takes `combine(key, value_in_map, value_in_other)`.

```tero
// Valid
fn word_counts(words: Array<String>) -> Map<String, Int> {
  let start = Map.empty<String, Int>();
  return Array.reduce(words, start, (counts, word) => Map.update(counts, word, 1i, (count) => count + 1i));
}
```

## 17.11 Set

Status: Provisional.

`Set<T>` holds unique items by `==`. Items follow [types.map.key].

| Function | Meaning | Tier |
|---|---|---|
| `fn Set.empty<T>() -> Set<T>` | the empty set | Core |
| `fn Set.from_array<T>(items: Array<T>) -> Set<T>` | one of each set of `==` items, in first-seen order | Core |
| `fn Set.to_array<T>(set: Set<T>) -> Array<T>` | the items, in order ([prelude.set.order]) | Core |
| `fn Set.size<T>(set: Set<T>) -> Int` | the number of items | Core |
| `fn Set.is_empty<T>(set: Set<T>) -> Bool` | `set` has no items | Core |
| `fn Set.contains<T>(set: Set<T>, item: T) -> Bool` | `item` is in `set` | Core |
| `fn Set.insert<T>(set: Set<T>, item: T) -> Set<T>` | `set` with `item` | Core |
| `fn Set.remove<T>(set: Set<T>, item: T) -> Set<T>` | `set` without `item` | Core |
| `fn Set.union<T>(set: Set<T>, other: Set<T>) -> Set<T>` | the items in either set | Core |
| `fn Set.intersection<T>(set: Set<T>, other: Set<T>) -> Set<T>` | the items in both sets | Core |
| `fn Set.difference<T>(set: Set<T>, other: Set<T>) -> Set<T>` | the items of `set` that aren't in `other` | Core |
| `fn Set.symmetric_difference<T>(set: Set<T>, other: Set<T>) -> Set<T>` | the items in exactly one of the sets | Common |
| `fn Set.is_subset<T>(set: Set<T>, other: Set<T>) -> Bool` | every item of `set` is in `other` | Core |
| `fn Set.is_disjoint<T>(set: Set<T>, other: Set<T>) -> Bool` | the sets share no item | Common |
| `fn Set.filter<T>(set: Set<T>, test: (T) => Bool) -> Set<T>` | the items that pass `test` | Common |
| `fn Set.map<T, U>(set: Set<T>, change: (T) => U) -> Set<U>` | `change` applied to each item; results that are `==` become one item | Common |
| `fn Set.reduce<T, A>(set: Set<T>, initial: A, combine: (A, T) => A) -> A` | a fold over the items, in order | Common |
| `fn Set.each<T>(set: Set<T>, act: (T) => Unit) -> Unit` | `act` called once for each item, in order | Nice |

[prelude.set.functions] **Provisional.** The `Set` functions are the functions in this table. An empty set is `#[]` where the context fixes its type ([types.collection.empty.literal]), and `Set.empty<T>()` otherwise. There's no `is_superset`: `Set.is_subset(other, set)` gives the same answer.

[prelude.set.order] **Provisional.** Sets keep insertion order, as maps do ([prelude.map.order]): inserting an item that is already in the set keeps its place. `Set.union` and `Set.symmetric_difference` give the items of `set` in their order, then the items of `other` in its order. `Set.intersection`, `Set.difference` and `Set.filter` keep the order of `set`. `Set.map` keeps the first of the results that are `==`, at its first place.

```tero
// Valid
fn missing_currencies(wanted: Set<String>, offered: Set<String>) -> Set<String> {
  return Set.difference(wanted, offered);
}
```

## 17.12 Ordering and result records

Status: Provisional.

The prelude declares:

```tero
type Ordering =
  | Less
  | Equal
  | Greater;

type Entry<K, V> = {
  key: K,
  value: V,
};

type Partition<T> = {
  matching: Array<T>,
  rest: Array<T>,
};

type Split<T> = {
  before: T,
  after: T,
};

type Outcomes<T, E> = {
  values: Array<T>,
  errors: Array<E>,
};
```

| Function | Meaning | Tier |
|---|---|---|
| `fn Ordering.reverse(order: Ordering) -> Ordering` | `Less` and `Greater` swapped | Common |
| `fn Ordering.then(order: Ordering, next: Ordering) -> Ordering` | `order`, or `next` when `order` is `Equal`; for sorting by several keys | Common |
| `fn Ordering.then_with(order: Ordering, next: () => Ordering) -> Ordering` | as `then`, but calls `next` only when `order` is `Equal` | Nice |

[prelude.ordering.type] **Provisional.** The prelude declares the sum type `Ordering` and the record types `Entry`, `Partition`, `Split` and `Outcomes` above.

[prelude.ordering.compare] **Provisional.** A compare function has the type `(T, T) => Ordering`. It gives `Ordering.Less` when its first argument comes before its second, `Ordering.Greater` when it comes after, and `Ordering.Equal` when neither comes first. Every library function that orders values takes a compare function of this type. *Note:* one value for "equal" makes a stable sort, `Array.min_by`, `Array.binary_search` and `Ordering.then` exact. A compare function that gives an `Int` invites `first - second`, which can overflow.

[prelude.ordering.compare_functions] **Provisional.** Each type with built-in ordering ([expressions.comparison.ordering]) has a compare function in its namespace, `compare(value, other) -> Ordering`: `Int.compare`, `Float.compare`, `Decimal.compare`, `String.compare` and the compare functions of the time types ([prelude.time.compare]). Each one agrees with `<` and `==`, except that `Float.compare` orders NaN and `-0.0f` ([prelude.float.compare]) and `Decimal.compare` ignores the scale ([prelude.decimal.compare]). A brand has no compare function of its own. A program writes `(first, second) => Int.compare(first.value, second.value)`.

[prelude.records.tuples] **Provisional.** A library function whose result has two parts gives a named record: `Entry` for map entries and for `Array.unfold`, `Partition` for `Array.partition`, `Split` for `Array.split_at` and `String.split_once`, and `Outcomes` for `Result.partition`. There's no generic pair type ([types.tuple.none]). Instead of `zip`, `unzip` and `enumerate`, a program uses `Array.zip_with`, `Array.map_indexed` and `Array.each_indexed`, and builds its own record in the function value.

```tero
// Valid
fn Invoice.compare_due(first: Invoice, second: Invoice) -> Ordering {
  return Date.compare(first.due_date, second.due_date);
}

fn newest_first(invoices: Array<Invoice>) -> Array<Invoice> {
  return Array.sort(invoices, (first, second) => Ordering.reverse(Invoice.compare_due(first, second)));
}
```

```tero
// Valid
fn split_overdue(invoices: Array<Invoice>, today: Date) -> Partition<Invoice> {
  return Array.partition(invoices, (invoice) => invoice.due_date < today);
}
```

## 17.13 NonZero

Status: Provisional.

`NonZero<T>` is the type of values of `T` that aren't zero ([types.nonzero.form]).

| Function | Meaning | Tier |
|---|---|---|
| `fn NonZero.from<T>(value: T) -> Option<NonZero<T>>` | `value` as a NonZero, or `Option.None` when it's zero ([prelude.nonzero.signature]) | Core |
| `fn NonZero.value<T>(number: NonZero<T>) -> T` | the value inside ([prelude.nonzero.value]) | Core |

See [types.nonzero.form].

[prelude.nonzero.signature] **Provisional.** `fn NonZero.from<T>(value: T) -> Option<NonZero<T>>`. Forced by: [types.nonzero.form] and the type form `NonZero<Int>` (chapter 6).

[prelude.nonzero.value] **Provisional.** `fn NonZero.value<T>(number: NonZero<T>) -> T` gives the value inside a `NonZero<T>`. It's how a program reads it ([types.nonzero.read]).

See [types.nonzero.args].

```tero
// Valid
fn average(total: Int, count: NonZero<Int>) -> Int {
  return total / count;
}
```

*Note:* With `count: Int`, the division is a compile error, because the divisor of `/` must have a non-zero type (chapter 7).

```tero
// Valid
fn seats_left(capacity: Int, booked: NonZero<Int>) -> Int {
  return capacity - NonZero.value(booked);
}
```
## 17.14 Time

Status: Draft.

The time types and their operations follow the JavaScript Temporal API (TC39 Temporal), with the ISO 8601 calendar only. This section states the Tero names, the adaptations, and the behaviour that Temporal's options would otherwise choose. Time literals are in chapter 3 (3.13). The `Clock` capability, which gives the current time and waits, is in chapter 16 (16.1).

### Model

[prelude.time.temporal] **Approved.** Each time type and each operation listed in this section has the meaning of its Temporal counterpart, with the option values of [prelude.time.no_options]. Where this section gives no other rule, Temporal's meaning applies.

[prelude.time.types] **Approved.** The prelude has these time types. Each is Temporal's type without the `Plain` prefix:

| Tero type | Temporal type | Holds |
|---|---|---|
| `Instant` | `Temporal.Instant` | an exact moment, with no zone or calendar |
| `ZonedDateTime` | `Temporal.ZonedDateTime` | an exact moment in a time zone |
| `DateTime` | `Temporal.PlainDateTime` | a wall-clock date and time, with no zone |
| `Date` | `Temporal.PlainDate` | a calendar date |
| `Time` | `Temporal.PlainTime` | a wall-clock time |
| `YearMonth` | `Temporal.PlainYearMonth` | a month of a year |
| `MonthDay` | `Temporal.PlainMonthDay` | a day of a month, in no year |
| `Duration` | `Temporal.Duration` | an amount of time, in calendar and time units |
| `TimeZone` | a Temporal time zone identifier | an IANA time zone |

[prelude.time.iso_calendar] **Approved.** The only calendar is ISO 8601. No type has a calendar, and no operation takes one.

[prelude.time.names] **Approved.** An operation is Temporal's method, declared in its type's namespace with a snake_case name (chapter 10). Its first parameter is the value the method is called on: Temporal's `date.add(duration)` is `Date.add(date, duration)`. A static Temporal method, such as `Temporal.PlainDate.from`, keeps its parameters.

[prelude.time.fields] **Approved.** Temporal's getters are read-only fields: `date.year`, `zoned.hour`, `duration.days`. A program can't build or change a time value with record syntax or `...`. It's a compile error. The values are made by literals (3.13), by the `from` functions, by the `Duration` unit functions and by the other operations of this section.

[prelude.time.range] **Approved.** Precision and range are Temporal's. The smallest unit is the nanosecond. An `Instant` or a `ZonedDateTime` is at most 10^8 days before or after 1970-01-01T00:00:00Z. A `Date` is from -271821-04-19 to +275760-09-13. A `DateTime` is from -271821-04-19T00:00:00.000000001 to +275760-09-13T23:59:59.999999999. In a `Duration`, the years, months and weeks are each less than 2^32 in magnitude, the days and time units together are less than 2^53 seconds, and all fields that aren't zero have the same sign.

[prelude.time.defect] **Approved.** Where Temporal throws for a reason other than text it can't read, the call is a defect: a result outside the range of its type, a duration outside its limits, and a misuse that the types can't show, such as a duration with calendar units given to `Instant.add` ([prelude.instant.add]). Only the `from` functions fail ([prelude.time.from]).

### Fixed options

[prelude.time.no_options] **Approved.** No operation takes an options argument. Each Temporal option has its default value:

| Temporal option | Value | Effect |
|---|---|---|
| `overflow` | `"constrain"` | a day that doesn't exist in the month becomes the last day of the month ([prelude.time.constrain]) |
| `disambiguation` | `"compatible"` | a wall-clock time that a zone skips or repeats gives one moment ([prelude.time.compatible]) |
| `offset` (in `ZonedDateTime.from`) | `"reject"` | an offset that doesn't match the zone fails ([prelude.zoned.from]) |
| `largestUnit` | `"auto"` | each `until` and `since` gives the largest unit that its type's rule states |
| `smallestUnit`, `roundingMode`, `roundingIncrement` | `"nanoseconds"`, no rounding | `until` and `since` give an exact duration |

[prelude.time.constrain] **Approved.** When adding years or months gives a day that the month doesn't have, the day becomes the last day of that month: `Date.add(@2026-01-31, Duration.months(1i))` is `@2026-02-28`, and `Date.add(@2028-01-31, Duration.months(1i))` is `@2028-02-29`.

[prelude.time.compatible] **Approved.** When a wall-clock date and time is read in a zone: a time that the zone skips, in a gap such as the start of summer time, moves forward by the length of the gap; a time that the zone repeats, in an overlap such as the end of summer time, gives the earlier of the two moments.

### Text

[prelude.time.from] **Approved.** Each of these functions reads text as Temporal's `from` reads a string, and fails with `TemporalFailure` ([failures.builtin.temporal]) when it can't:

```
fails TemporalFailure
fn Instant.from(text: String) -> Instant

fails TemporalFailure
fn ZonedDateTime.from(text: String) -> ZonedDateTime

fails TemporalFailure
fn DateTime.from(text: String) -> DateTime

fails TemporalFailure
fn Date.from(text: String) -> Date

fails TemporalFailure
fn Time.from(text: String) -> Time

fails TemporalFailure
fn Duration.from(text: String) -> Duration

fails TemporalFailure
fn TimeZone.from(name: String) -> TimeZone
```

Text that isn't ISO 8601 text of the right form, or that names a date or time that doesn't exist, such as `"2026-02-30"`, fails with `TemporalFailure.InvalidText { text }`. A zone name that the zone rules don't hold fails with `TemporalFailure.UnknownTimeZone { name }`. *Note:* as in Temporal, `Instant.from` needs a `Z` or a UTC offset in the text, and `Date.from` accepts a date and time and keeps the date.

[prelude.time.text] **Approved.** The text of a time value, which interpolation prints ([lexical.interpolation.text]) and encoding writes, is Temporal's `toString()` with its default options:

| Type | Text |
|---|---|
| `Instant` | `2026-12-14T08:00:00Z`, always in UTC |
| `ZonedDateTime` | `2026-12-14T09:00:00+01:00[Europe/Madrid]` |
| `DateTime` | `2026-12-14T09:00:00` |
| `Date` | `2026-12-14` |
| `Time` | `09:00:00`; a fraction of a second only when it isn't zero, without trailing zeros: `09:00:30.5` |
| `YearMonth` | `2026-12` |
| `MonthDay` | `12-14` |
| `Duration` | `PT2H30M`, `P1Y2M10D`, `-PT5S`; the zero duration is `PT0S` |
| `TimeZone` | its identifier: `Europe/Madrid` |

A year outside 0000 to 9999 is written with a sign and six digits: `+275760-09-13`.

### Time zones

[prelude.time_zone.from] **Approved.** `TimeZone.from(name)` makes a time zone from an IANA identifier, such as `"Europe/Madrid"` or `"UTC"`, as Temporal accepts it. An unknown name fails with `TemporalFailure.UnknownTimeZone { name }`.

[prelude.time_zone.rules] **Approved.** The zone rules are built into the program at compile time. The functions that use a zone are pure: they need no capability, and the same arguments always give the same result. *Note:* a program gets newer zone rules by being built again.

[prelude.time_zone.offset] **Draft.** `TimeZone.from` also accepts a fixed UTC offset, such as `"+01:00"`, as Temporal does. Forced by: [prelude.time.temporal].

[prelude.time_zone.id] **Draft.** A `TimeZone` has the field `id: String`, its identifier. Forced by: [prelude.time.text] and Temporal's `timeZoneId`.

### Durations

[prelude.duration.units] **Approved.** A duration is made with one function for each unit. The duration holds the count in that unit only, without balancing: `Duration.minutes(90i)` is `PT90M`.

```
fn Duration.years(count: Int) -> Duration
fn Duration.months(count: Int) -> Duration
fn Duration.weeks(count: Int) -> Duration
fn Duration.days(count: Int) -> Duration
fn Duration.hours(count: Int) -> Duration
fn Duration.minutes(count: Int) -> Duration
fn Duration.seconds(count: Int) -> Duration
fn Duration.milliseconds(count: Int) -> Duration
fn Duration.microseconds(count: Int) -> Duration
fn Duration.nanoseconds(count: Int) -> Duration
```

[prelude.duration.add] **Approved.** `fn Duration.add(duration: Duration, other: Duration) -> Duration` adds two durations as Temporal's `Duration.prototype.add`. Both are turned into nanoseconds, with a day as 24 hours, and added. The result is balanced up to the larger of the two largest units: `Duration.add(Duration.hours(1i), Duration.minutes(30i))` is `PT1H30M`. A duration with years, months or weeks in either argument is a defect ([prelude.time.defect]).

*Note:* a duration that mixes calendar units with other units, such as `P1M15D`, comes from `Duration.from` or from an `until` or `since`.

[prelude.duration.fields] **Approved.** A `Duration` has the fields `years`, `months`, `weeks`, `days`, `hours`, `minutes`, `seconds`, `milliseconds`, `microseconds` and `nanoseconds`, each an `Int`.

[prelude.duration.more] **Draft.** `fn Duration.subtract(duration: Duration, other: Duration) -> Duration`, `fn Duration.negated(duration: Duration) -> Duration` and `fn Duration.abs(duration: Duration) -> Duration`, and the fields `sign: Int` (`-1i`, `0i` or `1i`) and `blank: Bool`. Forced by: [prelude.time.names] applied to Temporal's `subtract`, `negated`, `abs`, `sign` and `blank`.

### Dates

[prelude.date.operations] **Approved.**

```
fn Date.add(date: Date, duration: Duration) -> Date
fn Date.subtract(date: Date, duration: Duration) -> Date
fn Date.until(date: Date, other: Date) -> Duration
fn Date.since(date: Date, other: Date) -> Duration
fn Date.to_date_time(date: Date, time: Time) -> DateTime
fn Date.to_zoned_date_time(date: Date, zone: TimeZone, time: Time) -> ZonedDateTime
```

[prelude.date.add] **Approved.** `Date.add` adds the years, then the months ([prelude.time.constrain]), then the weeks and days. The time units are turned into whole days, and the rest of a day is dropped. `Date.subtract(date, duration)` adds the negated duration.

[prelude.date.until] **Approved.** `Date.until(date, other)` gives the duration from `date` to `other`, in days: `Date.until(@2026-01-31, @2026-03-01)` is `P29D`. It's negative when `other` is earlier. `Date.since(date, other)` gives the duration from `other` to `date`.

[prelude.date.to_zoned] **Approved.** `Date.to_zoned_date_time(date, zone, time)` reads the date and time in the zone ([prelude.time.compatible]).

[prelude.date.fields] **Approved.** A `Date` has the fields `year`, `month`, `day` and `day_of_week`, each an `Int`. `month` is 1 to 12. `day_of_week` is 1 for Monday to 7 for Sunday.

[prelude.date.more_fields] **Draft.** A `Date` also has Temporal's other ISO fields: `day_of_year`, `week_of_year`, `year_of_week`, `days_in_week`, `days_in_month`, `days_in_year` and `months_in_year`, each an `Int`, `in_leap_year: Bool` and `month_code: String`. Forced by: [prelude.time.fields].

[prelude.date.more] **Draft.** `fn Date.to_year_month(date: Date) -> YearMonth` and `fn Date.to_month_day(date: Date) -> MonthDay`. Forced by: [prelude.time.names] applied to Temporal's `toPlainYearMonth` and `toPlainMonthDay`.

### Times

[prelude.time_of_day.fields] **Approved.** A `Time` has the fields `hour`, `minute`, `second`, `millisecond`, `microsecond` and `nanosecond`, each an `Int`.

[prelude.time_of_day.operations] **Draft.** `fn Time.add(time: Time, duration: Duration) -> Time`, `Time.subtract`, `fn Time.until(time: Time, other: Time) -> Duration` and `Time.since`. `Time.add` ignores the units above hours, and wraps past midnight. `Time.until` gives hours and smaller units. Forced by: [prelude.time.names] and [prelude.time.temporal].

### Date and time

[prelude.date_time.operations] **Approved.**

```
fn DateTime.add(date_time: DateTime, duration: Duration) -> DateTime
fn DateTime.to_zoned_date_time(date_time: DateTime, zone: TimeZone) -> ZonedDateTime
```

`DateTime.add` adds the calendar units as `Date.add`, then the time units, carrying into days. `DateTime.to_zoned_date_time` reads the date and time in the zone ([prelude.time.compatible]).

[prelude.date_time.fields] **Approved.** A `DateTime` has the fields of `Date` ([prelude.date.fields], [prelude.date.more_fields]) and of `Time` ([prelude.time_of_day.fields]).

[prelude.date_time.more] **Draft.** `DateTime.subtract`, `fn DateTime.until(date_time: DateTime, other: DateTime) -> Duration`, `DateTime.since`, `fn DateTime.to_date(date_time: DateTime) -> Date` and `fn DateTime.to_time(date_time: DateTime) -> Time`. `DateTime.until` gives days and smaller units. Forced by: [prelude.time.names] and [prelude.time.temporal].

### Zoned date and time

[prelude.zoned.operations] **Approved.**

```
fn ZonedDateTime.add(zoned: ZonedDateTime, duration: Duration) -> ZonedDateTime
fn ZonedDateTime.to_instant(zoned: ZonedDateTime) -> Instant
fn ZonedDateTime.to_date(zoned: ZonedDateTime) -> Date
fn ZonedDateTime.to_date_time(zoned: ZonedDateTime) -> DateTime
fn ZonedDateTime.to_time(zoned: ZonedDateTime) -> Time
fn ZonedDateTime.with_time_zone(zoned: ZonedDateTime, zone: TimeZone) -> ZonedDateTime
fn ZonedDateTime.start_of_day(zoned: ZonedDateTime) -> ZonedDateTime
```

[prelude.zoned.add] **Approved.** `ZonedDateTime.add` adds the years, months, weeks and days to the wall-clock date and time, as `DateTime.add`, and reads the result in the zone ([prelude.time.compatible]). It then adds the time units as exact time. Across a change to or from summer time, adding `Duration.days(1i)` keeps the wall-clock time, and adding `Duration.hours(24i)` doesn't.

[prelude.zoned.with_time_zone] **Approved.** `ZonedDateTime.with_time_zone` gives the same moment in another zone.

[prelude.zoned.start_of_day] **Approved.** `ZonedDateTime.start_of_day` gives the first moment of the same date in the same zone. It isn't 00:00 when the zone skips midnight on that date.

[prelude.zoned.from] **Approved.** The text that `ZonedDateTime.from` reads names its zone in brackets: `"2026-12-14T09:00+01:00[Europe/Madrid]"`. An offset that doesn't match the zone at that moment fails with `TemporalFailure.InvalidText`. Without an offset, the date and time are read in the zone ([prelude.time.compatible]).

[prelude.zoned.fields] **Approved.** A `ZonedDateTime` has the fields of `DateTime` ([prelude.date_time.fields]) and `time_zone: TimeZone`.

[prelude.zoned.more] **Draft.** `ZonedDateTime.subtract`, `fn ZonedDateTime.until(zoned: ZonedDateTime, other: ZonedDateTime) -> Duration` and `ZonedDateTime.since`, which give hours and smaller units, and the fields `offset: String`, `offset_nanoseconds: Int`, `hours_in_day: Int` and `epoch_milliseconds: Int`. Forced by: [prelude.time.names] and [prelude.time.temporal].

### Instants

[prelude.instant.operations] **Approved.**

```
fn Instant.add(instant: Instant, duration: Duration) -> Instant
fn Instant.until(instant: Instant, other: Instant) -> Duration
fn Instant.to_zoned_date_time(instant: Instant, zone: TimeZone) -> ZonedDateTime
```

[prelude.instant.add] **Approved.** `Instant.add` adds exact time. It takes a `Duration`, and a duration with years, months, weeks or days is a defect, as Temporal throws for it ([prelude.time.defect]). To add calendar units, a program converts the instant to a `ZonedDateTime`.

[prelude.instant.until] **Approved.** `Instant.until(instant, other)` gives the exact time from `instant` to `other`, in seconds and smaller units: two hours is `PT7200S`.

[prelude.instant.more] **Draft.** `Instant.subtract`, `Instant.since`, `fn Instant.from_epoch_milliseconds(milliseconds: Int) -> Instant`, and the field `epoch_milliseconds: Int`. Forced by: [prelude.time.names] and [prelude.time.temporal].

### Years and months, months and days

[prelude.year_month.operations] **Draft.** `YearMonth.from`, `YearMonth.add`, `YearMonth.subtract`, `YearMonth.until` and `YearMonth.since`, with years and months as the largest units, `fn YearMonth.to_date(year_month: YearMonth, day: Int) -> Date`, and the fields `year`, `month`, `days_in_month` and `in_leap_year`. Forced by: [prelude.time.names] and [prelude.time.temporal].

[prelude.month_day.operations] **Draft.** `MonthDay.from`, `fn MonthDay.to_date(month_day: MonthDay, year: Int) -> Date`, which gives February 28 for February 29 in a year that isn't a leap year, and the fields `month_code: String` and `day: Int`. Forced by: [prelude.time.names] and [prelude.time.temporal].

### Later

[prelude.time.later] **Draft.** These Temporal operations are candidates, with these names, when a need is shown: `with` and `with_time` (change some fields), `round`, `Duration.total`, `Duration.round`, `until` and `since` with another largest unit, a function that makes each type from its fields as Temporal's constructors do, `ZonedDateTime.time_zone_transition`, and `Instant.from_epoch_nanoseconds`. *Note:* Temporal's `epochNanoseconds` doesn't fit in an `Int`. Temporal's `toLocaleString`, `toJSON` and `valueOf` have no counterpart.

```tero
// Valid
fn Invoice.days_overdue(invoice: Invoice, today: Date) -> Int {
  return Date.until(invoice.due_date, today).days;
}
```

```tero
// Valid
fn Invoice.reminder_date(invoice: Invoice) -> Date {
  return Date.add(invoice.due_date, Duration.weeks(2i));
}
```

```tero
// Valid
fn meeting_in(zone: TimeZone) -> ZonedDateTime {
  return Date.to_zoned_date_time(@2026-12-14, zone, @09:00);
}
```

```tero
// Valid
fails TemporalFailure
fn parse_due_date(text: String) -> Date {
  return try Date.from(text);
}
```

```tero
// Invalid: [failures.fails.complete]
fn parse_due_date(text: String) -> Date {
  return try Date.from(text);
}
```

```tero
// Invalid: [prelude.time.fields]
fn first_of_month(date: Date) -> Date {
  return Date { day: 1i, ...date };
}
```

*Note:* `Instant.add(@2026-12-14T08:00:00Z, Duration.days(1i))` compiles, and it's a defect at run time ([prelude.instant.add]). `Instant.add(@2026-12-14T08:00:00Z, Duration.hours(24i))` is valid.

### Compare functions

[prelude.time.compare] **Provisional.** Each time type with built-in ordering ([expressions.comparison.time_order]) has a compare function for `Array.sort`, which gives Temporal's `compare` result as an `Ordering`:

| Function | Meaning | Tier |
|---|---|---|
| `fn Instant.compare(instant: Instant, other: Instant) -> Ordering` | order by moment | Core |
| `fn ZonedDateTime.compare(zoned: ZonedDateTime, other: ZonedDateTime) -> Ordering` | order by moment, whatever the zone | Core |
| `fn DateTime.compare(date_time: DateTime, other: DateTime) -> Ordering` | order in the calendar and the day | Core |
| `fn Date.compare(date: Date, other: Date) -> Ordering` | order in the calendar | Core |
| `fn Time.compare(time: Time, other: Time) -> Ordering` | order in the day | Core |
| `fn YearMonth.compare(year_month: YearMonth, other: YearMonth) -> Ordering` | order in the calendar | Core |
| `fn Duration.compare(duration: Duration, other: Duration) -> Ordering` | order by length | Core |

`Duration.compare` with a duration that has years, months or weeks is a defect, as for `<` ([expressions.comparison.duration_order]), unless the two durations are equal unit by unit. `MonthDay` and `TimeZone` have no compare function. *Note:* two `ZonedDateTime` values at the same moment in different zones are `Equal` for `ZonedDateTime.compare`, but not `==` ([types.equality.time]).

```tero
// Valid
fn by_due_date(dates: Array<Date>) -> Array<Date> {
  return Array.sort(dates, (first, second) => Date.compare(first, second));
}
```

## 17.15 ExitCode

Status: Provisional.

[prelude.exit_code] **Provisional.** The prelude declares `type ExitCode = | Success | Failure { code: Int };`. Chapter 16 states how the host reports it ([host.entry.exit_code]).

[prelude.exit_code.functions] **Provisional.** `ExitCode` has no functions in its namespace. A program builds its values as variants: `ExitCode.Failure { code: 2i }`.

```tero
// Valid
fn exit_for(ok: Bool) -> ExitCode {
  return match ok {
    true => ExitCode.Success,
    false => ExitCode.Failure { code: 1i },
  };
}
```

## 17.16 Machines, snapshots, addresses and tasks

Status: Provisional.

The machine operations `start`, `send`, `wait`, `snapshot`, `done` and `run` are defined in chapter 13. The `Tasks` operations are defined in chapter 14.

[prelude.machine.type] **Approved.** `Machine<Context, Event, Rejection>` is the type a machine declaration gives. Its parameters are the context type, the event type and the rejection type. A machine with no rejection uses `Never`.

See [machines.address.value] and [machines.snapshot.form].

[prelude.machine_values.functions] **Provisional.** `Address<M>`, the address of a running machine ([machines.address.value]), `Snapshot<M>`, the record `{ state, context }` ([machines.snapshot.form]), and `FinalSnapshot<M>`, the same record for a final state ([machines.done.type]), have no functions in their namespaces. A program uses them through the machine operations of chapter 13 and reads the fields of a snapshot.

[prelude.tasks.operations] **Approved.** The `Tasks` capability has the operations `all`, `first` and `within`. `Tasks.all(items, limit, f)` gives the results in item order. `Tasks.first(items, limit, f)` gives a `Result` that holds the first success, or an `Array` of all the errors. `Tasks.within(duration, f)` fails with `TimedOut` when the duration passes. It waits through the `Clock` handler in place ([tasks.within.clock]).

See [tasks.limit.type].

*Note:* Approved examples pass `5i` as the limit. If [tasks.limit.type] is approved, those examples change.

See [tasks.signature.exact] and [failures.builtin.types].

```tero
// Valid
needs Suppliers, Tasks
fn fastest_price(product: ProductId, suppliers: Array<SupplierId>) -> Result<Decimal, Array<SupplierFailure>> {
  return Tasks.first(suppliers, 3i, (supplier) => catch Suppliers.price(product, supplier));
}
```

```tero
// Valid
needs Clock, Suppliers, Tasks
fn quote(request: QuoteRequest) -> QuoteOutcome {
  let priced = catch Tasks.within(Duration.seconds(2i), () => catch Suppliers.price(request.product, request.supplier));
  return QuoteOutcome { request, priced };
}
```
## 17.17 Build types

Status: Approved.

[prelude.build.module] **Approved.** `"@tero/build"` is a standard module. Its types aren't in the prelude. A project file or a module file imports them (4.6).

[prelude.build.types] **Approved.** `"@tero/build"` declares these types:

```tero
type Project<L> = {
  name: String,
  layers: Array<L>,
  packages: Array<Package>,
};

type Package = {
  name: String,
  version: String,
};

type Module<L> = {
  layer: L,
  uses: Array<String>,
  exports: Array<String>,
};
```

See [modules.project.type] and [modules.mod.type].

```tero
// Valid
// In mail/mod.tero:
from "@tero/build" import { Module };
from "project" import { Layer };

fn module() -> Module<Layer> {
  return Module {
    layer: Layer.Adapters,
    uses: ["billing", "@stripe"],
    exports: [],
  };
}
```
