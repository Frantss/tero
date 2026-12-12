# S11: Stack-safe tail calls

Prototype: branch `spike/s11-tail-calls`, commit `d196546`. Benchmarks are on `spike/js-perf` (`benchmarks/`).
Recommendation of the spike: **adopt-with-changes**. The verified numbers are in [synthesis.md](synthesis.md); where they differ, the synthesis wins.

## Answer

Making all tail calls stack-safe is cheap and worth doing. Merged-dispatch loops for tail-call groups (mutual recursion, including waiting functions and tail calls under a non-aborting `with`) work on both engines. The baseline overflows the stack at 10M mutual calls on both Bun and Node, and at 100k in waiting functions. The merged loop runs 10M mutual tail calls at 1.00x of an equivalent hand-written state-machine loop on Bun and 1.05x on Node. Even at depth 1000 it is 3.1x faster than the baseline on Bun and 1.1x faster on Node. The "direct `return f(...)`" option only works on Bun: JSC does proper tail calls in strict mode, V8 overflows at about 10k. On Bun it is also about 1.9x slower than the dispatch loop. A trampoline is 12x (Bun) and 64x (Node) slower than a hand loop, so it is rejected.

## Measurements (taken with two spikes running at a time)

All times are medians of 15–41 rounds after 3–5 warm-up rounds. Tero and JS run in one process, interleaved and rotated. Bun is 1.4.0 (JSC), Node is v26.13.1 (V8). Ratio = Tero ÷ hand-written JS. Tero output is ~60 KB, almost all of it the runtime (+0.5 KB for a group). The matching JS files are 415–523 bytes.

JS side: hand-written state-machine loop (`while(true){ if(state===0){…}else{…} }`) with the same result shape.

| benchmark | engine | baseline | dispatch prototype | direct `return f()` | JS ms |
|---|---|---|---|---|---|
| mutual_tail (10M mutual tail calls in one call) | Bun | stack overflow | 41.9 ms = 1.00x | 80.6 ms = 1.9x | 41.8 |
| mutual_tail | Node | stack overflow | 67.0 ms = 1.05x | stack overflow | 64.1 |
| mutual_shallow (10k × depth 1000, plain calls in baseline) | Bun | 130–140 ms = 17.3x | 42.4 ms = 5.6x | 26 ms = 3.4x | 7.5 |
| mutual_shallow | Node | 48.2 ms = 6.4x | 44.0 ms = 5.9x | same as baseline (49 ms) | 7.5 |

- The JS loop is 7.5 ms in the shallow case but ~42–65 ms in the 10M single-call case. It depends on when the engine's JIT tiers up, so the ratios swing with the JS side.
- In the dispatch loop, replacing `const` copies, the `switch`, or `intAdd` with plain adds changed nothing (42 ms either way). The loop is bound by the engine's tiering. The 5.6x shallow ratio is not removable by emitter tweaks.
- A hand trampoline (shallow shape, scratch): 90 ms Bun, 432 ms Node, against a 7–8 ms hand loop.
- Direct return, stack depth, in plain JS: Bun survived 10M, Node overflowed at about 10k. In Tero output the baseline still overflowed on Bun, because the emitter assigns the call result and returns afterwards (`value = f(); break; return value`). The direct-return switch emits `return f(...)` in tail position, and then Bun works.
- Noise: identical-output programs differ by up to ±20% on Bun in the suite (effects 0.85x to 1.19x, task_fanout 0.69x to 0.83x). The generated JS for task_fanout, effects, fail_1, with_entry, machine_events and generator_pipeline is byte-identical to the baseline. Node noise is ≤3%.
- The full 17-benchmark A/B shows no regression: all ratios within noise, and the generated JS is unchanged for programs without mutual tail calls.
- Waiting functions: ping/pong with `needs [Counter]`, depth 1M. Baseline panics with stack overflow at 100k on both engines. Prototype: 27 ms on Bun and 27.5 ms on Node (about 27 ns per call).
- Tail call under a `with` (a transparent handler, no `finally`, no abort): 1M deep fails in the baseline beyond ~3000 on Node and ~5000+ on Bun. The prototype runs it, but it takes 833 ms on Bun and 559 ms on Node. That is the cost of entering `with` 1M times (see S4), not of the dispatch.
- Tests: `cargo test` passes (442 unit tests, 4 example tests including the new `examples/tail_calls_mutual`). `cargo fmt` is clean.

## Adoption plan

Adopt merged-dispatch loops as the portable default for all tail calls. Direct `return f()` (JSC's proper tail calls) is a Bun-only option. Do not build trampolines.

What the prototype does:
- **Core IR (not JS-specific):** `Value::TailCall` is a new IR node, produced in lowering whenever a non-native call is in tail position and is not a self call (self calls with the function's own evidence stay `Restart`). The pass `src/core/tail_groups.rs` finds strongly connected components over the TailCall edges (Tarjan). The edges are limited to functions with the same `waits`. A component of more than one function, or one with a self edge when evidence differs, becomes a group. TailCalls that do not stay inside a group are rewritten back into plain calls. A C or wasm backend can use `musttail` or the same dispatch.
- **JS emitter:** each group becomes one function with `while(true){ switch($state){…} }`. Parameters, witnesses and evidence go into slots. Each member keeps its original name as a thin entry that calls the group function, so non-tail callers are unchanged. Waiting groups are `function*` with `yield*` in the entries.
- **With bodies:** lowering now passes `tail` through a `with` statement when every handler is declared, non-aborting and has no `finally`. The emitter already inlines such a `with` (no try), so a jump is legal there.

Effort: small. It is about 300 lines (tail_groups.rs plus the emitter and lowering edits), and the prototype is ready to harden.

Hardening before it ships:
- Remove the `TERO_TAIL=direct` environment switch, or turn it into a Bun target option. Delete the `group_states.is_empty()` branch in `jump` if the switch goes.
- Fix the dead `return result$N;` that appears after a jump out of an inline `with`.
- Add emitter and lowering unit tests for groups. The prototype covers the examples only.
- Evidence and type-witness arguments are passed through slots. Verify polymorphic mutual recursion with different witnesses.
- Make the `ends_in_jump` check recurse through nested multi-handler provides (today a nested provide leaves dead code, not wrong code).

Risks:
- Tail calls through an aborting or `finally` handler are correctly not tail calls (cleanup must run), so deep recursion through those `with`s still overflows. This is language semantics, not a bug.
- Mutual tail calls through a callback or an unresolved function value are not seen. Only direct known calls are.
- The dispatch loop is about 4.2 ns per call on both engines. A hand loop can be 6x faster when the JIT fuses it, but it never loses to the call-based baseline.

Interactions:
- **S1/S2** (static handlers, waiting analysis) will turn many `needs` functions into plain functions. The group dispatch then becomes plain, and the waiting flag in the SCC filter keeps working.
- **S4** (`with` entry cost) decides the real speed of tail calls under a `with`: the 1M `with` entries cost 560–830 ms.
- **S3** (abort): `with` that aborts will never be transparent.
- **S6:** the Int check is not the bottleneck here.

Native relevance: Core IR TailCall and groups map directly to `musttail` or a loop in C and wasm.

## Language implications

- Guaranteeing stack-safe tail calls across mutual recursion costs nothing measurable, so the spec can state it for every tail call in a function that is not under an aborting or finally-bearing `with`.
- A call inside the body of a `with` whose handler aborts or has `finally` is not a tail call, because the handler must clean up afterwards. The spec should say so, so users know that recursion through such a `with` is bounded by stack depth (about 3k on V8, 5–10k on JSC in the measured shape).
- Tail position through a non-aborting, no-finally `with` can be treated as a tail call (jump after re-establishing evidence). This depends on the handler being static or cheap, so it is linked to the S1/S4 decisions.
- Direct `return f()` should not be relied on for the language guarantee: V8 does not do proper tail calls, so only a compiler-made loop gives the same behaviour on both engines.

## Caveats

- Measurement noise on Bun is up to ±20% for sub-50 ms benchmarks. Identical generated JS differed by that much between A/B runs. Medians of 41 rounds were used for the key mutual_shallow comparisons.
- The hand-written JS comparison for the 10M single-call case is JIT-sensitive: the JS loop takes 42 ms on Bun there but 7.5 ms in the shallow shape, which is why the ratio ranges between 1.0x and 5.6x on Bun for the same dispatch code.
- The mutual_tail benchmark cannot run in `run.js` with `--tero-bin` against the baseline (it overflows, so the whole row errors). The prototype ratio was taken from a run without `--tero-bin`.
- `TERO_TAIL=direct` is a measurement-only switch and the direct-return output was only checked on the mutual benchmarks, not run through the whole suite or the examples.
- The dispatch group handles ordinary and waiting groups, but not tail calls inside lambdas or handler operations (those fall back to plain calls). The prototype does not recurse through nested multi-handler `with` jumps cleanly (dead code only).
- Stray files created by mistake in the yaade-next checkout (an untracked `benchmarks/`) were removed. Its other pre-existing changes were untouched. Scratch files in the scratchpad were deleted.
