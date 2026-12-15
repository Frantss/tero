# Project mapping architecture

[0002 · Project-aware extensions](README.md) · [Delivery and review](implementation.md)

## Ownership and data flow

```mermaid
flowchart TD
  P[Explicit project selection] --> A[External analyzer]
  S[Source files and environment revision] --> A
  A --> B[Versioned analysis bundle]
  P --> V[Validate ownership and freshness]
  S --> V
  B --> V
  V --> M[Compiler-owned adapter]
  M --> D[Named declarations]
  M --> E[Fixed execution or decoding plan]
  D --> C[Normal Tero checks]
  E --> C
  C --> L[Existing lowering and backend]
  L --> H[Application and its installed handlers]
```

The build coordinator runs an explicitly configured provider outside the compiler. A provider can use a database or other project tooling. It gets no right to install a runtime handler. The compiler reads a complete project, including the provider’s answers, and makes no provider calls. At runtime the application uses its own handlers. The analyzer and its credentials are unnecessary.

Three responsibilities must stay separate:

1. **Selection** belongs to the project. It determines which inputs participate and which module receives the declarations.
2. **Analysis** belongs to a versioned domain tool. It reports facts and diagnostics about one revision.
3. **Meaning in Tero** belongs to a supported adapter. It determines the allowed types, operations, effects, failure routes and runtime representation.

## Minimum contract to test

This table describes information, not a new configuration syntax or stable wire format.

| Record | Required information | Rejection case |
|---|---|---|
| Project selection | Existing owner module, explicit input paths, contribution names, adapter ID, version and allowed dependencies | Missing owner, duplicate ownership, path outside declared inputs or disallowed dependency |
| Input revision | Digests of original bytes, external revision and resolution context, provider build and options | Answer for an earlier edit or incompatible environment |
| Domain answer | Versioned facts, diagnostics and source locations tied to the selected inputs | Unknown version, unsupported type, contradictory shape or invalid source span |
| Checked contribution | Nominal declarations, complete signatures, source origins and a supported plan for each callable | Unresolved name, collision, forbidden construction, unhandled failure or missing implementation |
| Build identity | Interface digest, executable plan digest, adapter and codec versions | Types and execution from different revisions |

The project supplies the expected identities independently of the answer. Echoing a provider’s own hash is not a freshness check. A digest identifies bytes, not the correctness of a provider’s claims. Validate representations at runtime and compare against the actual domain in integration tests.

A mapping is additive. Only the project can assign its owner and public names. No overriding, deleting, shadowing or patching existing declarations. The first profile accepts plain records, supported value types and fixed call plans. It cannot construct someone else’s opaque values, declare arbitrary handlers, inject entry points, inspect the caller’s locals or invent compiler intrinsics. Keep the admitted shapes small enough to validate exhaustively.

## How a contribution enters the compiler

1. Read the ordinary project and module graph. A mapped folder must already be a module. Resolve project selection without consulting generated names.
2. Match each answer with its selected inputs. Bound input size, nesting, declarations and diagnostic counts. Reject duplicates, unsupported versions and incomplete revisions before publishing names.
3. Resolve adapter dependencies as imports of the owner. Check `uses`, layers, visibility and cycles, including edges introduced only by a generated signature. A consumer’s imports never grant these rights to the owner.
4. Collect contributed names alongside handwritten names before resolving references. Report both origins for a collision. Use ordinary declaration identities scoped to the module. The declaration name identifies the type; a digest determines when to recheck it. Never unify records just because their fields match.
5. Materialize signatures and checked operation bodies together. Each callable must have a defined implementation. No unchecked external stub may assert a result type. Check the bodies, calls, effects and failures before lowering. Preserve origin information through specialization.
6. Publish declarations, executable plans, diagnostics and navigation as one revision. A late answer cannot replace a newer one. Removing an input also removes its names and plan.

The cheapest prototype supplies ordinary source to a temporary `VirtualProject`. In the compiler worktree, `tero_driver` and `tero_web` already accept virtual projects. Compare a source adapter with direct declaration construction before modifying `tero_project`, `tero_resolve` or `tero_check`. Both approaches need a source map. The temporary source approach is an experiment, not permission to accept arbitrary provider-supplied code.

## Rebuild behaviour

| Change | Required action |
|---|---|
| Input text or external environment changed | Obtain analysis for the new identity. Start conservatively with all affected domain inputs. |
| Public shape changed | Recheck dependent callers and rebuild the plan. |
| Public shape unchanged but operation changed | Replace the plan and relink affected output, including inlined consumers. Reuse type checks only if their dependencies are unchanged. |
| Adapter or codec changed | Remap and revalidate types and plans, even if domain analysis is reusable. |
| Input removed or renamed | Retire old declarations. Report broken imports against the removed origin where available. |
| External service unavailable | Accept a matching pinned revision for an offline build. Never claim it describes the current live service. |
| Out-of-order response or partial failure | Discard outdated answers. Never mix revisions in an executable. An editor may show old results only as stale. |

A **fresh** answer was checked against the selected environment revision. A **pinned** answer corresponds to an explicit snapshot. An **unverified** answer can support a labelled editor preview only. CI must specify whether it verifies an immutable snapshot or a freshly provisioned environment. A browser receives the same inputs as the command-line compiler; it does not inherit a developer’s credentials.

## Diagnostics and review

Report a domain error against the original input. Report an ordinary type error at the Tero use, with a link to the contributing declaration. Report a malformed descriptor against the selected provider. Keep the original byte offsets or a validated conversion and distinguish a whole-file origin from an exact token span. Never invent a source position.

A review should show additions and removals, before/after signatures, changes in operations and their input origins. Expose the same information to editor and agent clients. For [runtime observation](../0001-runtime-observability/README.md), an operation can carry a stable source site without recording arguments.

## Reference impact

| Rules | Implication |
|---|---|
| `[modules.module.folder]`, `[modules.file.not_in_path]`, `[modules.module.shared]`, `[modules.import.by_name]` | The owner is an existing module. New rules must specify how contributed declarations enter it. |
| `[modules.project.type]`, `[modules.mod.type]`, `[modules.project.packages]` | Current build records do not define provider selection. Test explicit invocation first. Decide configuration in the Reference before modifying either record. |
| `[modules.uses.import]`, `[modules.layer.downward]`, `[modules.cycle.none]` | No mapping bypasses import constraints. |
| `[types.nominal]`, `[types.infer.body]`, `[types.opaque.build]` | Preserve nominal identity, full signatures and construction rights. |
| `[capabilities.needs.complete]`, `[failures.try.marked]` | Expose effects and failures through the ordinary call contract. |
| `[bindings.constant.value]`, `[bindings.constant.compile_time]` | No new compile-time evaluation of application code. |

This proposal grants no exceptions to Draft, Open or Provisional rules. Reference work should define ownership, collision handling, invalid inputs and declaration equivalence. Transport, cache layout and tool invocation belong in tooling contracts.
