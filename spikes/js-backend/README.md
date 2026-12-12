# JS backend performance spikes

Date: 2026-12-12. Machine: M2 Pro, 10 cores, 16 GB. Bun 1.4.0 (JavaScriptCore) and Node 26.13.1 (V8).

Each spike answers one question with a ratio: Tero time ÷ the time of comparable hand-written JS (same behaviour, same loading, strict mode on both sides). 1.0× means the same speed. A synthesis measured every claim again, one build and one benchmark at a time. The numbers on this page are those verified numbers.

| File | Content |
|---|---|
| [plan.md](plan.md) | The spike plan (Part A) and the native memory plan (Part B) |
| [synthesis.md](synthesis.md) | Verified measurements, rejected claims, adoption order |
| `s0-…` to `s12-…` | One report per spike, with its branch and commit |

Prototypes stay on their `spike/*` branches. The benchmark suite is `benchmarks/` on `spike/js-perf`.

## Where the time goes today

Every function with `needs` or a `with` compiles to a JS generator, and every effect operation goes through `yield*` and a handler object. This makes effect code 19–80× slower than comparable JS. The other costs (Int checks, data layout, generics, tail calls) are small next to it.

## Findings

| Spike | Finding | Bun before → after | Node before → after | Verdict |
|---|---|---|---|---|
| S1+S2 static handlers and waiting analysis | The compiler can find the handler behind most operations, call it directly, and drop generators where nothing waits | effects 43.7× → 2.5×; Fail 0% 58.5× → 2.4×; `with` entry 28.2× → 0.8× | effects 29.1× → 2.6×; Fail 0% 61.5× → 1.3×; `with` entry 79.2× → 1.6× | Adopt. It does not yet resolve handlers with `needs`, setup or `finally`, or host handlers |
| S3 abort | A labelled `break` is fastest when the `abort` and its `with` are in one function. A thrown object made once is the general fallback | break at 50% failures: 0.13× | break at 50%: 0.29×; preallocated throw 2.4× → 1.2× | Adopt after S1+S2 |
| S4 handler classes | A JS class per handler makes a `with` cheap where S1 can't resolve the handler | `with` entry 3× faster | `with` entry 9–10× faster | Adopt as the fallback |
| S5 waiting strategy | Generators, async/await and state machines run at about the same speed. Only state machines remove the stack limit (45× faster at depth 3000), but they are slower on machine events. A faster task queue helps on Node only | no gain from the queue | Task fan-out 3× faster with the queue | Keep generators on JS. Use state machines for native |
| S6 Int | The safe-integer check costs a lot on Bun and little on V8. A number fast path in `Int.modulo` is the big win. Range analysis helps `fib` but can't prove running totals small | hash 5.3× → 1.0×; fib 3.3× → 2.2× | hash 2.7× → 1.7×; fib no change | Adopt the fast path now and range analysis last |
| S7 data layout | One JS class per field shape, with generated equality and hashing. One class per variant is worse (2.7× slower on V8) | record equality 7.1× → 3.3× | record equality 26.4× → 6.3×; tree 18% slower | Adopt, after checking the tree slowdown |
| S8 generics | One copy of a generic function per type removes witness calls | `Array.sum` 4.4× → 2.0× | `Array.sum` 0.9× → 0.5× | Adopt, merged with S1's specialization |
| S9 in-place updates | When `[...xs, v]` or `#{...m, k: v}` is the last use of the old value, update in place. O(n²) becomes O(n) | 1M appends 400× faster (1.35× a push loop); Map building 25.8× → 12.9× | 50× faster (1.48×); 9.9× → 7.1× | Adopt on a shared last-use analysis |
| S10 inline lambdas | A known pure lambda passed to `Array.map`, `filter`, `reduce`, `some`, `every` or `find` becomes a plain loop | pipeline 6.5× → 3.8×; search 5.8× → 1.4× | pipeline 2.1× → 1.4×; search 1.3× → 0.3× | Adopt. Extend to named functions |
| S11 tail calls | Functions that end in calls to each other merge into one loop. All tail calls become stack-safe at the speed of a hand loop. Trampolines (12–64× slower) and strict-mode `return f(…)` (Bun only) are rejected | 1.0× a hand loop | 1.04× | Adopt |
| S12 output tooling | A pass after the emitter removes unused runtime code and minifies. A JS syntax tree is not needed for size. Source maps need spans in the Core IR | hello world 59 KB → 3 KB; full example 70 KB → 13 KB | same | Adopt behind a release flag |

## Claims that did not hold

- **The benchmark suite has a bias on Bun.** The second program loaded runs up to 30% faster, whatever its code. Because of this, S8's Task slowdown is rejected, S5's queue gain is rejected on Bun, and S3's "sentinel costs 3–4× at 0% failures" was not reproduced.
- **S1 doesn't change real programs yet.** The full example compiles to the same output, because its handlers have `needs`, setup or `finally`.
- **The last 2.5× on effects is not explained.** S1 blamed the Int checks, but S6 can't remove them on running totals.

## What we can do with them

1. **Fix the benchmark suite.** Load each version in its own process, and add a run of the compiler against an identical copy of itself. Gate: that run must stay within ±5%. Half a day.
2. **Fixes inside the runtime only:** the `Int.modulo` fast path, one preallocated thrown object, one lookup per Map insert, and a head-index task queue. 1–2 days.
3. **A shared Core IR base:** one visitor and one last-use analysis. S1, S8, S9, S10 and native reference counting build on it.
4. **One specialization step:** S8, then S1 (extended to handlers with `needs`, setup and `finally`), then S2. This is the main win. 1–2 weeks.
5. S11 tail groups.
6. S3 abort forms.
7. S10 inlining, extended to named functions.
8. S9 in-place updates.
9. S6 range analysis.
10. S7 data classes and S4 handler classes in the emitter.
11. S12 minifying, behind a release flag.
12. S5 state machines, for the native backend only.

Pass order: lower → specialize witnesses → resolve handlers and waiting → inline traversals → tail groups → ownership → range → emit → shake and minify.

## Native relevance

Most of these are Core IR passes, so the C and wasm backends get them too. S9's last-use analysis is the analysis Perceus reference counting needs. S5's state machines are the native design for waiting. S4's handler classes, S7's JS class layout, the preallocated throw and S12 are for JS only.

## Spec implications (no spec change is needed for any gain)

- The optimizations depend on M2 (a lambda can't refer to itself) and M5 (no identity). Neither is written in the spec yet.
- The spec can promise stack-safe tail calls, except inside a `with` whose handler aborts or has `finally`.
- On JS, deep non-tail recursion in functions with `needs` stays limited by the engine's stack.
- `[...xs, v]` is O(1) only when `xs` is not used again.