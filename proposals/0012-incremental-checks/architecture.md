# Two ways to restructure the compiler

[0012 · Incremental compiler checks and validation](README.md) · Draft

1. **Explicit build graph.** The driver schedules work. Each pass declares what it reads and publishes named results. When an input changes, the driver pushes work to consumers of changed results.
2. **Demand-driven queries.** The driver requests an answer. The compiler records which other answers it reads while computing it. On the next request it follows those reads to decide what it can reuse.

**Recommendation: prototype approach 2 for semantic analysis.** Tero already has dependencies that do not follow imports or calls. A proof can depend on a private helper. A query plan can change without changing a type. Tracking reads where they happen gives each new checker rule one place to express that dependency. Keep explicit algorithms for recursion, whole-program analysis and final assembly inside the relevant queries.

Both designs can stop at a single function. The choice is who maintains the dependency graph, not whether to cache files or functions.

## Shared refactor: give each result an owner

Today [the driver](../../compiler/crates/tero_driver/src/lib.rs) owns the order of passes and [the checker](../../compiler/crates/tero_check/src/lib.rs) gives successive passes mutable access to one [TypedProgram](../../compiler/crates/tero_types/src/lib.rs). A result can depend on anything a previous pass wrote. Adding a cache around `check` leaves every source edit as a cache miss.

Split the data before replacing the driver. The following names describe proposed internal records.

| Record | Owns | Does not need |
|---|---|---|
| `Snapshot` | Logical files, manifest, library and supplied external inputs, with their contents | A live filesystem, editor or analyzer |
| `ModuleIndex` | Declarations, imports, visibility, duplicates and origin of each name | Function bodies |
| `Header` | Type parameters, signature, `needs`, `fails` and declared contracts | Local expression types |
| `CheckedBody` | Local types, calls, fields, catches, match plans, nested functions, diagnostics and direct obligations | The final set of reachable instances |
| `ProgramFacts` | Propagated obligations, concrete uses and reachability for the chosen roots | Backend indices |
| `InstanceBody` | Symbolic Core for one specialization, its references and suspension requirements | Final table positions and memory addresses |
| `ValidatedProgram` | An immutable assembled Core program accepted by the current validator | Permission to mutate that program |

Separate declared facts from inferred facts. A header that requires inference depends on the producing computation. It cannot be published as complete just because the spelling of a declaration stayed the same. Keep local inference variables inside a body. Publish resolved types and explicit outstanding obligations. Split results at the boundaries where consumers need different answers: a caller reads a signature, coverage reads a variant set, and lowering reads the checked implementation.

### Stable identity without changing every table

Keep dense IDs inside a request. Across requests, identify a declaration by package, module, namespace, enclosing declaration, kind and name. Give its expressions and binders local slots. Match a local slot only inside an unchanged structural body. Rebuild the owner when a change makes the mapping ambiguous. Diagnose duplicate declarations before treating a name as unique.

For the first implementation, store each body's local tables with a list of referenced declarations and structural types. On reuse, intern those types into the current `TypeTable`, translate references and rebuild the existing `TypedProgram` views for downstream passes. Represent recursive nominal types by their declaration keys rather than expanding their fields forever. Measure the cost of rebuilding these views. Replace the busiest ones with direct reads of body records.

Keep a separate map from local slots to current source ranges. Compare structural syntax only after lexing and parsing. Token boundaries, literal spelling where meaningful and syntax errors still matter. Refresh source maps, diagnostic labels and emitted failure sites independently. A revision number orders requests. Putting it in every cache key would invalidate everything on every keystroke.

## 1. Explicit build graph

The driver maintains a work queue and a reverse index from each published fact to the jobs that consume it. Each job has a planner that declares its inputs before execution. Jobs can be ordinary functions over immutable records.

For the refunds example, the planner produces these dependencies, among others:

| Job | Reads | Publishes |
|---|---|---|
| Check `refund_twice` | Local syntax and bindings, `refund` signature, arithmetic rules | Checked body, direct obligations, diagnostics |
| Check `describe` | Local syntax and bindings, `refund_twice` signature, `RefundFailure` variants | Checked body, coverage result, diagnostics |
| Lower `refund_twice` | Checked body, concrete types and call conventions | Symbolic instance body |
| Assemble | Reachable instance bodies, layouts and current source sites | Core program |

On an edit:

1. Parse changed files and diff the set of declarations, their headers, bodies and location maps. Publish deletions as changed answers. Schedule consumers using the old reverse index before removing edges.
2. Plan affected jobs again. Resolve inputs in dependency order. If the planner cannot predict a dependency, include a conservative input such as the entire visible namespace or the relevant group of predicate definitions.
3. Run each dirty job once its inputs are current. Compare each published output separately. Replace its input edges even when the output compares equal. Queue consumers only for outputs that changed.
4. For mutually dependent jobs, solve the group together. Publish its results only when complete. Gather diagnostics in clean pass and source order, independent of queue order.

Changing `+` to `-` queues the body job and then its lowering job. The signature stays equal. No edge queues `describe`. A new failure variant changes a separate output consumed by coverage. The final assembly sees the new body in either successful build.

**Where this works well.** The queue is easy to inspect, parallelize by ready job and reproduce in a self-hosted compiler. Existing passes can move over one at a time. The first version can rebuild all module indexes and use one job per declaration.

**What becomes expensive.** A planner may have to repeat part of inference to know which field, handler or predicate a body will use. A conservative plan does extra work. A missing edge silently returns stale results. Restrict job access to declared inputs and report any attempted undeclared read during development. If planners start discovering most dependencies during execution, the design is converging on approach 2.

## 2. Demand-driven queries

Expose a small set of typed operations on a session. Each operation has a stable key and returns immutable data. A query can read snapshot inputs and invoke other queries. It cannot read an untracked global table. Ordinary operations on local values stay ordinary functions.

| Request | What it asks for |
|---|---|
| `check_project(mode, roots)` | Current project diagnostics, every required declaration check and global obligations, including unreachable source that a clean check would reject |
| `analyze(mode, roots)` | The same front-end verdict plus source-indexed type information, without lowering |
| `build(mode, roots, target)` | A successful check, reachable instances, validated Core and target output |

Inside a body check, operations such as `lookup(scope, name, kind)`, `signature(def)`, `variants(type)`, `constant_value(def)` and `predicate_facts(def)` record dependencies as they return. A lookup that finds nothing is an answer too. A later declaration can change it. Keep a body's entire inference walk in one query at first. One query per expression would add bookkeeping without demonstrating useful reuse.

### A memo entry and its update algorithm

Store the query kind and key, result, ordered list of direct reads, the answer fingerprint observed at each read, the last revision verified and the revision in which the answer last changed. A fingerprint is a digest of the relevant value in a deterministic representation, independent of hash-map iteration order and transient IDs. Compare values directly where cheaper. Keep source positions out of semantic answers only when they can be reconstructed separately.

For a request at revision `r`:

1. If the entry is already verified for `r`, return it. If no entry exists, compute it.
2. Otherwise verify its previous reads in order. Stop at the first changed answer. Later reads may belong to a branch that no longer exists. A removed key invalidates the read.
3. If all answers match, mark the entry verified for `r` and reuse it. No checker code for that body runs.
4. Otherwise execute the query with an empty read list. Record direct reads, including the conditions that decide which branch to follow. Publish the new result and new list together. If the answer compares equal, preserve its last-change revision.
5. Discard incomplete entries on cancellation. Collect diagnostics as returned data, never as an append-only side effect of a cache miss. Preserve the clean driver's stopping phase and order when combining results.

A session revision has meaning only inside that session. After restart, validate stored reads against current input digests before assigning local revisions. Do not accept a persisted revision counter as proof.

### Trace: the same edit under both designs

| Event | Explicit graph | Queries |
|---|---|---|
| `+` becomes `-` | Push the changed syntax to the `refund_twice` job. | `check_project` requests the body. Its syntax read differs, so it runs. |
| `describe` still sees the same signature | No change is sent along that edge. | Its recorded signature read verifies. Reuse the body without running inference. |
| Lowering needs the new arithmetic | The changed body queues the instance job. | The instance query reads a different checked body. |
| A helper switches from reading `A` to `B`, both worth `5i` | Replan and replace the old edge. Do not notify consumers of the unchanged value. | Recompute and record `B`. Preserve the value's last-change revision. |
| `B` later becomes `6i` | The new reverse edge schedules the helper. | Validation now follows `B` and detects the change. |

**Where this works well.** A new proof rule adds a tracked read where it needs evidence. The Playground and full compiler can request different outputs from one session. Unrequested backend work never starts.

**What becomes expensive.** Walking old reads can still touch most of a project. Count verified entries separately from recomputed bodies. Keep reads at declaration granularity, deduplicate repeated reads and measure memory per body. A query engine also needs explicit cycle handling and an explanation of misses. Start with a single-threaded evaluator and typed tables. A Rust-specific framework is optional. The design must be expressible with the indexed tables in proposal 0009.

## Hard boundaries in either design

### Cycles and facts that can disappear

An illegal import cycle remains a diagnostic [modules.cycle.none]. Ordinary recursive functions can refer to each other's declared signatures without checking the other body. For genuinely recursive inference or propagation, group mutually dependent declarations and run the existing solver inside one job or query. A recursive request for an unfinished answer is never evidence of success.

The [whole-program checker](../../compiler/crates/tero_check/src/whole_program.rs) propagates obligations before computing reachability. Keep this pass fresh initially. Later, take direct obligations and call edges from each body, group cycles and propagate changes through consumers. Removing a call can remove an obligation. Recompute affected groups from their direct facts rather than adding to a previous solution. If a removed edge splits a cycle, rebuild the grouping first.

### Lowering can revisit the entire program

[lower_program](../../compiler/crates/tero_lower/src/program.rs) repeats `lower_once` until its sets of closure nodes and signatures stop growing. Caching the last function under its source name would miss callback suspension changes.

First separate local lowering from the discovery of suspension facts. Retain the existing loop as the comparison implementation. Record which closure and signature facts each provisional instance consulted, including negative answers. When a fact appears, revisit only instances that read a different answer. Index an instance by declaration, canonical type arguments and callback suspension bits. Include the role of the entry point where it affects output. Recompute affected facts from scratch across edits that can remove suspension. Fall back to the full loop until the new solver agrees on instance sets, suspension, tail groups and generated code.

### Validation and Wasm emission

Make successful validation produce an immutable handle. Only the validator constructs it. Lowering can hand it to emission without validating the identical value twice. Any transformation creates an unvalidated program. Keep an entry point that validates independently supplied Core. Never deserialize a trusted handle. If validation remains costly, separate function-local invariants from cross-function checks and include all read signatures, ownership modes and layouts in the local verdict.

The [Wasm emitter](../../compiler/crates/tero_wasm/src/program.rs) assigns function entries, literal storage, tables and source sites for a whole module. Reusing encoded bytes with old indices can call the wrong function. Cache symbolic instruction fragments with references to functions, types, data and sites. Assign final indices deterministically, then encode references and rebuild section lengths. Measure that cost before adding binary relocation. Reuse a fully encoded module only when all of its inputs match.

## Choosing between them

| Question | Explicit graph | Demand-driven queries |
|---|---|---|
| Who records a new dependency? | The job planner | The operation that reads it |
| Where does unnecessary work arise? | Conservative plans and eager scheduling | Validating long chains of old reads |
| What is easiest to inspect? | The queue and changed outputs | The chain of reads behind a verdict |
| What makes migration hard? | Describing inputs before the checker knows them | Removing untracked reads from shared tables |
| When would we pick it? | Most inputs are predictable and memory costs dominate | Fine-grained, conditional dependencies materially reduce repeated work |

Use the same immutable records and edit sequence for both experiments. Compare the number of body checks, validation reads, wall time, peak memory and complexity of expressing a new dependency. Prefer the explicit graph if it matches the query prototype on conditional edits at lower cost. Do not ship two schedulers.
