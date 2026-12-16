# 0011 · Library and testing

[Proposal and open questions](README.md) · [Reference](../../spec/README.md)

Examples use [Positive, NonEmpty and Pair](architecture.md#declaring-a-refinement). The signatures below are proposed prelude declarations.

## Array access

Add `Array.at` with this prelude signature [prelude.array.at] (proposed):

```tero
fn Array.at<T>(
  items: Array<T>,
  index: Int where (i) => i >= 0i and i < Array.length(items),
) -> T
```

Require proof of both bounds for this array at the call site. Reject a known out-of-bounds index **and an index whose bounds are unknown**. Never insert a run-time fallback. The exact index need not be constant if its bounds are proven. Keep `Array.get` returning `Option<T>` for uncertain access [prelude.array.get_signature]. Update [expressions.form.no_index] to describe both calls.

```tero
// Valid under this proposal
fn first<T>(items: NonEmpty<T>) -> T {
  return Array.at(items, 0i);
}

fn pair_item<T>(items: Pair<T>, index: Int where (i) => i == 0i or i == 1i) -> T {
  return Array.at(items, index);
}
```

```tero
// Invalid: [prelude.array.at] (proposed)
fn unchecked(index: Int) -> String {
  let names = ["Ana", "Luis", "Maria"];
  return Array.at(names, index);
}
```

Point at `index`, report the missing proof `0i <= index and index < 3i` and suggest `Array.get(names, index)`. Test literals at both endpoints, a negative index, an index equal to the length, a non-negative index without an upper bound, and a bound established for a different array with no known length relationship. Even `0i` requires evidence that the array is non-empty.

## Standard library contracts

Declare guarantees in library signatures, using the same dependent result types as user functions [prelude.array.length_contracts] (proposed). The checker instantiates those signatures at calls. It must not infer facts from a function's name or inspect its implementation at the call site.

```tero
fn Array.map<T, U>(
  items: Array<T>,
  change: (T) => U,
) -> Array<U> where (result) => Array.length(result) == Array.length(items)
```

| Operation | Length on successful return |
|---|---|
| `Array.map`, `Array.reverse`, `Array.sort` | Exactly the input length |
| `Array.append` | Input length plus one |
| `Array.concat` | Sum of the two input lengths |
| `Array.filter` | At least zero and at most the input length |

```tero
// Valid under this proposal
fn third_doubled() -> Int {
  let numbers = [1i, 2i, 3i];
  let doubled = Array.map(numbers, (n) => n * 2i);
  return Array.at(doubled, 2i);
}
```

Test each signature against its implementation on empty and non-empty arrays. Verify that replacing the map with a filter of unknown selectivity loses the proof for index two [prelude.array.at]. A user function with the same length contract must supply the same evidence [types.refinement.boundary].

### Higher-order contracts

Let a function declare how a callback's result constrains its own result or inputs [types.refinement.callback] (proposed). Instantiate this evidence only for a pure, non-failing predicate and the same immutable inputs and captures. A callback type such as `(T) => Bool` alone does not establish purity [expressions.function.effects]. Effectful callbacks remain callable but supply no predicate evidence. Independent guarantees, such as an index being in bounds, still hold.

| Operation | Declared guarantee for a pure predicate |
|---|---|
| `Array.filter` | Every returned element passed the predicate. |
| `Array.find` | A present payload passed the predicate. |
| `Array.all` | A true result proves the predicate for every input element, including vacuous success on an empty array. |
| `Array.find_index` | A present index is in bounds for the input and the element at that index passed the predicate. |

```tero
// Valid under this proposal
fn positives(numbers: Array<Int>) -> Array<Positive> {
  return Array.filter(numbers, (n) => n > 0i);
}

fn validated_numbers(numbers: Array<Int>) -> Option<Array<Positive>> {
  return match Array.all(numbers, (n) => n > 0i) {
    true => Option.Some { value: numbers },
    false => Option.None,
  };
}
```

Write these contracts with ordinary dependent refinements. For example, the prelude signatures below show the element guarantee together with the independent length bound for `filter`.

```tero
fn Array.filter<T>(
  items: Array<T>,
  test: (T) => Bool,
) -> Array<T where (item) => test(item)> where (result) =>
  Array.length(result) <= Array.length(items)

fn Array.find<T>(
  items: Array<T>,
  test: (T) => Bool,
) -> Option<T where (item) => test(item)>
```

At the call, substitute the actual callback. When purity is unknown or the callback is effectful, forget the callback-dependent guarantee. For `filter`, the result still carries the length bound. Check the implementation's conditional promise under the assumption that the callback is pure. The ordinary implementation must also type-check without using that assumption for calls that permit effects.

Use the evidence from the original calls without running the callback again. Test a captured lower bound, a successful search at the last index, a failed search and an effectful callback. A user-defined function with the same contract must produce the same evidence. A wrapper that declares only an unrefined return type does not expose it [types.refinement.boundary].

## Property tests

`any T` generates values that satisfy all of `T`'s refinements [host.test.refined] (proposed). Use existing property syntax and eligibility rules [host.test.property] [host.test.generation]. No custom generator hooks are required.

```tero
// Valid under this proposal
from "@tero/test" import { Expect };

type Percentage = Int where (n) => n >= 0i and n <= 100i;

fn complement(value: Percentage) -> Percentage {
  return 100i - value;
}

suite Complement(value: Percentage) {
  "applying twice restores the original" {
    try Expect.equal(complement(complement(value)), value);
  }
}

test "percentage complement" {
  check Complement(any Percentage);
}
```

Generate directly within known numeric bounds and collection length limits. Generate dependent fields in dependency order. For remaining predicates, validate candidates and count only accepted inputs toward `--runs`. If the bounded attempt budget runs out, report generation failure with the seed, target and number of valid inputs. Exhaustion neither passes the test nor proves the type empty.

Shrink only to candidates that still satisfy the complete contract and reproduce the failure [host.test.property_runs]. Recheck affected dependent fields after each change. Test a singleton range, a non-empty array, an interval whose bounds shrink together, and an unsupported predicate that exhausts the budget. Replaying the seed must reproduce generation and shrinking.
