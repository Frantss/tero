# 0011 · Type system and inference

[Proposal and open questions](README.md) · [Reference](../../spec/README.md)

Examples build on earlier declarations. Rule IDs marked as proposed describe changes to the Reference.

## Declaring a refinement

`where` is contextual [names.keyword.contextual]. Recognize it as a keyword only when it introduces a refinement after a type. Elsewhere it remains an ordinary identifier, including in a declaration or after a dot.

```tero
// Valid under this proposal
type Query = { where: String };

fn where(query: Query) -> String {
  return query.where;
}
```

```tero
// Valid under this proposal
fn is_positive(n: Int) -> Bool {
  return n > 0i;
}

type Positive = Int where (n) => is_positive(n);
type NonEmpty<T> = Array<T> where (items) => Array.length(items) > 0i;
type Pair<T> = Array<T> where (items) => Array.length(items) == 2i;

type Scores = {
  values: Array<Int where (n) => n >= 0i and n <= 100i>,
};

fn as_non_empty<T>(pair: Pair<T>) -> NonEmpty<T> {
  return pair;
}
```

- `Base where (parameter) => condition` can appear anywhere a type is expected. A named declaration gives the condition a reusable name. It adds no nominal identity. A further refinement adds a condition to those already established.
- The predicate is a unary function value. Its parameter type comes from `Base` and its result must be `Bool` or `Result<Unit, E>` [types.refinement.predicate] (proposed). See [typed rejection](validation.md#detailed-failures). Write the lambda even for a call to a declared function [expressions.function.form] [expressions.call.function_value]. There is no implicit `value` binding.
- A predicate must use no capabilities and let no failure escape. A named helper may use `fail` to give a reason. Inside the lambda, `catch` turns the failure into data [failures.catch.result]. Direct `fail` and `try` remain illegal there [failures.lambda.no_fail]. Function-value syntax alone does not establish purity [expressions.function.effects]. Purity alone does not prove termination or freedom from defects.
- Generic predicates follow [types.generic.noclass]. `Pair<T>` implies `NonEmpty<T>` because length two implies positive length, independently of `T`.
- Revise [types.decl.form], [types.alias.none], [types.nominal] and [types.subtype.none] to distinguish named refinements from nominal declarations. Forgetting a proven condition changes neither representation nor numeric type [types.conversion.none]. A bare type alias remains invalid.

### Refinement precedence

Bind `where` to the immediately preceding type [types.refinement.precedence] (proposed). Inside type arguments it refines the argument. After the closing `>` it refines the enclosing type. In a function type the result consumes its refinement before the function type ends [types.function.form].

```tero
// Valid under this proposal
type Scores = Array<Int where (n) => n >= 0i>
  where (items) => Array.length(items) > 0i;

type Calculator = {
  calculate: (Int) => Int where (n) => n >= 0i,
};
```

For `Scores`, the inner predicate rejects a negative element and the outer predicate rejects an empty array. Test those cases independently and accept `[0i]`. For `Calculator`, the argument can be negative but the result cannot. The predicate parameter is an `Int`, not a function.

## Impossible refinements

Reject a refinement at its declaration or inline use when the compiler proves that no value can satisfy it [types.refinement.impossible] (proposed). Include constraints inherited from the base type. If satisfiability is unknown, accept the declaration and still require evidence at construction.

```tero
// Invalid: [types.refinement.impossible] (proposed)
type Negative = Positive where (n) => n < 0i;
```

For dependent conditions, distinguish a contradiction for every permitted dependency from one impossible combination of inputs. No `n` can satisfy `n > minimum and n < minimum`. In contrast, `n > minimum` alone admits valid pairs. Reject a construction that supplies the largest `Int` as that strict lower bound, not the entire declaration. Test both cases and a predicate with unknown satisfiability.

## Predicate evaluation

Apply ordinary Tero evaluation to predicates [types.refinement.evaluation] (proposed). Accept `true` or `Result.Ok { value: () }`. Reject `false` or `Result.Err { error }`. A defect remains a defect [memory.defect.unhandled]. A predicate that does not terminate produces no validation result. Neither outcome becomes `false`, `Option.None`, a JSON mismatch or a discarded test candidate. The property generator's attempt budget bounds candidate count, not evaluation time.

```tero
// Valid under this proposal
type SmallSquare = Int where (n) => n * n < 100i;

fn validate_square(n: Int) -> Option<SmallSquare> {
  return Refine.from(n);
}
```

Test dynamic inputs `9i` (accepted), `10i` (rejected) and `4_000_000_000i` (overflow defect). Replacing the predicate with `n > -10i and n < 10i` would hide the overflow. Proofs and check elimination must preserve evaluation order and short-circuit behaviour [expressions.logic.short_circuit]. A condition true only on successful evaluation does not by itself justify skipping a potentially defective or diverging check. A prior successful evaluation on the same immutable inputs supplies stronger evidence.

### Recursive predicates

Allow pure, non-failing predicates to call themselves or each other [types.refinement.recursion] (proposed). Runtime validators execute those calls normally. Static proof does not require unfolding recursion. A proof obligation already being checked cannot serve as its own evidence, directly or through another predicate. Stop that proof path and consider independent evidence. Reject the use if no proof remains, not the recursive function declaration.

```tero
// Valid under this proposal
fn is_even(n: Int) -> Bool {
  return match n {
    0i => true,
    1i => false,
    2i.. => is_even(n - 2i),
    _ => false,
  };
}

type NonNegativeEven = Int where (n) => is_even(n);

fn checked_even(n: Int) -> Option<NonNegativeEven> {
  return match is_even(n) {
    true => Option.Some { value: n },
    false => Option.None,
  };
}
```

The true branch records a completed check. Test this evidence with direct and mutual recursion, and reject a proof that depends solely on an unfinished obligation. No recursive call needs to run during compilation.

## What the compiler knows

```tero
// Valid under this proposal
fn increment(n: Positive) -> Positive {
  return n + 1i;
}

fn increment_if_positive(n: Int) -> Option<Positive> {
  return match is_positive(n) {
    true => Option.Some { value: increment(n) },
    false => Option.None,
  };
}
```

Track facts about immutable values [types.value.immutable]. Start with declared requirements and literal values. Carry evidence through bindings, field reads and calls with proven return guarantees. Add the condition of a branch when checking its body. At a join, retain only guarantees established on every path that reaches it. A guard can establish evidence inside an arm without making that arm count for exhaustiveness [matching.guard.no_coverage].

Use two kinds of proof:

1. **Reason from the expression.** Analyze supported predicate bodies, comparisons and arithmetic. For example, the body of `is_positive` proves that `42i` satisfies `Positive`.
2. **Remember an established predicate.** If the same pure predicate returned `true` or `Result.Ok` for the same immutable arguments, that evidence suffices even when the compiler cannot analyze its body. Include the resolved declaration, specialization and captured dependencies in the comparison. A check against one limit proves nothing about another limit without further evidence.

### Mandatory proof system

The Reference defines the proofs that determine acceptance [types.refinement.deterministic] (proposed). Every implementation must accept a proof the rules establish and reject an unmet obligation even if another technique could prove it. Solver choice, inlining, optimization level and elapsed time cannot change the verdict.

| Required reasoning | Example obligation |
|---|---|
| Constant evaluation | Establish `42i > 0i` using the language's numeric semantics. |
| Boolean implication | From `a and b` infer `a`. Respect short-circuit evaluation. |
| Interval arithmetic | Doubling an integer percentage produces a successful result between zero and 200 inclusive. |
| Relational inference | From `a < b` and `b < c` infer `a < c` for integers. |
| Equality propagation | Transfer positivity between equal integers. Equal Decimals need not have identical text. |
| Disjunction | A choice of `1i` or `-1i` excludes zero. |
| Predicate identity | Reuse a completed check on the same immutable inputs and captures. |
| Predicate analysis | Analyze the supported expressions of a pure predicate helper without requiring recursive evaluation. |
| Dependent contracts | Substitute actual arguments into length, field and result guarantees. |

These are required capabilities. The Reference still needs the exact inference and stopping rules for each. Test positive and negative cases against those rules across build modes and targets. Include a case outside the specified rules that a stronger solver could prove. It must still require explicit evidence. Extra reasoning may optimize an accepted program only if it preserves observable behaviour, including [predicate evaluation](#predicate-evaluation).

 Unknown evidence is insufficient. Report the required condition, what the compiler established and, where available, a counterexample. Never insert a hidden validator.

### Relationships between values

Track relationships among immutable values, including facts from parameter contracts, equality tests and branch conditions [types.refinement.relations] (proposed). For integers, compose order transitively, transfer numeric bounds across equality, derive equality from opposite non-strict bounds and combine inequality with a non-strict bound to prove strict order.

```tero
// Valid under this proposal
fn upper_bound(
  a: Int,
  b: Int where (n) => n > a,
  c: Int where (n) => n > b,
) -> Int where (n) => n > a {
  return c;
}

fn distance(start: Int, end: Int) -> Option<Positive> {
  return match end > start {
    true => Option.Some { value: end - start },
    false => Option.None,
  };
}
```

For `distance`, the strict ordering proves positivity on successful subtraction, not absence of overflow. Test transitivity, transfer of positivity between equal integers and loss of branch-local facts after a join. Use only implications valid for the operand type. For example, a false Float comparison does not prove the opposite ordering when NaN is possible [types.float.ieee]. Numeric equality of Decimals does not establish identical text [types.equality.decimal].

### Function boundaries

At an ordinary call, use only the declared signature, instantiated with the actual arguments and inferred type arguments [types.refinement.boundary] (proposed). Local evidence helps prove the return contract but does not strengthen it for callers [types.infer.body] [functions.declaration.annotated]. Apply this rule even in the same module and after inlining. Analysis of a predicate used in a refinement remains available to prove that condition.

```tero
// Invalid: [types.refinement.boundary] (proposed)
fn default_count() -> Int {
  return 42i;
}

fn positive_count() -> Positive {
  return default_count();
}
```

Changing only the declared result of `default_count` to `Positive` makes the caller valid. Test both signatures across module boundaries. With the original `Int` signature, changing the body from `42i` to `0i` must not change which calls compile.

### Refinements across modules

The predicate of a visible refinement and its supported logical consequences are part of its contract [types.refinement.visibility] (proposed). Importing the refinement suffices for proof and validation across module and package boundaries. Resolve helper names in the defining module. This does not bring those helpers into the caller's scope or grant permission to construct opaque values [modules.visible.export] [types.opaque.build].

```tero
// Valid under this proposal
from "numbers" import { Positive };

fn initial_count() -> Positive {
  return 5i;
}
```

With the earlier definition of `Positive` in `numbers`, the caller can prove `5i > 0i` without importing `is_positive`. Changing the helper's condition to `n > 10i` must invalidate the proof. Track dependencies through predicate helpers and recheck affected consumers even if the refinement declaration itself did not change. Verify that incremental and clean builds agree [types.refinement.visibility].

### Joining branches

At a join, combine the possible results of reachable, returning arms by logical disjunction [types.refinement.join] (proposed). A later requirement must hold for every alternative. Preserve gaps between alternatives. An arm of type `Never` contributes no result [failures.fail.never]. This extends [matching.arm.type] for refinements of a common underlying type without introducing a source-level union or merging unrelated brands.

```tero
// Valid under this proposal
fn divide_by_sign(total: Int, positive: Bool) -> Int {
  let divisor = match positive {
    true => 1i,
    false => -1i,
  };
  return total / divisor;
}
```

The possible divisors are exactly `1i` and `-1i`. The interval between them would lose the proof that zero is excluded. Test that replacing either arm with `0i` fails [expressions.arithmetic.divisor]. Also test that joining `Positive` with zero proves non-negativity, joining it with an unrestricted `Int` loses that guarantee, and joining it with `Never` preserves positivity.

### Generic inference

Infer the strongest supported guarantee consistent with all arguments and the expected type [types.refinement.infer] (proposed). For values supplied at the same type parameter, join their possibilities just as for branches. Respect variance when collecting constraints from callbacks. Apply this rule to generic calls, generic constructors and collection literals [types.generic.infer] [types.generic.explicit] [types.collection.items].

```tero
// Valid under this proposal
fn choose<T>(condition: Bool, first: T, second: T) -> T {
  return match condition {
    true => first,
    false => second,
  };
}

fn divide_by_choice(total: Int, condition: Bool) -> Int {
  let divisor = choose(condition, 2i, -3i);
  return total / divisor;
}
```

The signature alone lets the caller infer that the result is either `2i` or `-3i`. The later division does not participate in inference. Swapping the arguments preserves the guarantee. Test both orders, a zero alternative, an unrestricted `Int` argument and two distinct brands. Neither inference nor the expected result can erase nominal identity. Evidence alone does not require separate executable copies of a generic function [types.static.erased].

## Evidence at scope exits

Before a binding leaves scope, derive the supported consequences of dependent facts that can be stated using the result and surviving bindings [types.refinement.scope] (proposed). Discard facts that still require inaccessible names. Do not retain hidden references or introduce run-time captures for proofs [types.static.erased]. At a function boundary, use these consequences to verify the declared contract. Callers see only that contract [types.refinement.boundary].

```tero
// Valid under this proposal
fn above_threshold(numbers: Array<Int>, strict: Bool) -> Array<Positive> {
  let selected = match strict {
    true => {
      let minimum = 10i;
      return Array.filter(numbers, (n) => n > minimum);
    },
    false => Array.filter(numbers, (n) => n > 0i),
  };
  return selected;
}
```

The true arm proves positivity before `minimum` leaves scope. The other arm proves it directly. Test the same result with an unknown positive threshold, and reject an unrestricted threshold because it could admit negative elements.

## Underlying operations

Refinements restrict values, not behaviour [types.refinement.operations] (proposed). Use the common underlying type to check operands. Distinct refinements of `Int` can be compared directly. Refining an `Int` does not permit comparison with a `Decimal` or a distinct brand [expressions.comparison.same_type] [types.brand.distinct].

```tero
// Valid under this proposal
type BelowZero = Int where (n) => n < 0i;

fn above(a: Positive, b: BelowZero) -> Bool {
  return a > b;
}

fn describe_quantity(n: Positive) -> String {
  return "Quantity: {n}";
}
```

Inherit equality, ordering, sorting, hashing, key identity, interpolation and wire representation. Preserve the underlying restrictions: a refinement cannot give an unordered type built-in ordering or make an unprintable value printable [types.ordering.sort] [lexical.interpolation.printable]. Arithmetic uses the underlying operator and proves result guarantees separately. No new hooks or run-time representation are needed [types.equality.hook.none] [types.static.erased]. Test the same value under distinct refinements for equal comparison, identical text and a single map entry.

## Arithmetic and division

```tero
// Valid under this proposal
type Percentage = Int where (n) => n >= 0i and n <= 100i;

fn double(n: Percentage) -> Int where (result) => result >= 0i and result <= 200i {
  return n * 2i;
}

fn divide(total: Int, divisor: Int) -> Option<Int> {
  return match divisor == 0i {
    true => Option.None,
    false => Option.Some { value: total / divisor },
  };
}
```

```tero
// Invalid: [types.refinement.proof] (proposed)
fn double_percentage(n: Percentage) -> Percentage {
  return n * 2i;
}
```

The successful result of doubling a percentage lies in `0i..=200i`. At `51i` the result is `102i`, so the second return contract fails.

| Arithmetic fact | Consequence |
|---|---|
| Overflow is certain | Compile error [expressions.arithmetic.proven_overflow] (proposed) |
| Overflow is possible | Keep the existing defect on overflow [memory.defect.overflow] |
| Every successful result satisfies the requirement | Accept, as in `increment` |
| A successful result can violate the requirement, or proof is missing | Compile error [types.refinement.proof] (proposed) |

Revise [memory.defect.proven] before implementing this decision. It currently forbids compile-time overflow diagnostics outside top-level constants, even for certain overflow. Apply the actual numeric semantics, including Decimal precision and rounding [types.decimal.precision]. Do not assume mathematical identities that fail for the operand type.

### NonZero is a breaking change

`NonZero<Int>` and `NonZero<Decimal>` are prelude refinements excluding numeric zero [types.nonzero.form] [types.nonzero.args]. A positive divisor, a non-zero literal and the false branch above all discharge [expressions.arithmetic.divisor] by ordinary inference. Float keeps IEEE division.

Remove the special literal rule [types.nonzero.literal] and both namespace functions [types.nonzero.read] [prelude.nonzero.signature] [prelude.nonzero.value]. Calls to `NonZero.from` and `NonZero.value` are ordinary unresolved calls. No aliases, deprecation period, migration diagnostics or automatic rewrites.

### Arithmetic on branded refinements

Keep the same-brand result of `+` and `-` [expressions.arithmetic.brand] [types.brand.arith.result]. Check that every successful result satisfies the brand's wrapped refinement [types.refinement.proof]. Use facts about the operands at the operation site. If the proof fails, reject the operation even when the caller discards the result. Do not unwrap implicitly or insert a run-time check. The operator set stays the same [expressions.arithmetic.brand_limits].

```tero
// Valid under this proposal
type Quantity = brand Positive;

fn combine(a: Quantity, b: Quantity) -> Quantity {
  return a + b;
}

fn subtract(
  a: Quantity,
  b: Quantity where (n) => n < a,
) -> Quantity {
  return a - b;
}
```

```tero
// Invalid: [types.refinement.proof] (proposed)
fn difference(a: Quantity, b: Quantity) -> Quantity {
  return a - b;
}
```

Same-brand ordering compares the wrapped numbers [expressions.comparison.ordering]. In `subtract`, the strict bound proves a positive difference. In `difference`, equal quantities would produce zero. Test both cases and the weaker bound `n <= a`, which also admits equality.

## Dependent refinements

Parameter predicates may refer to earlier parameters. A return predicate may refer to any parameter. At a call, use the actual argument values in these conditions, without evaluating arguments again.

```tero
// Valid under this proposal
fn clamp(
  minimum: Int,
  maximum: Int where (n) => n >= minimum,
  value: Int,
) -> Int where (n) => n >= minimum and n <= maximum {
  return match value {
    n when n < minimum => minimum,
    n when n > maximum => maximum,
    n => n,
  };
}
```

The final arm needs evidence that both earlier guards failed. At `clamp(0i, 100i, input)` the return guarantee proves `Percentage`, even for unknown `input`.

Record fields may depend on other fields in any declaration order. Reject dependency cycles. Check the complete new record, including fields copied by spread [types.record.spread].

```tero
// Valid under this proposal
type Interval = {
  minimum: Int,
  maximum: Int where (n) => n >= minimum,
};

fn lower_minimum(interval: Interval) -> Interval {
  return Interval { minimum: interval.minimum - 1i, ...interval };
}
```

```tero
// Invalid: [types.refinement.proof] (proposed)
fn broken_interval() -> Interval {
  let interval = Interval { minimum: 10i, maximum: 20i };
  return Interval { minimum: 30i, ...interval };
}
```

Re-establish every affected guarantee, following dependencies transitively. The copied maximum is still `20i`. Evidence about the old minimum cannot establish `20i >= 30i`. In `lower_minimum`, every successful subtraction preserves the relationship.

## Refinements in immutable collections

Allow a weaker guarantee when a type parameter occurs only in output positions [types.refinement.covariance] (proposed). This includes array and set elements, both map keys and values, `Option` payloads and immutable record fields. Check occurrences through nested types. Immutability alone is insufficient: a record can store a function that consumes its type parameter.

```tero
// Valid under this proposal
fn numbers(values: Array<Positive>) -> Array<Int> {
  return values;
}

fn increment_all(values: Array<Positive>) -> Array<Positive> {
  return Array.map(values, (n) => n + 1i);
}

fn initial_values() -> Array<Positive> {
  return [1i, 2i, 3i];
}
```

Weakening requires no traversal, copy or run-time conversion [types.collection.kinds]. A literal must establish the required condition for every element [types.collection.items]. A transformation establishes its result guarantee from its callback's result. Test these cases against the reverse direction below and a literal containing zero.

```tero
// Invalid: [types.refinement.proof] (proposed)
fn positives(values: Array<Int>) -> Array<Positive> {
  return values;
}
```

### Map keys and record fields

Weakening a key refinement preserves equality, hashing and insertion order [types.map.key] [prelude.map.order]. Inserting a key outside the old domain creates a new map. The original keeps its guarantee. The same applies to replacing a field in a widened record [types.value.immutable].

```tero
// Valid under this proposal
type Entry<T> = { key: T, label: String };

fn widen_map(entries: Map<Positive, String>) -> Map<Int, String> {
  return entries;
}

fn widen_entry(entry: Entry<Positive>) -> Entry<Int> {
  return entry;
}

fn reset_key(entry: Entry<Positive>) -> Entry<Int> {
  let widened = widen_entry(entry);
  return Entry { key: 0i, ...widened };
}
```

Within the same record declaration, prove every target field requirement, including dependent conditions. A field declared as `Positive` can be read as `Int`, but its declaration still requires a positive value on construction. Two separately declared record types remain distinct even with identical fields [types.nominal]. Test reverse narrowing of both examples, an unrelated record with the same fields, and a field that consumes `T` through a callback [types.refinement.function].

## Refinements in function types

A replacement may require less and guarantee more [types.refinement.function] (proposed). For each parameter, prove that every argument the caller may supply satisfies the replacement's requirement. For the result, prove that the replacement's guarantee implies the caller's expectation. Reverse the direction at each nested parameter position and preserve it at each result position [types.function.form].

```tero
// Valid under this proposal
fn adapt(operation: (Int) => Positive) -> (Positive) => Int {
  return operation;
}
```

```tero
// Invalid: [types.refinement.function] (proposed)
fn unsafe_input(operation: (Positive) => Int) -> (Int) => Int {
  return operation;
}
```

```tero
// Invalid: [types.refinement.function] (proposed)
fn unsafe_result(operation: (Int) => Int) -> (Int) => Positive {
  return operation;
}
```

Test the two directions independently. In the first rejection the caller could supply zero. In the second the operation could return zero. Neither substitution introduces an adapter or a run-time check.

## Pattern matching

Use proven facts about the matched value to narrow the domain for coverage and reachability [matching.coverage.refined] (proposed). Include declared refinements and facts established on the path to the match. Keep the full underlying domain wherever the compiler cannot prove a restriction [matching.coverage.complete] [matching.coverage.by_values].

```tero
// Valid under this proposal
fn describe(value: Percentage) -> String {
  return match value {
    0i => "Empty",
    1i..=99i => "Partial",
    100i => "Full",
  };
}
```

These patterns cover every possible percentage [matching.coverage.int]. Test three edits separately: omit `100i` and report the missing case, append a wildcard and reject it as unreachable [matching.arm.unreachable], or prepend `-1i` and reject it as impossible even in the first arm [matching.coverage.refined]. A predicate the compiler cannot analyze cannot justify dropping a case. Guards still establish facts inside arms without contributing to coverage [matching.guard.no_coverage].
