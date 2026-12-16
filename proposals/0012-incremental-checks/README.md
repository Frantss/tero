# 0012 · Incremental compiler checks and validation

**Status: Draft** · 15 December 2026

[Proposal index](../README.md) · [Compiler driver](../../compiler/crates/tero_driver/src/lib.rs) · [Reference](../../spec/README.md)

## Decision requested

Let the compiler reuse its own analysis and validation across edits. Check a changed function again, then recheck callers only when a fact they depend on changes. Carry the same principle through lowering and code generation.

Start with a compiler session that keeps results in memory between requests. Add a local disk cache for separate invocations once we can show that incremental and clean builds agree. This is a compiler implementation change. It requires no new Tero syntax or language rules.

## Two implementation approaches

1. **Explicit build graph.** The driver schedules jobs from declared dependencies. Each pass publishes separate results for signatures, checked bodies and generated code. Only changed results trigger downstream jobs.
2. **Demand-driven queries (recommended for the prototype).** Each checker operation records the facts it reads. On the next request, reuse its answer if those facts still agree. This fits dependencies discovered during inference, including the private predicate helpers in proposal 0011.

Both approaches require splitting the shared mutable checker state into independently reusable results. Compare them on the same compiler slice before choosing one.

- [Technical design](architecture.md): data structures, scheduling algorithms, invalidation, recursive dependencies, Core validation and Wasm emission.
- [Refactor plan](implementation.md): how proposals 0001–0011 fit, which compiler boundaries to change first and how to compare the two approaches.

## How far does one line travel?

The [refunds program](../../compiler/programs/refunds/app/main.tero) has four functions in one file. The call chain is `main → describe → refund_twice → refund`. Change one line in `refund_twice`:

```diff
-  return first + second;
+  return first - second;
```

The compiler must check the subtraction and produce new code. The result is still `Int` and the function still fails with `RefundFailure`. Nothing that `describe` needs to type-check has changed. Rechecking the file would repeat work on all four functions.

| Edit from the original program | Work the compiler needs to do |
|---|---|
| Replace `+` with `-` | Recheck and lower `refund_twice`. Reuse the other three checked bodies. Rebuild any code that embedded the old body. |
| Remove `try` from the first call to `refund` | Report [failures.try.marked] at the call. Stop before lowering. Never return the last successful build. |
| Add a variant to `RefundFailure` | Recheck coverage in `describe` even though its text and the name of the failure type are unchanged. Report [matching.coverage.complete]. |
| Insert a blank line above the functions | Refresh source locations. Reuse semantic results if every location can be mapped to the new source. |

The target is **one body rechecked for the arithmetic edit**. A change to a widely used type can legitimately reach most of the project.

## Where the compiler repeats work

Each call to [compile_rooted](../../compiler/crates/tero_driver/src/lib.rs) builds a source map, lexes and parses every included file, builds the project graph, resolves names and checks the program. `Stop::AfterCheck` avoids lowering but saves no results for the next call.

The [checker](../../compiler/crates/tero_check/src/lib.rs) writes into one mutable `TypedProgram`. Its [whole-program pass](../../compiler/crates/tero_check/src/whole_program.rs) propagates obligations, checks uses and computes reachable instances. A cache of “this function passed” would lose the data those steps need.

Both [lowering](../../compiler/crates/tero_lower/src/program.rs) and [Wasm emission](../../compiler/crates/tero_wasm/src/program.rs) call [Core validation](../../compiler/crates/tero_core/src/validate.rs). This gives us a smaller first experiment: measure how often both validate the exact same program. If the program stays immutable, pass evidence of successful validation with it. An independently supplied or transformed program still needs validation.

## What a session remembers

Keep the clean driver available. Give the session the same snapshot, mode, roots and stopping point. A later build can continue from an earlier check of the same inputs. A check alone provides no evidence that lowering or validation succeeded.

| Unit | Reusable result | Inputs that matter |
|---|---|---|
| File | Tokens, syntax and local ranges | Source bytes, file kind and lexical context |
| Module | Names, visibility and lookup answers | File membership, declarations, imports and project configuration |
| Declaration | Types, resolved calls, match decisions, obligations, uses and diagnostics | Body and the semantic facts read while checking it |
| Concrete function instance | Lowered Core body | Checked body, type arguments, suspension choices, layouts and embedded values |
| Validation | Result for a specific invariant | The exact Core data and surrounding facts the validator inspected |
| Emitted function | Code with references ready to relocate | Lowered body, target, ABI, code generation settings and any incorporated callee code |

Use a file for parsing and a declaration for checking. Files in a module share declarations [modules.module.shared]. Initially rebuild the project graph and resolve names on every changed snapshot. This catches additions, deletions, new collisions and import cycles [modules.cycle.none]. Measure the cost before making those steps incremental.

### When to stop rechecking

1. Compare file membership and content digests, including project files, module files, dependencies and the bundled library. A timestamp cannot prove that the bytes stayed the same.
2. Match declarations by module, namespace, owner, kind and name. Rebuild the enclosing unit when a match is ambiguous. The parser currently shares one `NodeIdGen` across files. Map local identities to the current node, definition, file and type tables instead of persisting their numeric indices.
3. For each checked body, record the questions it asked and the answers it received. For `describe`, these include the return and failure types of `refund_twice` and the variants of `RefundFailure`. Record unsuccessful lookups and candidate sets too.
4. Bring those answers up to date before reusing the body. If an answer changed, recompute the body and replace its dependency list even if the new result equals the old one. Propagate only changed answers. Recompute mutually dependent declarations together.
5. Assemble the current typed program from fresh and reused results. Run global checks and reachability again. A pass that cannot account for all its inputs runs again.

A signature alone is insufficient. A constant can keep its type but change its value [bindings.constant.compile_time]. Reevaluate dependent constants and regenerate code that embeds the value. Under [proposal 0011](../0011-refinement-types/architecture.md), changing a private predicate helper from `n > 0i` to `n > 10i` can invalidate a caller's proof for `5i`. When refinements land, record that proof dependency too.

### Validation and output

First validate the entire newly assembled Core program. Reuse that verdict only for the same immutable program under the same validator. Then measure which checks justify finer reuse. A local ownership check may depend on callee argument modes as well as the caller's instructions. A change to either invalidates that verdict. Keep checks of global tables, cross-function references and reachability global until their complete inputs are known.

Rebind reused bodies to current indices and addresses. A changed layout or inlined body invalidates every emitted fragment that incorporated it. If the backend still writes a single Wasm module, count full emission separately. Faster checking alone does not establish that a build avoids regenerating unrelated code.

### Errors and recovery

Preserve the clean driver's phase boundaries, diagnostic order, rule IDs and source ranges. A lexical error suppresses later diagnostics just as in a clean compile. Reattach related locations and runtime failure sites to current syntax. Recompute if a location cannot be mapped. Keep earlier successful work across a broken edit, but revalidate it before reuse. Publish only complete results for the requested snapshot. An older request cannot replace a newer one.

### Across processes

Persist validated results in a disposable project-local store. Version the format and compiler build. Include mode, roots, library, target, runtime and options wherever they affect a result. Write entries atomically, bound storage and treat missing, incompatible or corrupt entries as misses. Provide a clean bypass. No background service is required.

## Delivery and evidence

| Stage | Demonstration |
|---|---|
| 1. Measure | Time each phase, including repeated Core validation. Record clean work counts for the refunds program and a larger project with independent modules. |
| 2. Reuse checks | Replay the edit table in one session. An unchanged request checks no bodies. The arithmetic edit checks one. Changing the failure type reaches the untouched match. |
| 3. Reuse compiled bodies | Lower only affected instances. Compare the assembled Core and emitted behaviour with a clean build. Measure remaining validation and emission costs before splitting either pass further. |
| 4. Persist | Repeat in separate processes. A restarted compiler reuses work. A damaged or incompatible cache gives the clean answer. |

For every snapshot, compare against an independent clean compile with identical inputs. Compare completed phase, ordered diagnostics and locations, normalized Core, validation verdict and program output. Include break, fix, undo, rename, deletion, an earlier file that shifts IDs, a changed constant and a switch of roots. For the subtraction edit the first output line must change from `refunded 80` to `refunded 0`.

Report elapsed time by phase, files parsed, bodies checked, instances lowered, validation work, functions emitted, peak memory and disk bytes. Include cache reads, validation and writes in the total. Compare cold, unchanged, one-body and widely shared edits before setting a speed target.
