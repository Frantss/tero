# 0002 · Project-aware extensions

**Status: Proposed** · 14 December 2026

[Proposal index](../README.md) · [Architecture](architecture.md) · [Delivery and review](implementation.md) · [First application: typed SQL](../0003-typed-sql/README.md)

## Decision requested

Allow a project to contribute typed declarations to an existing Tero module from explicitly selected external inputs. An external tool analyzes those inputs. A compiler-owned adapter checks the result and constructs ordinary Tero declarations.

**The package knows the domain. The project supplies the changing facts. Tero checks what the program can do.**

Approve the boundary and the experiment. The first adapter, its host capabilities and any changes to the Reference need their own decisions. Wait for a second domain before defining a public adapter API.

## Why a fixed package cannot do this

A SQL package can understand a dialect. It cannot know whether this week’s version of an application requires an email address. A query’s result depends on both its projection and the schema it runs against. Changing either can invalidate a caller even when the application’s Tero files are unchanged.

In the [SQL experiment](../0003-typed-sql/experiment.md), changing one column from required to nullable changed the inferred field from `String` to `Option<String>`. The current Tero checker rejected a caller that still expected `String`. Dropping the primary key changed the result from an optional row to an array. Neither edit required changing the analyzer or the query.

The same distinction applies to a GraphQL operation against a changing schema. A route pattern that simply constructs a fixed `Route` value has a different problem. A library or a checked literal may be sufficient there.

## What the programmer sees

An existing `store` module has a query named `find_invoice`. The programmer imports `find_invoice` from `store`, calls it with `try`, and sees its full signature and origin in the editor. If the query needs `Sql`, callers account for `Sql` exactly as they do for any handwritten function.

| Question | Answer available to a reviewer |
|---|---|
| Where did this name come from? | Go to the contributing project input. Inspect its owner module, analyzer and revision. |
| What does it accept and return? | Show the complete Tero declaration and named boundary types. |
| What does it execute? | Show its fixed adapter operation, argument mapping, `needs` and `fails`. |
| Why did this caller break? | Link the type mismatch to the changed declaration and input, with the last verified revision. |
| Can I build offline? | Yes, with matching pinned answers. A changed input requires a new answer. |

A project review must expose changes to executable behaviour as well as signatures. A sort order can change without a type changing.

## Scope of the decision

- Keep Tero’s grammar, folder imports, nominal types, capability requirements and failure checking. A contributed declaration gets the same checks as a handwritten declaration.
- Project configuration selects the input, provider, target module and supported adapter. Installing a package alone cannot introduce names or run a tool.
- The compiler accepts bounded data. An adapter may construct plain data types and fixed, fully typed operations. The provider cannot send arbitrary Tero bodies, compiler instructions or callbacks.
- Separate analysis from compilation. An editor can coordinate both. A compiler given the same complete inputs must not depend on a live service or an installed analyzer.
- A failed, missing or stale answer cannot silently leave an old successful build in place.

Inline SQL, JSX component invocation, user-defined grammar, macros, arbitrary plugin execution, a registry and a new package format are outside this decision. The [literal comparison](literal-alternatives.md) and [grammar study](declarative.md) remain design history.

## Alternatives

| Approach | When to choose it |
|---|---|
| Ordinary library | A fixed type and explicit constructors express the domain. Prefer this when it catches the same mistakes. |
| External source generation | Generated Tero is easily reviewed and regeneration is reliable. This is the baseline the proposal must beat. |
| Project-aware mapping | The interface changes with external inputs and direct diagnostics, source navigation or automatic invalidation justify compiler integration. |
| Executable compiler plugin | More flexible, but the compiler would have to load third-party code to understand a project. Reject for this proposal. |

**Stopping rule:** if an ordinary external generator provides equivalent checks, navigation and reproducibility at lower cost, ship that tool. The prototype’s success at producing a type error does not by itself justify a new language feature.

## Decision history

- **14 December 2026 · Proposed.** The first draft explored inline SQL and markup. The fixed grammar required a package change for each application schema change. Move the general proposal to project-derived declarations and evaluate SQL separately in [0003](../0003-typed-sql/README.md).
