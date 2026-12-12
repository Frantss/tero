# S10: Lambdas inlined into Array traversals

Prototype: branch `spike/s10-lambda-inline`, commit `a682057`. Benchmarks are on `spike/js-perf` (`benchmarks/`).
Recommendation of the spike: **adopt-with-changes**. The verified numbers are in [synthesis.md](synthesis.md); where they differ, the synthesis wins.

## Answer

Yes. A Core IR pass turns a pure lambda passed straight to Array.map/filter/reduce/some/every/find into a plain loop in the emitted JS. array_pipeline runs 1.4-1.7x faster than the baseline compiler (Bun 6.2x to 3.7x vs JS, Node 2.1x to 1.45x). The new array_search benchmark runs about 4x faster. What is left in array_pipeline is mostly the safe-integer checks on Int (S6). Lambdas that need effects or wait, and named functions passed as callbacks, are not covered, so a typical Array.for_each(items, action) is not inlined.

## Measurements (taken with two spikes running at a time)

Medians over 12-40 interleaved rounds (3-5 warm-up), baseline compiler run in the same invocation via --tero-bin. Another spike ran at the same time; repeats of one benchmark differed by 3-5%. Ratio = Tero/JS. array_pipeline Bun: baseline 6.2-6.3x (49 ms), prototype 3.6-3.96x (29-31 ms), 1.57-1.71x faster, output 60299 to 60363 bytes. array_pipeline Node: 2.10-2.16x (42-44 ms) to 1.40-1.50x (28-30 ms), 1.43-1.50x faster. array_search (new pair: find/some/every/map/filter/reduce, 2000 rounds x 1000 items) Bun: 5.8-6.0x (85-91 ms) to 1.50-1.60x (21-25 ms), 3.7-4.0x faster, output 62138 bytes; Node: 1.29x (89 ms) to 0.32x (22 ms), about 4.05x faster. On Node the hand-written JS for array_search takes 69 ms because V8 is slow on those callback builtins; plain hand-written loops would give about 1.0x. Hand-edit bound on array_pipeline (inlined output with raw * + % instead of intMultiply/intAdd/Int_modulo), ms Bun/Node: baseline 49.2/54.4, inlined 29.4/36.2, inlined+raw int 12.6/19.2, hand JS 7.9/22.3. The other 15 programs: alt/tero 0.97-1.11x, within noise. task_fanout on Bun showed 0.64x in the suite run, but a direct re-measure showed 5.5 vs 5.4 ms (unchanged, noise from the other spike).

## Adoption plan

Keep the Core IR pass (src/core/inline.rs, new Value::Traverse node with TraversalKind) and the small JS emitter loop; it is engine-neutral, so C and wasm backends can lower Traverse to a loop too. Changes before merging: (1) accept a named top-level function or a lambda with effects as the callback (needs evidence and yield* inside the loop, which would cover Array.for_each(items, action), the common use in the examples); (2) inline when the lambda local has more than one use only if the lambda is small, or duplicate it; today it requires exactly one use; (3) allow lambdas whose body has Check statements (excluded now, probably a conservative guard); (4) add Core IR unit tests for each kind (map, filter, reduce, for_each, some, every, find) and an example that mixes captures. Effort: about 1-2 days. Risk: low, because the pass only fires on pure, non-waiting lambdas that are used once; cargo test passes (442 + 4). Interactions: S6 (Int checks) is the next big factor in these loops; S1/S2 will make more lambdas pure and non-waiting, which widens S10 coverage; S9 can turn the map/filter push into a pre-sized or in-place write. Native: Traverse maps directly to a counted loop and removes closure allocation, so it helps there more than on JS.

## Language implications

- Lambdas cannot refer to themselves (rule M2), so a lambda used once as a callback is always safe to inline; this spike relies on that.
- Because Array.map and the other traversals are library natives with fixed behaviour, their loop shape becomes part of the compiler contract: element order and early exit for some, every and find must stay the same in every backend.
- An effect-polymorphic callback (needs [R]) stays a call until S1 resolves the handlers, so the speedup depends on how much code S1/S2 can make pure.

## Caveats

- The prototype only handles a lambda with a single use that is passed directly as the last argument of one of the seven natives; no named functions, no effects, no waiting lambdas, no lambdas with Check statements.
- The Node ratio 0.32x for array_search compares against idiomatic hand-written JS that V8 runs slowly; against hand-written plain loops Tero would be about 1.0x, so do not read it as Tero being faster than JS.
- The suite ran while another spike was active; per-run noise was 3-5%, and task_fanout is noisy at about 5-60 ms per run.
- benchmarks/baseline.json was not updated, so the new array_search pair has no entry in it and the recorded ratios for array_pipeline are the pre-spike ones.
- The inlined loop still calls runtime helpers (intAdd, intMultiply, Int_modulo); the bound without them is 12.6 ms on Bun vs 7.9 ms for hand JS.
- No unit tests were added for the new pass; correctness is covered by the existing suite and by matching output on array_pipeline and array_search.
