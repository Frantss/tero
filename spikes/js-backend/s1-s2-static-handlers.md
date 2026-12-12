# S1+S2: Static handler resolution and waiting analysis

Prototype: branch `spike/s1-s2-static-handlers`, commit `3906973`. Benchmarks are on `spike/js-perf` (`benchmarks/`).
Recommendation of the spike: **adopt-with-changes**. The verified numbers are in [synthesis.md](synthesis.md); where they differ, the synthesis wins.

## Answer

Resolving handlers statically and then dropping generators removes nearly all of the effect cost on code whose handlers are pure. Effects fell from 28-37x to 2.4-2.7x, Fail from 20-57x to 1.2-2.4x (fail_50 on V8 is 4.4x), and with-entry from 29-80x to 0.8-1.6x. The 1.3x target is not met on effects. The remaining ~2x gap is the Int overflow checks (S6) plus the runtime start-up cost, not the handlers; the hand-edited JS shows the same floor. Code size stays flat on the examples: program bytes -2%, declared generator functions 185 -> 142.

## Measurements (taken with two spikes running at a time)

Same-invocation A/B against tero-baseline (--tero-bin), variants interleaved and rotated per round. Ratio = Tero ms / JS ms. Second table: 25 rounds, 4 warm-up. Full suite: 12 rounds, 3 warm-up. effect_recursion: 15 rounds. The machine was shared with another spike. Median ratios, baseline -> prototype:

| benchmark | engine | baseline | prototype | speedup vs baseline compiler |
|---|---|---|---|---|
| effects | bun | 36.5x | 2.36x | 15.5x |
| effects | node | 28.4x | 2.65x | 10.7x |
| fail_0 | bun | 55.5x | 2.06x | 26.9x |
| fail_0 | node | 57.0x | 1.18x | 48.2x |
| fail_1 | bun | 27.1x | 1.97x | 13.8x |
| fail_1 | node | 56.9x | 1.65x | 34.5x |
| fail_50 | bun | 19.7x | 2.38x | 8.3x |
| fail_50 | node | 35.3x | 4.43x | 8.0x |
| with_entry | bun | 29.3x | 0.79x | 36.9x |
| with_entry | node | 79.9x | 1.62x | 49.4x |
| effect_recursion (new benchmark) | bun | 19.3x | 3.15x | 6.1x |
| effect_recursion (new benchmark) | node | 14.9x | 1.17x | 12.7x |

Controls (fib, tree, loop, interpreter, array_*, decimal_sum) are unchanged, with alt/tero between 0.97x and 1.05x. generator_pipeline, machine_events, map_set and task_fanout compile to byte-identical JS, so they do not change. task_fanout on bun shows alt/tero 0.71x in both runs even though the two files are identical (cmp). I treat that as a runner artifact, not a regression.

Noise: medians repeat within about 3% between the 12-round and 25-round runs. IQR/median is 1-9% for most rows. Bimodal rows: bun fail_1 (tero 22%, js 51%), bun effects alt (39%), bun task_fanout (38% tero, 53% alt).

Hand-edit bound before the compiler work (ms, bun/node): effects 235/317 -> 12.6/28 (JS 5.4/5.7). fail_1 155/287 -> 11.4/11.6 (JS 5.6/6.0). with_entry 315/633 -> 8.6/19.7 (JS 11/8.7). Direct generator calls without S2 gave only 1.7x on bun and 1.0x on node for effects, so most of the win is S2, not S1.

Size: bytes are dominated by the 60 KB runtime. Benchmark outputs shrink by 400-500 bytes (e.g. 60464 -> 60250, 62816 -> 62324). Across 37 examples, program bytes are 138865 -> 135718 and declared generator functions 185 -> 142. invoice_sync, layers and report are byte-identical (see caveats).

Stack depth of non-tail recursion in a `needs` function (finding #72), largest N that completes: bun baseline between 10k and 20k, prototype between 20k and 50k. Node baseline between 2.5k and 5k, prototype between 5k and 10k. That is about 2x deeper, not unbounded.

Tests: cargo test passes (442 unit tests, 4 example suites) with TERO_JS=bun, and the examples suite also passes with TERO_JS=node. I added 3 differential examples (shadowing, lambdas with attempt and Array.map, recursion with a nested with); their output is identical to the baseline compiler's on both engines.

## Adoption plan

Build for real as a Core IR pass in src/core, before JS emission, so the C and wasm backends reuse it. Effort is about 1-2 weeks to harden.

What exists in the commit: src/core/static_handlers.rs (the pass), src/core/visit.rs (a generic IR visitor, which is reusable) and a small emitter change. The emitter handles a new HandlerReference::Resolved(id) and a HandlerApplication.marker field. It is not a new JS-only feature: the emitter change is only about 70 lines.

What the pass does:
1. It inlines non-looping callees that receive a known lambda, with fresh local ids and witness substitution. This is how `attempt` reduces to a try/catch in the caller.
2. It tracks an abstract evidence shape per evidence local: static entries (key -> handler id + argument/marker atoms) plus an optional real evidence object.
3. It turns a Perform on a static key into a direct call to a synthesised plain operation function whose parameters are the handler's marker, handler params and operation params.
4. It specialises a `needs` callee per static shape (at most 6 copies per function, self-recursion allowed, indirect recursion falls back). The evidence parameter becomes slot parameters.
5. If a static handler's evidence escapes (passed to a non-specialisable callee, a native waiting call, a passes_evidence Perform or a non-static handler), the with-site is redone with the normal materialised handler.
6. A fixpoint then flips functions to plain when no waiting construct remains and the evidence parameter is unused. Dead lambdas and unreferenced functions/handlers are pruned.

Changes needed before merge:
(a) Allow handlers with dependencies. Handlers with setup, `needs` or `finally` are rejected today. print_log needs Console and retrying_http needs Http, Clock and Log, so these real-world handlers are not resolved yet (invoice_sync, layers and report are unchanged). Resolve an operation body's own Perform and Call evidence against the handler's outer shape, as slot parameters.
(b) Add a per-native-handler `canWait` table (Console and Fs sync, Clock.sleep, Http, Task, Spawn and Feed can wait) plus plain runtime variants for the non-waiting ones. That is what lets `needs [Console]` functions become plain. Reference-wise, it is a runtime/native-table change rather than an IR change.
(c) The "two versions where unknown" case was not built. Functions that stay generic keep one generator version. Add plain and generator versions with call-site choice if measurements justify it.
(d) Ordering: put a lowering/IR-level unit-test suite around the pass. It currently relies on the example suites and 3 differential examples.
(e) Remove the O(n) clones in the pass (snapshot clones, size counting clones) if compile time shows up.

Interactions:
- S3 (abort): Fail now compiles to plain functions plus try/catch with a marker, so S3 measures exactly the abort cost (fail_50 is 2.4x on bun and 4.4x on node, versus 1.2-2x at 0%).
- S6: the remaining ~2x on effects, fail_0 and fail_1 is Int overflow checks.
- S4: not needed once the handler is resolved, only for the fallback path.
- S5: only truly waiting code (Task, Spawn, generators, machines with then, host IO) still needs generators, and the pass leaves those untouched.

Native: the pass is backend-neutral. Resolved handlers become direct calls with explicit slot parameters, which is also what a C or wasm backend wants, and waiting analysis gives the set of functions that need state-machine compilation.

## Language implications

- The checker already guarantees a closed program with handlers provided at `with` sites, so static resolution is always possible for handlers without setup. No language change is required for the gain.
- A handler's operation bodies should be allowed to use `needs` effects statically (print_log needs Console). The spec already lets handlers declare `needs`, so no language change is needed, but the pass has to handle it.
- Spec rule M2 (no recursive closures) and 'program is closed' are what make inlining plus per-shape specialisation terminate. Keep them. Letting handlers or lambdas escape into stored values (for example in records) would break the evidence tracking and force the materialised path.
- Effect rows that are generic (`R: Effects` in `attempt`) work after inlining because the witnesses are concrete at the call site. Generic functions called with dynamic witnesses are not specialised. If S8 adds specialisation of generics, it should run before this pass so keys become concrete.
- Non-tail recursion through `needs` functions is about 2x deeper but still bounded by the engine stack (about 10-50k frames on bun, 5-10k on node). Finding #72 is mitigated, not solved; real stack safety needs S11 or trampolines.

## Caveats

- This is a prototype, not production code. The rewriting clones heavily and has no IR-level unit tests. Correctness is checked by cargo test (442 unit tests and the example suites on bun and node) and by differential probes against the baseline compiler. I did not build a random-program differential fuzzer.
- Only pure handlers resolve: no setup, no finally, no use of the handler's own evidence or witnesses. Handlers with dependencies (print_log, retrying_http) and native handlers still use generators, and invoice_sync, layers and report compile to byte-identical output. The 'most of the examples' needs functions become plain' criterion is therefore only partly met: 185 -> 142 declared generator functions across 37 examples, mostly in effect and Fail-focused examples (fail_routing 9 plain of 12, never_values, sync_report, effect_variables). Waiting host effects (Console, Fs, Http) stay generators.
- The 'two versions where unknown' variant is not built. When the evidence shape is not static, the function stays a single generator version.
- Specialisation is capped at 6 copies per function, with a nesting limit of 12. A failed specialisation falls back to the old generic path, which is always sound but slow. Indirect (mutual) recursion through evidence-passing calls is not specialised.
- The marker/handler argument slots are passed as ordinary parameters, so a specialised function gets extra parameters per static handler. I did not measure the cost of wide parameter lists.
- effects on bun is 2.36x and on node 2.65x, so the target of 1.3x is not met. The hand-edited JS floor with the same intAdd/intSubtract helpers shows the same gap (12.6 ms vs 5.4 ms JS), so the gap is not handler overhead. I did not isolate how much is start-up versus Int helpers.
- task_fanout on bun reads 0.71x alt/tero in both runs although the generated JS is byte-identical. It is probably a runner effect (rotation order or file load), not a regression, but I did not find the cause.
- benchmarks/baseline.json was not updated. It has no entry for the new effect_recursion benchmark, so --compare against the old baseline will ignore it. Clippy reports one large-size-difference warning on Value, which may come from the new marker field and may already have existed.
- Machine was shared with another spike and the user's work. I ran benchmark processes one at a time, with CARGO_BUILD_JOBS=4.
