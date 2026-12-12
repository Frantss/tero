# S3: How to implement abort

Prototype: branch `spike/s3-abort`, commit `ac6f919`. Benchmarks are on `spike/js-perf` (`benchmarks/`).
Recommendation of the spike: **adopt-with-changes**. The verified numbers are in [synthesis.md](synthesis.md); where they differ, the synthesis wins.

## Answer

No single abort mechanism wins everywhere. A preallocated thrown object is cheap and needs no analysis, but it stays 1.4–2.2x JS on Bun at 50% failures. Sentinel return is the only option under 1.5x at 50% on both engines (0.3–0.7x JS) and ties or beats throw at 1% on shallow call chains, but it costs 3–4x on Bun at 0% and loses to throw on V8 at depth 8. A labelled break (abort and `with` in one function after inlining) is the fastest everywhere: 0.1–0.8x on Bun and 0.3–1.3x on Node. All of this is dwarfed by the generator cost of today's output: 18–60x on the same benchmark, which only S2 removes.

## Measurements (taken with two spikes running at a time)

Measurement-only: no compiler change. The harness benchmarks/spikes/s3-abort/ hand-edits the baseline compiler's output of fail_0/fail_1/fail_50 (generate.js) and runs it interleaved with the hand-written JS through the suite's loader (strict, same measure.js). Ratio = variant / JS (JS throws plain objects, same output shape). The variants assume S1 and S2 are done: plain functions, evidence passed as a handler object. Numbers are medians. Full tables: benchmarks/spikes/s3-abort/results.txt. Machine load was about 8, shared with another spike. Noise is the IQR/median and is shown where it is above 15%.

3M iterations, call depth 2 (20 rounds), ratio to JS:
| failures | engine | throw new | throw prealloc | throw global | sentinel | sentinel global | labelled break |
|---|---|---|---|---|---|---|---|
| 0% | Bun | 2.57 | 2.57 | 2.63 | 4.01 (noise 35%) | 3.79 | 0.78 |
| 1% | Bun | 2.11 | 1.84 (noise 33%) | 1.51 | 1.49 | 1.28 | 0.71 |
| 50% | Bun | 2.27 | 2.15 | 1.96 | 0.32 (noise 39%) | 0.34 | 0.12 |
| 0% | Node | 1.04 | 1.04 | 1.28 | 1.03 | 1.05 | 0.97 |
| 1% | Node | 1.67 | 1.50 | 1.53 | 1.37 | 1.47 | 1.25 |
| 50% | Node | 2.38 | 1.14 | 1.15 | 0.36 (noise 30%) | 0.47 | 0.28 |

3M iterations, call depth 8 (20 rounds), ratio to JS:
| failures | engine | throw new | throw prealloc | throw global | sentinel | sentinel global | labelled break |
|---|---|---|---|---|---|---|---|
| 0% | Bun | 2.71 | 2.82 | 2.96 | 3.22 | 2.87 | 0.62 |
| 1% | Bun | 2.21 | 2.15 | 1.73 | 2.00 | 1.88 | 0.61 |
| 50% | Bun | 1.49 | 1.41 | 1.40 | 0.23 (noise 32%) | 0.19 | 0.08 |
| 0% | Node | 1.08 | 1.07 | 1.40 | 1.40 | 2.00 | 1.03 |
| 1% | Node | 1.70 | 1.54 | 1.56 | 2.69 | 2.43 | 1.31 |
| 50% | Node | 2.36 | 1.13 | 1.15 | 0.64 | 0.73 | 0.30 |

Today's output (generators), 300k iterations, depth 2, 30 rounds, ratio to JS (the first column is today's mechanism, the second is preallocated throw inside generators, the third is sentinel inside generators):
| failures | engine | today | prealloc | sentinel |
|---|---|---|---|---|
| 0% | Bun | 51.2 | 50.9 | 50.8 |
| 1% | Bun | 26.2 | 25.8 | 23.8 |
| 50% | Bun | 18.0 | 17.9 | 6.2 |
| 0% | Node | 60.4 | 60.4 | 60.8 |
| 1% | Node | 59.1 | 58.4 | 57.7 |
| 50% | Node | 36.6 | 36.4 | 24.2 |

At 300k iterations, JS start-up (about 4 ms of the Tero runtime) hides the differences at 0%. The ratios above come from 3M iterations. Output size: sentinel is +150 bytes (+0.2%) over the throw variants. Labelled break is about 1.5 KB smaller than the others, because the runtime pieces fall away. The Tero output is about 61–63 KB against 0.9–1.2 KB for JS. All variants print the same result as the JS.

## Adoption plan

1. Do S1 and S2 first. Aborting inside generators costs 18–60x whatever the mechanism, and the mechanism choice only shows once functions are plain.
2. Use labelled break as the main way to implement abort. In the Core IR, when an `abort` in a statically known handler and its `with` end up in one function (after inlining the handler operation and its callees), rewrite `Abort` into "assign the result, then break to the with's label". This is a Core IR pass that the C and wasm backends can reuse as a branch to a join block. The JS emitter only prints the labelled block. Effort: a few days on top of S1.
3. For aborts that cross function boundaries, emit a sentinel return plus a check after each call whose callee set can abort. This needs S1's static resolution to know which calls can abort. Return a sentinel and record the abort value on the handler instance or marker. Use it when the handler is within a few frames of the abort or when failures are common. Keep a preallocated throw (the marker object is thrown; the value is stored in `marker.value`) as the fallback for evidence-dynamic calls and deep chains, because it needs no checks. Effort: about a week in the emitter. The check must be applied at every call whose callee can abort, including the calls in a `with` body and lambdas passed to `attempt`.
4. Cheap fix to make now, whichever option is chosen: stop allocating `new Abort(marker, value)` per abort. Replace it with a thrown marker that carries the value. This halves V8's cost at 50% failures (2.38x to 1.14x) and is the only change needed in the runtime. Bun is not helped by it.
5. Risks: sentinel checks make every aborting call's result type polymorphic (number or sentinel). Bun is hurt at 0% (3–4x against 2.6x for throw) and V8 is hurt at depth 8 (1.4x at 0%, 2.7x at 1%). So decide per abort site from the static call distance and the failure rate, not globally. Waiting code (generators, Task fibers, machines) also has to propagate a sentinel through `yield*`. Task.all and the scheduler already classify aborts by marker (firstFailure, classify), and the sentinel needs the same classification. Interaction with S4: a `with` whose handler aborts keeps a marker; for sentinel mode the marker can be the handler instance itself. Native relevance: sentinel return and labelled break map to a tagged-result check and a branch, so they are the right design for C and wasm, which have no cheap exceptions. Preallocated throw is JS-only.

## Language implications

- Abort must stay a non-resumable, handler-local jump. The spec already restricts `abort` to a handler operation body, and this is what lets abort be a return or a break (R-RULE-7).
- Fail benchmarks that fail often become cheap when abort is a value: 50% failures run at 0.2–0.7x of hand-written throw/catch JS. A language that promises cheap Fail can say so only after S1 and S2.
- No spec change needed. A user who writes an aborting handler cannot observe which mechanism the compiler used, because there is no identity, no weak reference and no stack trace to inspect (M5).

## Caveats

- Measurement-only prototype: the abort variants are hand-edited from the baseline compiler's output, not emitted by a compiler pass. There is no Core IR or emitter change, so cargo test was not run.
- The variants assume S1 (handler resolved statically) and S2 (plain functions). Without them, the sentinel cannot be placed. Only the generator rows (today, prealloc, sentinel) hold for today's compiler.
- Only one benchmark shape: validate, then check, then attempt, in a loop with Int arithmetic. The failure test is `Int.modulo(value, 100)`. Depth 2 and 8 are tested; the sentinel/throw crossover between them was not located. The deeper the chain, the worse sentinel checks get on V8 at low failure rates.
- Machine load was about 8 with another spike running. Several rows have noise above 20%: Bun sentinel at 0%, 1% and 50%, Bun prealloc at 1%, and 50% labelled-break. Use the direction of the differences and the large gaps, not the second digit. 300k-iteration runs also include about 4 ms of runtime start-up, which flatters or hides the plain variants at 0%.
- The labelled-break variant is a hand-inlined function with no calls left. It is an upper bound on what inlining gives and also exceeds what JS does on Bun (JS is not inlined by hand).
- The 'global' variants (abort target and value in module-level variables) are faster in places but are not safe with waiting tasks that interleave; treat them as a bound only.
- The decision rule 'fastest at 1% that is no worse than 1.5x at 50%' is met by sentinel at depth 2 on both engines and by labelled break everywhere. Preallocated throw fails it on Bun (2.15x at 50% against JS's throw) and passes it on Node (1.14x).
