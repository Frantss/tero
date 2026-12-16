# Refactor plan and dependencies on other proposals

[0012 · Incremental compiler checks and validation](README.md) · [Two architectures](architecture.md) · Draft

## Which changes belong together?

The most useful shared change is to separate **what a declaration means**, **where it came from** and **how it executes**. One declaration can keep its type while its implementation changes. Another can keep its implementation while a moved source range changes every diagnostic. Treating the entire declaration as one cache entry makes both edits unnecessarily expensive.

The table describes integration points, not approval of the linked designs. Only 0011 is accepted among these proposals. Its proposed rules still require Reference changes before implementation.

| Proposal | Boundary to establish in the refactor | Edit that exercises it |
|---|---|---|
| [0001 · Runtime observability](../0001-runtime-observability/README.md) | Carry declaration and site origins through specialization. Keep instrumentation options in emission inputs and runtime identities local to a run. | Enable observation. Regenerate hooks and metadata without redoing type inference. |
| [0002 · Project-aware extensions](../0002-checked-literals/architecture.md) | Read the ordinary module graph first. Validate supplied contributions, then collect their names alongside source names before resolving uses. Publish origin, contract, implementation and diagnostics together. | Remove a mapped input. Its declarations and plans disappear together. A late reply cannot restore them. |
| [0003 · Typed SQL](../0003-typed-sql/architecture.md) | Fingerprint the mapped Tero interface separately from the executable plan and codec inputs. | Change `ORDER BY` without changing the row type. Replace the plan. Change column nullability instead and recheck callers of the affected projection. |
| [0004 · Declarative components](../0004-declarative-components/README.md) | Use the same contribution boundary for template slots, event types, layout and source origins. | Change static text, then change an event type. Only the second edit needs a consumer type check if the other facts stay equal. |
| [0009 · Self-hosting](../0009-self-hosting/README.md) | Keep explicit snapshot inputs, typed table indices and deterministic results. Each compiler implementation can own its cache format. | Compare clean and incremental verdicts for identical snapshots at each supported bootstrap stage. Do not require the Tero compiler to read Rust cache entries. |
| [0010 · Playground analysis](../0010-playground-analysis/README.md) | Let the worker retain a session. `analyze` and `compile` share the front end. The client still owns revision ordering. | Check a draft, then run the same snapshot. Reuse checked bodies. After an error return current diagnostics without old type hints. |
| [0011 · Refinement types](../0011-refinement-types/architecture.md) | Keep proof dependencies separate from ordinary signatures. Record the predicate, permitted helper facts, substitutions, immutable captures and assumptions in scope. | Tighten a private helper. Recheck dependent proofs even in modules that cannot name that helper. A missing proof cannot be replaced with an old successful verdict. |

Use [0005 · Web API](../0005-web-api/README.md), [0006 · Tracker](../0006-web-servers/README.md), [0007 · CLI builder](../0007-cli-builder/README.md) and [0008 · Configuration manager](../0008-configuration-manager/README.md) as workloads as they become runnable. They exercise shared types, handlers, generics and configuration without needing compiler-specific hooks.

### One revision, several independently reusable answers

Take the SQL case. The host supplies a complete revision with the selected SQL, schema identity, analyzer result and adapter settings. The compiler never contacts the database. Validate the new contribution before comparing it with the old one. A matching public shape cannot rescue an invalid plan.

| Result of validation | Caller checks | Executable |
|---|---|---|
| Identical types, different ordering | Reuse if all other reads still match | Replace the plan and any code that embedded it |
| `String` becomes `Option<String>` | Recheck consumers of that field and propagate changed answers | Build only if the new callers pass |
| Incomplete contribution or missing required input | Report the current error | Publish no executable for this revision |

The scheduler can reuse individual answers internally. Consumers always see one coherent revision. This is also why a single hash of the project, module or exported signatures is insufficient.

## Migration order

### 1. Establish a clean comparison path

Keep `compile_rooted` available while developing a session alongside it. Record the clean driver's phase, ordered diagnostics, normalized Core and emitted behaviour for each edit. First compare the refactored clean path to the original. Then compare incremental requests with a separate clean process that cannot read their cache. Disabling the cache alone cannot detect an error introduced in shared refactored code.

Extend the [checker work counters](../../compiler/crates/tero_check/src/work.rs) for the experiment. Record visits, actual computations, reuse, elapsed time and retained bytes separately. Add a concise reason for each miss, for example `describe → variants(RefundFailure) → added variant`. Keep this trace internal.

### 2. Extract a reusable body without a scheduler

Start in `tero_check` and `tero_types`. Collect headers once. Move the inference results for one ordinary function into a local record. Let matching, capability and failure checks read those results and attach their own outputs. Return diagnostics with the record. Reassemble the current tables for existing consumers. Retain the original full pass for constructs that cannot yet be isolated. Count that fallback explicitly.

Start with the four-function refunds program. Extend to closures, generic calls, handlers and machines before treating the record as complete. Verify that reassembling bodies in a different order does not change diagnostics or semantic output.

### 3. Compare both schedulers on the same slice

Use the same records and clean baseline. Implement an explicit planner and a tracked-read evaluator for the same small set of facts: body syntax, name lookup, signature, variant set and constant value. Keep the project graph and whole-program checks fresh in both experiments.

Replay a local arithmetic change, an added variant, an import rename, a changed constant and an equal-value dependency switch followed by a change to the new dependency. Repeat with a growing number of unrelated modules and a heavily shared type. Use existing language constructs for the comparison. Future proposals can supply additional fixtures when ready.

Reject a design that produces a stale answer. Among correct implementations compare warm and cold latency, validation reads, memory, and how many places must change to add a new fact. Record the choice here before expanding the scheduler. Remove the other prototype.

### 4. Move consumers to the selected session

Use the session in `tero_driver`, then `tero_web`. Keep one snapshot alive through analysis and building. Retain no editor revision numbers in semantic keys. Confirm that a syntax error, cancellation or a switch of project cannot expose previous diagnostics, types or artifacts as current.

Move global obligations and reachability behind explicit operations. Recompute them in full until profiling justifies splitting them. Preserve the distinction between checking all required source and lowering only reachable instances.

### 5. Take reuse through the backend

In `tero_lower`, separate instance discovery, suspension solving, local lowering and assembly. In `tero_core`, bind validation to immutable Core. In `tero_wasm`, preserve the existing discovery and emission passes until symbolic fragments can report all their required imports, data, sites and table entries. Replay those requirements on a cache hit. Otherwise discovery can omit an import used only by a reused function.

Measure a change that adds a callback suspension and its reversal. Insert a function that shifts indices. Compare reachable instance keys, validation results and program behaviour with a clean build. A correct front-end hit does not excuse stale generated code.

### 6. Persist the parts that pay for themselves

Write a versioned manifest pointing to immutable records keyed by content. Store dependency keys and answer digests alongside each payload. Write records first and publish the manifest last. A reader sees the old complete revision or the new complete revision. A missing record triggers recomputation. Eviction may discard any reusable result.

Start with checked bodies. Add parsed files or symbolic backend fragments only when loading, verifying and translating them costs less than computing them again. Compare a restarted process with a warm session and a clean compile. Keep browser persistence optional and outside the core compiler.

## Completion criteria

- The refunds arithmetic edit checks one body, not all four. The emitted program prints `refunded 0` first. Undo restores `refunded 80`.
- Invalid edits return the same phase, rule IDs, ranges and diagnostic order as the clean compiler. The next valid edit recovers without restarting.
- Adding unrelated modules does not increase the count of bodies rechecked for the local edit. Report any remaining growth in lookup, global analysis, assembly and emission time.
- A shared contract change reaches all affected consumers. A change of implementation with equal semantic answers stops at the correct boundary.
- Cold overhead, peak memory and disk cost are reported alongside the warm speedup. Set budgets after the baseline is measured.
