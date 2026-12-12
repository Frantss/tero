# Tero JS backend: synthesis of the performance spikes

Date: 2026-12-12. Machine: M2 Pro, 10 cores, 16 GB. Bun 1.4.0 (JavaScriptCore), Node v26.13.1 (V8).
Baseline compiler: `tero-baseline` (= `spike/js-perf` 3b6c1b2, compiler b82f66b).

## How the claims were re-measured

- One build and one benchmark process at a time. `cargo build --release` with `CARGO_BUILD_JOBS=4` in each spike worktree (all were clean and at their spike commit; cargo found s4–s11 up to date and relinked s1-s2 and s6).
- Each compiler spike: `bun benchmarks/run.js --no-build --tero-bin tero-baseline --rounds 15 --warmup 3`, both engines, the spike's whole suite (the spike's own new pairs included). Spike and baseline run interleaved in one process with the hand-written JS. Ratio = Tero ms / JS ms. "spike/base" = spike time / baseline time (below 1 = faster).
- Programs that the baseline cannot run (`array_build_1m`: quadratic; `mutual_tail`: stack overflow) ran alone.
- S7 also ran in `--cold` mode (fresh process per sample, 11 samples).
- Measurement-only spikes re-ran their own harnesses: S3 (`benchmarks/spikes/s3-abort/run.js`, 3M iterations, depth 2, 15 rounds), S5 (`spikes/s5/build.js` + `compare.js`, 15–25 rounds), S12 (built the oxc tool, sizes of hello world and invoice_sync, `verify-examples.js`).
- Every pair on every engine printed the same result as the hand-written JS.

### A harness bias that changes three spike conclusions

An A/A run (baseline against an identical copy of itself) is not neutral on Bun:

| benchmark (Bun) | A/A alt/tero |
|:--|--:|
| task_fanout | 0.70x (again 0.67x at 25 rounds) |
| effects | 0.84x (0.82x at 25 rounds) |
| everything else | 0.96–1.05x |
| all of Node | 0.93–1.07x |

The **second-loaded** program is faster on Bun for `task_fanout` (~30 %) and `effects` (~15 %), independent of the code. Swap tests prove it:

- S8 binary placed second (as `--tero-bin` against the baseline): it now looks *faster* on task_fanout (0.67x). The S8 report's "+0.7 ms task_fanout regression from 1.4 KB more runtime" is the bias. **Rejected.**
- S5 queue fix, Bun task_fanout: with order `a,queue` the queue looks 1.46x faster; with order `queue,a` it looks 1.46x *slower*. The Bun gain is the bias. **Rejected on Bun; holds on Node.**
- Every spike's "effects on Bun 0.82–1.19x" swing is the same bias, not a change.

Harness fix before more A/B work: load each variant in its own process (S7's `--cold`), or randomise load order per process and repeat, and record an A/A row with every run.

## Verified table

Ratios are Tero/JS. "base" is the baseline compiler in the same process. Speed-up = base time / spike time. Bytes: spike vs baseline output.

| spike | benchmark | Bun base → spike | Bun speed-up | Node base → spike | Node speed-up | claim |
|:--|:--|--:|--:|--:|--:|:--|
| S1+S2 | effects | 43.7x → 2.51x | 17x* | 29.1x → 2.58x | 11x | holds |
| S1+S2 | fail_0 | 58.5x → 2.37x | 25x | 61.5x → 1.32x | 47x | holds |
| S1+S2 | fail_1 | 28.8x → 2.25x | 13x | 61.9x → 1.80x | 34x | holds |
| S1+S2 | fail_50 | 19.2x → 2.30x | 8.3x | 35.0x → 4.42x | 7.9x | holds |
| S1+S2 | with_entry | 28.2x → 0.76x | 37x | 79.2x → 1.59x | 50x | holds |
| S1+S2 | effect_recursion | 19.0x → 3.14x | 6.0x | 15.0x → 1.16x | 13x | holds |
| S1+S2 | others | — | 0.96–1.02x | — | 0.89–1.04x | holds (no regression) |
| S3 | Fail plain, 50 %, throw new → prealloc | 1.92x → 1.82x | 1.05x | 2.40x → 1.17x | 2.05x | holds (V8 only) |
| S3 | Fail plain, 0 / 1 / 50 %, labelled break | 1.06x / 0.61x / 0.13x | — | 1.01x / 1.32x / 0.29x | — | holds |
| S3 | Fail plain, 0 / 1 / 50 %, sentinel | 2.31x / 1.19x / 0.24x | — | 1.09x / 1.40x / 0.41x | — | holds at 1 % and 50 %; "3–4x at 0 % on Bun" not reproduced (2.31x, noise 78 %) |
| S3 | generators, any mechanism | 18–51x | — | 40–94x | — | holds: mechanism is moot until S1+S2 |
| S4 | with_static | 63.8x → 21.0x | 3.0x | 222.8x → 22.5x | 9.9x | holds |
| S4 | with_entry | 28.1x → 9.5x | 3.0x | 81.4x → 9.5x | 8.6x | holds |
| S4 | with_abort | 25.2x → 24.7x | 1.02x | 8.56x → 8.21x | 1.04x | holds (neutral) |
| S4 | fail_50 | 19.6x → 17.6x | 1.11x | 35.0x → 30.4x | 1.15x | small extra gain, not claimed |
| S5 | task_fanout, head-index queue | 10.8 → 6.6 ms | bias | 42.8 → 14.2 ms | 3.0x | Node holds (report said 2.3x); Bun rejected (order bias) |
| S5 | deep_walk (depth 3000), async / SM vs generators | 184 → 4.3 ms | 43x | 287 → 6.1–6.6 ms | 45x | holds |
| S5 | machine_events, SM vs generators | 26.4x → 43.2x | 0.61x | 43.0x → 51.7x | 0.83x | holds (SM loses) |
| S5 | generator_pipeline, SM vs generators | 46.0x → 42.8x | 1.08x | 29.7x → 20.7x | 1.44x | holds |
| S6 | fib | 3.34x → 2.24x | 1.49x | 1.24x → 1.20x | 1.04x | holds |
| S6 | int_hash | 5.32x → 1.02x | 5.2x | 2.66x → 1.69x | 1.57x | holds |
| S6 | int_sum / int_bounded / loop | 1.51x / 1.42x / 1.26x → 1.51x / 1.33x / 1.26x | 1.0–1.06x | ~same | 1.0–1.02x | holds (no gain) |
| S6 | array_pipeline | 6.44x → 5.64x | 1.14x | 2.25x → 2.17x | 1.04x | new: the Int.modulo fast path helps it |
| S7 (cold) | record_equality | 7.09x → 3.32x | 2.1x | 26.4x → 6.31x | 4.2x | holds |
| S7 (cold) | record_keys | 12.9x → 8.25x | 1.6x | 8.84x → 4.07x | 2.2x | holds |
| S7 (cold) | map_set | 19.8x → 17.6x | 1.13x | 10.8x → 9.82x | 1.10x | holds |
| S7 (cold) | tree | 1.39x → 1.35x | 1.03x | 0.93x → 1.14x | **0.82x** | holds: V8 allocation regression |
| S7 (cold) | interpreter / wide_match | ~same | 0.97–1.00x | ~same | 0.99x | holds |
| S7 (warm) | interpreter / wide_match | 1.05x → 3.22x / 1.16x → 1.36x | 0.33x / 0.85x | ~same | 1.0x | holds as a warm-protocol artifact |
| S7 (warm) | machine_events | 23.9x → 21.4x | 1.12x | 39.2x → 29.5x | 1.33x | new gain, not explained, warm only |
| S8 | array_sum | 4.41x → 1.95x | 2.26x | 0.90x → 0.46x | 1.96x | holds |
| S8 | array_sum_mixed | 6.27x → 1.80x | 3.48x | 1.33x → 0.67x | 1.99x | holds |
| S8 | array_sort / array_sort_mixed | 1.53x / 0.97x → 1.38x / 0.84x | 1.11x / 1.16x | 1.81x / 0.95x → 1.59x / 0.79x | 1.14x / 1.19x | holds |
| S8 | fail_0 / fail_1 | 55.3x / 29.7x → 51.0x / 27.1x | 1.09x | 60.4x / 58.4x → 49.8x / 48.6x | 1.2x | holds |
| S8 | generic_label / generic_mixed | ~same | 0.94x / 1.09x | ~same | 1.08x / 1.05x | holds (noise-level) |
| S8 | task_fanout regression | — | bias | — | 1.02x | **rejected** |
| S9 | array_append / array_reduce_append | 1.0x → 0.00x | 400x / 650x | 1.0x → 0.02x / 0.01x | 50x / 120x | holds (JS side copies by rule) |
| S9 | array_build_1m vs push loop (alone) | 1.35x | — | 1.48x | — | holds (report 1.32x / 1.54x) |
| S9 | map_set | 25.8x → 12.9x | 2.0x | 9.9x → 7.1x | 1.40x | holds |
| S10 | array_pipeline | 6.52x → 3.76x | 1.73x | 2.07x → 1.39x | 1.49x | holds |
| S10 | array_search | 5.77x → 1.44x | 4.0x | 1.30x → 0.32x | 4.0x | holds (Node JS side is slow callback builtins) |
| S11 | mutual_shallow | 18.4x → 5.53x | 3.3x | 6.44x → 5.84x | 1.10x | holds |
| S11 | mutual_tail (10M, baseline overflows) | 1.00x | — | 1.04x | — | holds |
| S12 | hello world bytes raw / shaken / min / gzip | 59 323 / 7 081 / 2 978 / 1 280 | — | — | — | holds exactly |
| S12 | invoice_sync bytes | 70 029 / 31 624 / 12 848 / 4 664 | — | — | — | holds exactly |
| S12 | 40 examples summed | 2.50 MB / 0.59 MB / 0.24 MB, 0 failures on both engines | — | — | — | holds |

\* Bun effects carries the order bias (~15 %); the gain is far above it.

Output size per spike (benchmark programs, spike − baseline): S1+S2 −200 to −500 B; S4 +100 to +190 B; S6 +239 B; S7 +430 B to +3.7 KB; S8 +1 377 B (fixed runtime natives); S9 +1.5 KB runtime; S10 +0 to +300 B; S11 +0 (+0.5 KB per tail group). All are within 0–6 % of the ~60 KB runtime that S12 removes.

Not re-measured: S1's stack depth (2x deeper), S5's RSS and stack-depth bisection, S6's C and BigInt data points, S3's depth-8 table, S12's compile-time cost, S9's persistent-vector microbenchmark (deleted by the spike). They are not load-bearing for the ranking.

## Rejected or corrected claims

1. **S8: task_fanout +0.7 ms on Bun from extra runtime text.** Rejected. Swap test shows the same 0.67x with S8 in the other position; A/A gives 0.70x.
2. **S5: head-index queue 1.5–2.3x on fan-out on both engines.** Bun part rejected (order bias reverses with order). Node holds and is bigger than reported: 3.0x.
3. **S3: sentinel costs 3–4x on Bun at 0 % failures.** Not reproduced (2.31x with 78 % noise, same as throw at 2.5x). The decision does not depend on it.
4. **S1: the remaining ~2.5x on effects is the Int overflow checks, which S6 removes.** Partly contradicted by S6: the range pass cannot prove accumulators (`total + x`) small, and effects/fail are accumulator loops. S6's range pass will not close that gap; only a bounded Int type or the checks' cost on JSC would. The start-up share of the gap was never isolated.
5. **S6: the V8 int_sum gap is loop shape, S11's job.** S11 found that changing const copies in its dispatch loop changed nothing. Different loops (self-loop `$loop_` copies vs group dispatch), so this is open, not settled.
6. **S1: S4 is "not needed once the handler is resolved".** True where S1 applies, but S1 today rejects every handler with setup, `needs` or `finally` (print_log, retrying_http), and all host handlers. invoice_sync, layers and report compile byte-identical. S4 stays important until S1 change (a) lands.

## Interactions

- **S1+S2 make S3, S4 and much of S8 partly moot.** With plain functions, Fail goes from 18–60x to 1.3–4.4x; the abort mechanism choice (S3) only now matters (fail_50 on V8 4.42x is the `new Abort` throw; S3's preallocated throw halves exactly that). S1's with_entry 0.76x/1.59x beats S4's 9.5x, so S4 is the fallback for unresolved handlers only. S8's `attempt` gain (8–17 %) is subsumed once S1 inlines `attempt`.
- **S8 and S1 both clone functions** (per closed-witness tuple, max 4; per evidence shape, max 6). Build one specialisation pass keyed by (witnesses, evidence shape), run witness substitution first so evidence keys become concrete (both reports ask for this order). Shared copy budget, shared dedup of identical bodies.
- **Four separate IR walkers** (S1 `visit.rs`, S8 visitor trait, S9 hand-rolled use walker, S10/S11 own walks). Write one Core IR visitor plus one use/def + last-use analysis once.
- **S9 shares last-use analysis with native Perceus.** S9's Borrow/Consume/Escape classification, the "owned parameter or insert Copy" rule and the per-native `borrows` flag are N2 (borrow inference) and the input to dup/drop insertion. The owner token on trie nodes is the JS stand-in for refcount = 1. Build the analysis as backend-neutral Core IR, used by the JS emitter now and by drop insertion later.
- **S10 widens with S1+S2.** S10 only inlines pure, non-waiting lambdas used once. S1+S2 make more lambdas pure, and `Array.for_each(items, action)` with an effectful lambda becomes inlinable once its evidence is static. S10 removes S9's `Array.reduce` special case (the accumulator becomes a loop variable, so S9 must handle loop-variable last use).
- **S6 range pass must run last among IR passes.** It needs the final call graph (S1, S8 clones, S10 loops, S11 groups). S10's Traverse loops give it bounded index counters; the `Int.modulo` fast path is independent and already helps array_pipeline 1.14x on Bun.
- **S11 depends on S1+S2 and S4.** Tail groups are filtered by equal `waits`, which S2 changes; tail position through a `with` is only cheap when the handler is static (S1) or cheap to enter (S4: 1M `with` entries cost 560–830 ms in the S11 probe).
- **S5 and S2.** After S2, only truly waiting code keeps generators. SM loses on machine_events (1.2–1.6x) mostly through frames for non-waiting transitions that S2 removes, so the SM vs generator comparison must be redone after S1+S2.
- **S7 and S4 both emit classes**; the warm (repeated-run) protocol penalises class definitions on JSC (S7 interpreter 3.2x warm, 1.0x cold). S4's gains were measured warm, so they are, if anything, understated.
- **S12 removes S8's and S9's fixed +1.4–1.5 KB runtime cost** for programs that do not use those natives.
- **Merge surface.** Pairwise `git merge-tree`: every Core IR spike conflicts in `src/lib.rs` and `src/core/mod.rs` (the pass list: trivial). Real emitter conflicts: S4×S11, S9×S10, S9×S11, S10×S11. S1×S4 merges cleanly but overlaps semantically (handler emission).

## Contradictions between reports

- S1 says the effects gap is S6's; S6 shows its pass cannot remove accumulator checks (see rejected claim 4).
- S6 hands the V8 int_sum loop-shape gap to S11; S11 found loop shape tweaks change nothing in its loops (open).
- S8 blames task_fanout on runtime size; S1, S4, S6, S9, S10 blame the harness. The A/A and swap tests side with the harness.
- S5 reports a Bun queue gain; the order swap shows none.
- S7 says the README warm protocol is wrong for class output; S4 adopted classes measured only warm. Both are right about their numbers; the protocol needs a decision (cold or both).
- S3 recommends labelled break "after inlining"; S1's inliner only inlines non-looping callees that receive a known lambda, so labelled break covers `attempt`-style code but not deep call chains, where S3 itself recommends sentinel or prealloc throw.

## Ranking

| order | spike | verdict | verified gain | effort |
|--:|:--|:--|:--|:--|
| 1 | S0 harness fix | adopt now | removes 15–30 % Bun order bias that misled S5 and S8 | half a day |
| 2 | Quick runtime fixes: S6 `Int.modulo` fast path, S3 preallocated throw, S9 single-lookup `mapInsert`, S5 head-index queue | adopt now | int_hash 5.2x Bun / 1.6x Node; Fail 50 % 2x on V8; map 7–12 %; task fan-out 3x on Node | 1–2 days total |
| 3 | S1+S2 static handlers + waiting analysis | adopt with changes | effects 11–17x, Fail 8–47x, with 37–50x | 1–2 weeks |
| 4 | S11 tail groups | adopt with changes | stack safety for mutual and waiting tail calls; 3.3x Bun on mutual_shallow | 2–3 days |
| 5 | S9 in-place updates | adopt with changes | O(n²) → O(n) append (1.35–1.48x of push); map_set 2.0x / 1.4x | 1–2 days hardening plus shared last-use work |
| 6 | S10 lambda inlining into traversals | adopt with changes | array_pipeline 1.7x / 1.5x, array_search 4x | 1–2 days |
| 7 | S3 abort mechanism (labelled break, then sentinel) | adopt after S1 | Fail 50 % to 0.1–0.4x of JS | a few days + about a week |
| 8 | S8 generic specialisation (merged into S1's pass) | adopt with changes | array_sum 2–3.5x, sort 1.1–1.2x, attempt 1.1–1.2x | 2–3 days |
| 9 | S7 data classes + generated equality/hash | adopt with changes | record_equality 2.1x / 4.2x, record_keys 1.6x / 2.2x; tree −18 % on V8 | 2–5 days |
| 10 | S6 range analysis | adopt with changes, last | fib 1.5x on Bun, nothing on Node or accumulators | a few days |
| 11 | S4 handler classes | adopt as fallback | with 3x Bun / 9–10x Node where S1 does not apply | half a day |
| 12 | S12 tree-shake + minify | adopt (release flag) | 59 KB → 3 KB hello, 70 KB → 13 KB invoice; no speed change | 2–3 days |
| 13 | S5 state machines in JS | defer (keep generators); build SM for native | O(1) resume and unbounded depth, but 1.2–1.6x slower on machine_events | 2 weeks, native side |

## Combined adoption sequence

1. **Harness (S0 follow-up).** Run each variant in its own process or randomise load order; keep an A/A row in every run; make `--cold` official for class-heavy output; regenerate `baseline.json` with the new pairs (effect_recursion, with_static, with_abort, int_*, record_*, wide_match, array_sum/sort*, generic_*, array_search, array_reduce_append, mutual_shallow). Gate: A/A within ±5 % on both engines.
2. **Runtime-only quick wins** (no IR change, each one commit): `Int.modulo` number fast path (and check `Int.divide`), preallocated thrown marker carrying the value, single lookup in `mapInsert` (+ popcount bit trick), head-index ready queue in scheduler, tasks and machines.
3. **Shared Core IR infrastructure.** One visitor; one use/def and last-use analysis; per-native `borrows`/`canWait` flags on native declarations. Unit-test harness for IR passes. This is the base for S1, S8, S9, S10 and native Perceus.
4. **Unified specialisation: S8 then S1+S2** in one pass family: witness substitution, then evidence-shape specialisation and handler resolution, then the waiting fixpoint. Must-haves before merge: handlers with `needs`/setup/`finally` (S1 change a), the native `canWait` table (b), IR tests (d). Gate: invoice_sync, layers and report change; effects/fail/with as measured above.
5. **S11 tail groups** after S2 (groups use the final `waits`). Remove `TERO_TAIL=direct`.
6. **S3 abort:** labelled break where the abort and its `with` end up in one function after step 4's inlining; elsewhere preallocated throw; sentinel only per site where static distance is short.
7. **S10 traversals**, extended to named functions and effectful lambdas now that evidence is static.
8. **S9 ownership** on the shared last-use analysis, with loop-variable accumulators from S10 instead of the reduce special case; add borrow inference for user functions.
9. **S6 range pass** last, with a worklist instead of the fixed 12-round delay.
10. **Emitter layer:** S7 class-per-shape records with typed equality, behind a measurement of the "plain literal unless compared or hashed" hybrid for V8 allocation; S4 handler classes for the unresolved-handler fallback (fix the `constructor` name clash).
11. **S12 post-pass** (oxc shake + minify, release flag) or a compile-time runtime dependency table; source maps after Core IR spans exist.
12. **S5:** keep generators on JS. Re-measure SM after step 4. Build the SM lowering in Core IR for native (N3), offering it on JS only for programs that need deep waiting recursion.

Pass order this implies: lower (TailCall marking) → specialise witnesses → resolve handlers + waiting → inline traversals → tail groups → ownership → range → emit (data classes, handler classes, abort form) → shake/minify.

## Language implications

- No spec change is needed for any measured gain. Closed programs, M1 (immutability), M2 (no recursive closures/lambdas), M5 (no identity) are what make static handler resolution, specialisation, inlining and in-place updates sound. Write M2-for-lambdas and M5 into the spec.
- A 64-bit Int with overflow panic buys nothing on JS (the same check or 5–13x slower BigInt) and costs ~29 % on fib in C; keep unbounded Int. A bounded Int type or refinement is the only way to drop accumulator checks.
- Tail calls: the spec can guarantee stack-safe tail calls (self and mutual, including waiting functions) except inside a `with` whose handler aborts or has `finally`; say that such calls are not tail calls.
- Deep non-tail recursion in `needs` functions stays engine-stack bounded on JS (S1 doubles it; ~3k–50k). Only SM frames remove the limit; promise it for native only, or adopt SM on JS behind a flag.
- `abort` must stay a non-resumable, handler-local jump (enables return, break or sentinel).
- Spread-first update (`[...xs, v]`, `#{...m, k: v}`) is the O(1) idiom only when the old value is dead and not passed to an unknown function; document it, and consider `Array.append`/`Map.insert` that lower to it. The analysis cannot guarantee O(1); only a persistent vector (~12x slower append) could.
- Prefer `<= 0` over `== 0` loop guards so the range pass can drop the decrement check (style note or lint).
- Handler operation names become JS method names (S4): reserve or mangle `constructor`/`__proto__`.
- Cancellation must stay un-catchable by user `catch` if waiting is ever lowered to async or SM.
- Native traversal order and early exit for some/every/find become part of the compiler contract (S10).

## Native relevance

Almost every win is a Core IR pass the C and wasm backends reuse: static handler resolution and waiting analysis (direct calls, and the exact set of functions that need state-machine lowering), witness specialisation (more valuable without a JIT), traversal inlining (counted loops, no closures), tail groups (`musttail` or a dispatch loop), interval analysis (skip `__builtin_*_overflow` on proven sites), labelled-break/sentinel abort (C has no cheap exceptions), and above all S9's last-use and borrow classification, which is the Perceus dup/drop and reuse analysis (N1/N2) built once. S5's SM lowering is the N3 design. JS-only: S4 handler classes, S7 class layout (maps to tagged blocks and generated eq/hash), preallocated throw, the scheduler queue fix, and S12.