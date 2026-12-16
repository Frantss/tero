# 0011 · Refinement types

**Status: Accepted** · 15 December 2026

[Proposal index](../README.md) · [Types](../../spec/reference/06-types.md) · [Expressions](../../spec/reference/07-expressions.md) · [Prelude](../../spec/reference/17-prelude-and-library.md)

## Decision

Let a type state which of its values a program accepts. The compiler tracks evidence for that condition. If it cannot prove a requirement, the program must establish it explicitly. The `Refine` namespace provides explicit run-time checks.

A **refinement** restricts values. A **brand** gives them a distinct identity. Either can be used independently, or a brand can wrap a refinement.

```tero
// Valid under this proposal
type Port = Int where (n) => n >= 0i and n <= 65_535i;
type Destination = Port where (n) => n > 0i;
type ServicePort = brand Destination;

fn default_port() -> ServicePort {
  return ServicePort { value: 8_080i };
}

fn parse_port_number(text: String) -> Option<Port> {
  return Option.and_then(Int.parse(text), (n) => Refine.from(n));
}

fn number_of(port: ServicePort) -> Int {
  return port.value;
}
```

The [configuration spike](../0008-configuration-manager/spike/config/resolve.tero) checks the port range but returns `Option<Int>`. Change its result to `Option<Port>` and the field of `Value.Port` to `number: Port`. Now every producer must establish the range. The spike's separate rules for digits and text length still belong in the parser.

`Destination` satisfies `Port`, which satisfies `Int`. A `Port` alone does not prove `Destination`: zero is a counterexample. `ServicePort` still requires explicit construction and `.value` [types.brand.build]. Another brand of `Destination` cannot stand in for it [types.brand.distinct].

## Agreed design

The compiler must prove a refinement at each use. A proof can come from the declared contract, inference or a successful explicit check. An unknown fact is not proof. The proposal introduces no implicit run-time validation.

| Situation | Result |
|---|---|
| A literal or branch proves the requirement | Use the value directly. |
| The compiler cannot prove it | Reject the use. The caller can branch or validate. |
| Input is untrusted | `Refine.is` returns `Bool`, `Refine.from` returns `Option<T>`, and `Refine.validate` requires a typed predicate to return `T` or propagate its failure. |
| A predicate encounters a defect | Ordinary defect semantics apply. Rejection requires `false` or `Result.Err`. |
| Arithmetic produces a new value | Prove the guarantee for successful results. Reject certain overflow. Possible overflow retains the existing defect. |

### What this enables

```tero
// Valid under this proposal
type NonEmpty<T> = Array<T> where (items) => Array.length(items) > 0i;

fn first<T>(items: NonEmpty<T>) -> T {
  return Array.at(items, 0i);
}
```

`Array.at` requires both bounds for the actual array. `NonEmpty<T>` proves that index zero exists. With only `Array<T>`, even that constant index is insufficient. `Array.get` remains available when the caller needs an optional result.

### Design and examples

- [Type system and inference](architecture.md): predicate syntax, evidence, arithmetic, function boundaries, dependent records, variance and pattern coverage.
- [Validation and decoding](validation.md): the three validators, checked construction, recursive validation, JSON and typed failures.
- [Library and testing](library.md): array bounds, higher-order contracts, property generation and shrinking.

## Proof requirements

The [mandatory proof system](architecture.md#mandatory-proof-system) determines which programs compile. Every implementation must accept the same proofs. If the rules cannot establish a requirement, the caller must supply evidence or validate explicitly. Stronger reasoning may improve generated code, but cannot change acceptance.

## Questions still open

| Area | Remaining work |
|---|---|
| Reference rules | Specify the exact inference steps and stopping rules for the agreed proof system, including arithmetic overflow, equality and predicate evaluation. |
| Diagnostics | Specify how JSON mismatch diagnostics display anonymous refinements. Keep diagnostic text separate from programmatic failure identity. |
| Property tests | Specify a deterministic attempt budget and replay behaviour when valid candidates are rare. |

## Delivery and verification

**Breaking change:** `NonZero<T>` becomes a prelude refinement. Remove `NonZero.from`, `NonZero.value` and the special literal rules outright. There is no migration path.

1. Resolve the open semantics, then revise the Reference in its own commit before implementation. Cover chapters 3–10, 12, 15 and 17–19, grammar, diagnostics, glossary and status index. The proposed rule IDs here are not yet Reference rules.
2. Check accepted and rejected programs in pairs. Cover missing evidence, unrelated brands, guard fallthrough, identical predicates with different arguments, dependent calls and transitive spread updates [types.refinement.proof].
3. Check arithmetic facts against concrete results on small domains and at numeric boundaries. Distinguish certain overflow, possible overflow and a successful out-of-range result [expressions.arithmetic.proven_overflow] [memory.defect.overflow] [types.refinement.proof]. Run the existing division cases through ordinary inference [expressions.arithmetic.divisor].
4. Compare native and Wasm validators with the predicates themselves. Cover success, rejection, single evaluation, dependent limits and target inference [prelude.refine.from] [prelude.refine.is] [prelude.refine.validate] (proposed) [types.generic.explicit].
5. Migrate the configuration spike. Preserve its text rules and diagnostics. Verify that an unchecked `Int` no longer fits its port field and that a validated port needs no duplicate range check [types.refinement.proof].

## Decision record

**15 December 2026.** Accepted to carry proven constraints across calls and data structures while keeping nominal identity separate. The Reference will specify the remaining proof and diagnostic rules before implementation.

**15 December 2026.** Proposed for review after resolving redundant validation. The following decisions replace the initial constrained-brand draft and record the design direction.

| Decision | Reason |
|---|---|
| Refine existing types with explicit lambda predicates. Allow named, inline, generic and dependent forms. | Guarantees compose independently of nominal identity. |
| Recognize `where` only after a type and bind it to the immediately preceding type. | Existing identifiers remain valid. Placement distinguishes element, container and function result guarantees. |
| Require the same proofs in every implementation. | Solver choice, optimization settings and time limits must not change which programs compile. |
| Track predicate identity, relational facts, disjoint branches and generic arguments. Reject proven contradictions and circular proofs. | Keep evidence precise without requiring evaluation of arbitrary recursive code. |
| Publish contracts across modules and keep ordinary function bodies private to inference. | A caller can rely on the stated predicate without depending on incidental implementation facts. |
| Preserve underlying operations, check branded results and use refinement evidence for division. | Operations cannot create values outside their promised domain. |
| Recheck dependent fields on updates. Weaken immutable data in output positions and reverse the rule for function inputs. | Existing consumers keep their guarantees. Proofs need no hidden references. |
| Support recursive validation, checked constructors and automatic checks during decoding. | Raw inputs can be checked without exposing partial values. |
| Accept `Bool` or `Result<Unit, E>` predicates. Use `catch` to capture typed failures. | One field can report several distinct reasons without a new failure syntax or a failing lambda. |
| Require typed predicates for outstanding checks in `Refine.validate`. | A Boolean rejection supplies no failure value, but an already proven field cannot reject the input. |
| Reject `Refine.validate` when no checks remain. | The value already satisfies the contract and the call cannot fail. |
| Handle `Refine.validate` like any other failing call. | Preserve the original failure value through `try` or `catch`. Applications choose whether to include field locations. |
| Use refinements for matching, array access, standard library contracts, pure callbacks and property tests. | Library and user code can rely on the same evidence rules. |
