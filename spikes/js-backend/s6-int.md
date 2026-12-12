# S6: Int representation

Prototype: branch `spike/s6-int`, commit `8c8ce4e`. Benchmarks are on `spike/js-perf` (`benchmarks/`).
Recommendation of the spike: **adopt-with-changes**. The verified numbers are in [synthesis.md](synthesis.md); where they differ, the synthesis wins.

## Answer

The safe-integer check costs a lot on JavaScriptCore (Bun) and little on V8 (Node). Removing every check bounds the gain at 1.5–2.1x on Bun fib and int_sum. A sound interval analysis can only remove a minority of the checks, but on fib it brings Bun from 3.4x to 2.15x. The largest Int win turned out to be a number fast path in `Int.modulo` (5.5x on Bun int_hash), which is not a safe-integer check. A 64-bit Int with overflow panic would save little in JS. As numbers it is the same check, and as BigInt it is 5–10x slower than numbers. In C it would cost about 29% on fib.

## Measurements (taken with two spikes running at a time)

All numbers are Tero ÷ hand-written JS. The two prototypes are the interval analysis (`src/core/range.rs`) and the `Int.modulo` fast path (`src/js/runtime/values.js`). Runs were interleaved and rotated per round in one process per engine, with the baseline binary as `--tero-bin`. Noise is the interquartile range of the samples, from `int_variants.js`; it is 0–2% except where noted. Runs used 21–25 rounds after 5 warm-up rounds, and 11 after 3 for the full-suite regression run.

**Compiler prototype vs baseline (range pass + Int.modulo fast path):**

| benchmark | Bun baseline | Bun prototype | Node baseline | Node prototype |
|---|---|---|---|---|
| fib | 3.43x | 2.15x | 1.24x | 1.19x |
| int_hash | 5.41x | 1.03x | 2.70x | 1.72x |
| int_sum | 1.62x | 1.62x | 2.08x | 2.08x |
| int_bounded (new, `<= 0` guard) | 1.53x | 1.45x | 2.07x | 2.03x |
| loop | 1.25x | 1.25x | 1.55x | 1.55x |

- **Range pass alone, Bun fib:** 3.42x to 2.16x. Node fib: 1.24x to 1.19x.
- **Range pass alone, int_hash:** 3.76x to 3.55x on Bun and 2.70x to 2.63x on Node.
- **Output size:** +239 bytes per program for the modulo fast path (about 0.4% of a 60 KB output). The range pass changes only call sites.
- **Full 19-benchmark suite, both engines:** all outputs identical and no regressions. `task_fanout` showed 0.69x on Bun, but an A/A run of the same binary and a baseline-vs-baseline run both gave 0.70x. That is a position bias in the harness for that benchmark. On Bun, `effects` read 0.86x in the full run and 0.98x on a 31-round rerun.

**Hand-edited generated JS, bounding the gain (`benchmarks/int_variants.js`):**

| variant | Bun fib | Node fib | Bun int_sum | Node int_sum | Bun int_hash | Node int_hash |
|---|---|---|---|---|---|---|
| today | 3.39x | 1.24x | 1.64x | 2.04x | 5.82x (iqr 40%) | 2.67x |
| every check raw (lower bound) | 1.60x | 1.00x | 0.68x | 3.01x | 3.01x | 2.27x |
| panic on overflow, no type test, no BigInt, `Number.isSafeInteger` | 1.88x | 1.19x | 1.63x | 2.04x | 4.43x | 2.67x |
| panic on overflow, range compare instead of `isSafeInteger` | 2.27x | 1.31x | 2.62x | 2.00x | 3.77x | 2.63x |
| fast `Int.modulo` only | 3.39x | 1.24x | 1.63x | 2.05x | 1.04x | 1.71x |

- **Compare vs `Number.isSafeInteger`:** a compare-based range check is slower than `isSafeInteger` on Bun, because JavaScriptCore treats `isSafeInteger` as an intrinsic.
- **V8 raw ops:** raw operators are slower than the checked helpers on Node int_sum (3.01x vs 2.04x), because the accumulator leaves the small-integer range.
- **V8 int_sum gap:** the 2x gap to hand JS on Node is not the Int check. It is the generated loop shape (copies of the `$loop_` variables), which belongs to S11.

**Other Int representations (data only):**
- **BigInt64 with overflow panic, fib(32):** 122.5 ms on Bun (13x the 9.1 ms number version) and 76 ms on Node (5x the 15 ms number version). Raw BigInt is 91.6 ms on Bun and 58.8 ms on Node.
- **C fib(38), clang -O2:** raw 113.9 ms, `__builtin_add_overflow` on the add 147.4 ms (+29%), checks on add and both subtractions 146.8 ms.

**Static counts:** across 51 compiled programs (examples plus benchmarks), checked Int operation sites fell from 103 to 87 (16%). In the 12 example programs alone, 33 sites became 23 (30%). Most sites that stay checked are accumulators and `== 0` loop counters.

## Adoption plan

**What to build**
1. **Keep the `Int.modulo` fast path now.** It is a small, sound runtime change. It returns `+0` for a zero remainder and still falls through to the slow path (a `RangeError` from BigInt division by zero) when the divisor is 0. A differential test against the old formula is in `tests/runtime/values.test.js`. The same fast-path pattern should be checked for `Int.divide` and the other natives that call `intDivide`.
2. **Keep the interval analysis as a Core IR pass.** It is `core::range::remove_checks`, called between `lower` and `emit`, and it adds three `BinaryOperator` variants (`IntAddUnchecked`, `IntSubtractUnchecked`, `IntMultiplyUnchecked`). Because it works on Core IR, the C and wasm backends get it too (for example, to skip `__builtin_*_overflow`). The JS emitter change is three lines. The effort left is a few days to harden it and review soundness.
3. **Before merging the pass, replace the fixed widening delay.** It is a constant of 12 rounds. The cost is proportional to rounds × program size, and chains of calls deeper than 12 lose precision (still sound). Use a worklist, or delay by the call-graph depth.

**How the pass works**
- It is an interprocedural interval analysis: parameters take the hull of all call-site arguments, and the loop argument of `Restart` is included.
- It only treats functions that are never used as values as having known call sites. Entry functions and anything in a `Printer::Function` also keep all checks.
- Guards from a single `Check` per match arm refine intervals in that arm and in the arms after it.
- Widening is followed by 3 narrowing rounds.
- `Int.modulo` with a divisor of known sign bounds its result, and `ArrayLength` is bounded to [0, 2^32-1].
- An operation is rewritten only when both operands and the result are provably inside ±(2^53-1).

**Soundness**
- Eight pass-specific tests are in `tests/range.rs`, plus an adversarial program covering BigInt arguments, functions passed as values, mutual recursion and out-of-range literals. It prints identical output to the baseline compiler.
- `cargo test` passes (454 tests) and clippy is clean.

**Risks and limits**
- Compile time grows with the number of rounds (up to 80 walks of the program).
- Additions that accumulate are never provable.
- Counters tested with `== 0` are not provable.

**Interactions with other spikes**
- **S1 and S2:** they change the call graph, so run this pass after them, or rerun it. It reasons about Core IR calls and will not see through evidence-passed calls.
- **S7:** no interaction.
- **S11:** it is where the Node loop-shape gap should be handled.
- **Native (N6):** the analysis is directly reusable. The tagged-Int overflow check can be skipped on the same proven sites, and the C data above (+29% on fib) is the cost it would remove.

## Language implications

- A 64-bit Int with overflow panic buys nothing on the JS target. As a number it is the same safe-integer check, and the measured panic variants are no faster than today's check on Bun, except fib, where dropping the type test and BigInt fallback gave 1.88x vs 3.39x. As a BigInt it is 5–13x slower than numbers on fib. In C it would cost about 29% on fib. A spec change to 64-bit Int is therefore not justified by speed.
- Loop termination written as `== 0` over an unbounded Int never bounds the counter, so its subtraction keeps the check. Writing `<= 0` (or `< 1`) gives the analysis a lower bound and lets it drop the check on the decrement. A style note, or a lint, for counting loops would help.
- Accumulating additions (`total + count`) can only be proven small if the language states a bound. An optional bounded integer type, or a NonZero-style refinement for ranges, would let the pass remove those too.
- The unbounded Int stays correct: nothing was changed to wrap or panic. Values outside the safe range stay BigInt and checked operations remain wherever the pass cannot prove the range.
- Existing quirk, not new: the checked `intMultiply` can return `-0` (for example `0 * -5`), because it does not normalize zero. The unchecked multiply behaves the same. It prints as `0`, and `Map` keys use SameValueZero, but it is worth fixing if Int identity is ever observed.

## Caveats

- The benchmark gains are specific to these programs. Only fib has Int arguments that the analysis can bound through recursion. The `int_hash` win comes mostly from the `Int.modulo` fast path, not from check removal.
- Bun is much more sensitive to the checks than Node. Node fib moved only 1.24x to 1.19x, within noise on a shared machine. Bun int_hash baseline runs had 40–55% IQR noise on some runs, so the Bun int_hash ratio comes from several runs and varies between 3.7x and 5.8x for the baseline.
- `task_fanout` on Bun shows a systematic 0.70x in this harness, even for A/A and baseline-vs-baseline runs. The full-suite table for it is not meaningful.
- I did not measure compile time of the analysis, only that the examples compile and pass. The fixed delay of 12 widening rounds and up to 80 walks could matter for large programs.
- The static site counts include the benchmark programs themselves, which are Int-heavy by design.
- The C and BigInt numbers are single-machine data points on this M2 Pro with fib only. The clang -O2 fib may be restructured by the compiler, so the +29% is indicative, not a general cost.
- No documentation was changed. `benchmarks/README.md` does not yet describe `int_variants.js` or the new pairs (`int_sum`, `int_hash`, `int_bounded`). Documentation changes need your approval first.
