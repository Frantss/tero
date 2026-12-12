# S9: Collections updated in place

Prototype: branch `spike/s9-in-place`, commit `70aa9ef`. Benchmarks are on `spike/js-perf` (`benchmarks/`).
Recommendation of the spike: **adopt-with-changes**. The verified numbers are in [synthesis.md](synthesis.md); where they differ, the synthesis wins.

## Answer

Yes. A Core IR pass (src/core/ownership.rs) makes `[...xs, v]`, `#{...m, k: v}` and `#[...s, v]` mutate in place when the source collection is uniquely held and the update is its last use. Spread-append goes from O(n²) to O(n): 1M appends take 4.7 ms on Bun and 14.9 ms on Node, which is 1.32x and 1.54x of a hand-written push loop. The old compiler cannot finish that program (about 5e11 element copies). Map and Set building gains less (1.4–2x), because the persistent hash trie's own cost remains. A persistent vector (RRB-style) is sound with no analysis. In a standalone microbenchmark its append is about 12x slower than in-place push, and it would replace plain JS arrays across the runtime.

## Measurements (taken with two spikes running at a time)

All numbers are medians. The A/B was interleaved in one `benchmarks/run.js --tero-bin <baseline>` invocation, with 10–30 rounds and 3–5 warm-ups. In the tables, "prototype" is target/release/tero and "baseline" is tero-baseline. Output was identical to the JS side in every run.

Bun (JavaScriptCore), 15 rounds:
| benchmark | prototype ms | baseline ms | JS ms | prototype ratio | baseline ratio | baseline/prototype |
| array_append (2000 appends x 100; JS copies too) | 1.21 | 480.1 | 479.4 | 0.00x | 1.00x | 396x |
| array_reduce_append (20k `[...items, k]` in reduce; JS copies too) | 0.60 | 392.0 | 391.7 | 0.00x | 1.00x | 650x |
| map_set (100k Map inserts and 100k Set inserts via spread; JS uses native Map and Set) | 71.1 | 140.1 | 5.74 | 12.40x | 24.42x | 1.97x |

Node (V8), 15 rounds:
| array_append | 3.94 | 222.2 | 221.7 | 0.02x | 1.00x | 56x |
| array_reduce_append | 1.97 | 234.5 | 231.0 | 0.01x | 1.02x | 119x |
| map_set | 76.0 | 104.1 | 10.3 | 7.37x | 10.09x | 1.37x |

New benchmark array_build_1m (1M spread appends in Tero; JS is a plain push loop; the baseline cannot finish it, so it has no alt column):
| engine | prototype ms | JS ms | ratio |
| Bun | 4.70 | 3.56 | 1.32x |
| Node | 14.9 | 9.65 | 1.54x |

The array ratios of 0.00x to 0.02x only mean the JS side copies on every append, as the benchmark rules require. A push-loop JS would be faster than the copying one. Against a push loop, Tero's ratio is the 1.32x and 1.54x above.

Noise: the per-round min and max of the interleaved runs were within about 10% of the median on the large benchmarks, and 20–30% on map_set. The hand-edited bounds before the compiler work were consistent with the compiler results: array_append 472 to 1.2 ms on Bun and 203 to 3.6 ms on Node, and map_set 128 to 70 ms on Bun and 105 to 78 ms on Node.

Map split (hand-edited JS, 15 rounds, Bun and Node):
- Baseline: 128 ms and 105 ms.
- Runtime change that replaces the second lookup in `mapInsert` (it only counts a replaced key), with no in-place use: 119 ms and 92 ms. That is 7–12% and has nothing to do with in-place.
- In place: 70 ms and 78 ms.
- A bit-trick `popcount` instead of the loop gives another 8–15% (62 ms and 62 ms). That is not part of the commit.
- The HAMT stays 7–12x of the native JS Map.

Persistent vector microbenchmark (a scratch tail-and-trie vector, append only; deleted after use):
| case | Bun | Node |
| 20k appends with spread | 338 ms | 230 ms |
| 20k appends with the vector | 0.81 ms | 0.75 ms |
| 1M appends with the vector | 44.9 ms | 43.4 ms |
| 1M `push` | 3.7 ms | 5.5 ms |
| 1M random get, array vs vector | 7.3 vs 7.9 ms | 6.9 vs 15.5 ms |

Regression check of the other 14 benchmarks on both engines: baseline/prototype is 0.98–1.01x everywhere. The exceptions are `effects` (0.85x in the first run; flipped to 1.17x when repeated, so it is noise) and `task_fanout` on Bun (0.70x). A control run that compares the prototype binary against an identical copy of itself shows the same 0.70x, so that is a harness position bias and not a real slowdown. The Tero output for task_fanout differs from the baseline's only in unused map code.

Output size: +1.5 KB of runtime (about +2.5% of the 61 KB) on every program. Programs that use in-place updates get slightly shorter code, because `(a.push(x), a)` replaces a spread. map_set grows because of its copies of the seed collections.

## Adoption plan

What to build for real:
1. Keep the Core IR pass (src/core/ownership.rs, about 600 lines with the walkers). It is backend-independent. It rewrites the IR with `OwnedSpread` markers and `Copy` values, and the JS emitter only prints them. The native backend can use the same markers: a Perceus-style uniqueness test plus reuse replaces the static "owned parameter" convention.
2. Replace the prototype's hand-rolled use walker with one shared use/def visitor over Core IR. The native drop insertion needs the same last-use data, so write it once. Also replace the string names in `BORROWING_NATIVES` with a per-native `borrows` flag on the native declaration in the library.
3. The pass has three parts, and the third is a design choice:
   - A per-local use classification (Borrow, Consume, Escape) with a positional rule: an update runs in place only when every other use of the source is an earlier borrow, or sits in an earlier match arm that ends in a result or restart, or sits in a later arm after which no `Check` can fall through. The pass handles fall-through of arms with guards.
   - An ownership convention for parameters: a parameter of a function that is only called directly is "owned" (consumed) only if the function updates it in place at its last use. Every call and restart site then passes a unique value, or the compiler inserts a `Copy`. This never costs more than the one spread copy the callee made before.
   - A special case for `Array.reduce`: a lambda used only there, whose accumulator is updated in place and whose result is a fresh collection, gets an owned accumulator, and the seed is copied once.
4. Runtime: trie nodes in `PersistentMap` carry an owner token (a Clojure-transient scheme). `mapInsertOwned` mutates only nodes stamped with the map's own token, and every persistent operation and `mapCopy` clears the token. Sets use the same code through their map. Also keep the replaced-key flag that removes the duplicate lookup in `mapInsert`; it is a free 7–12% on its own.
5. Effort: about 1–2 days to harden. Needed work, in order:
   - Add tests that combine the pass with effects (`Abort`, `Provide` bodies, waiting functions, machines).
   - Handle a collection stored in a record or variant field and then updated.
   - Treat `Match` results and `Call` results as unique where the callee returns a fresh value (a "returns fresh" inference), so more lambdas qualify.
   - Add borrow inference for user functions so passing a collection to a read-only user function does not count as an escape. Today it does, so such a collection loses in-place updates.
   - Make the whole pass and its `Copy` insertion fixpoint deterministic and cheap on large programs.
6. Risks:
   - Soundness depends on the whitelist of borrowing natives and on the positional rule. `Map.remove` and `Set.remove` can return their argument and are deliberately not in the whitelist. Any new native must be classified.
   - The fresh-local ids for copies start at u32::MAX/2 to avoid clashing with the lowerer's ids. Take them from the lowerer in the real version.
   - A parameter owned for one branch makes callers copy on the other branches too (never worse than one copy of the old behaviour).
   - Handlers and machine bodies are rewritten for their call sites only (no owned parameters inside).
7. Interactions:
   - S1 and S2 (static handlers, waiting analysis) are independent. S1 makes more functions direct-only, so more parameters can become owned.
   - S10 (inlining known lambdas into loops) removes the need for the `Array.reduce` special case, because the accumulator becomes a loop variable.
   - S7 (data representation) changes record layout, not collections. S8 (specialization) would let owned parameters work for generic `T`.
8. Native relevance: the use analysis and the Copy-or-pass rule are the same ones that Perceus reuse needs. In C the "owner token" is the reference count of 1. The RRB vector and the HAMT with in-place update when unique are exactly the planned native collections.

## Language implications

- The language already allows this optimization: values are immutable and there is no way to observe identity, so replacing a copy with a mutation is invisible. No syntax or semantics change.
- Update syntax is the optimization hook: the compiler recognizes `[...xs, a, b]`, `#{...m, k: v}` and `#[...s, v]` only when the spread is the first element. Updates written another way (`[a, ...xs]`, two spreads, `Map.remove`) stay copying. Library docs or style guidance should say that spread-first append is the O(1) idiom, and a library `Array.append` and `Map.insert` could be added as a convenience that lowers to the same form.
- Programs get a quiet performance cliff: if the old value is used again after the update, or passed to a function that is not known to read only, the update copies. The spec's `reduce` idiom is fast only when the lambda is a literal or a known function and the accumulator is not captured.
- The memory contract M1-M10 is not weakened: in-place mutation only happens on values that have no other reference, which is the same condition native reference-count reuse needs.
- A guaranteed O(1) append could be offered as a language rule only if the optimization were guaranteed. A persistent vector would give that guarantee at about 12x the cost of the fast path; the analysis cannot promise it.

## Caveats

- Prototype quality. Sound for the cases tested, but not proven: the example `examples/in_place_updates.tero` checks sharing through function parameters, tail recursion, a match with a `when` guard that falls through, map and set persistence, reduce seeds that stay in use, and reduce with a captured seed. The output equals the baseline compiler's output on Bun and Node. cargo test passes (442 unit tests and the examples test with the new example). No tests combine the pass with effects, `Abort`, or machine bodies.
- Not every update qualifies: results of `match` or of calls are not treated as fresh, so a reduce lambda that returns a match result keeps copying. Only literals, copies and in-place updates count as unique.
- Parameters passed to a user function count as an escape (no borrow inference for user functions), so a collection that is passed to any such function loses in-place updates for later updates.
- The array benchmarks' 0.00x to 0.02x ratios compare against a JS that copies on each append, which the benchmark rules require; a push-loop JS would be the fair 'hand-written JS' for Array building and is only compared in array_build_1m.
- array_build_1m cannot run on the baseline compiler (quadratic), so running `run.js --tero-bin <baseline>` with all benchmarks would hang on it. Use `--only` for A/B. benchmarks/baseline.json and benchmarks/README.md were not updated, because documentation changes need approval. The new programs are array_build_1m and array_reduce_append.
- The persistent-vector numbers come from a throwaway microbenchmark (tail-and-trie vector with path copying, no RRB concat or slice), not from a compiler prototype. It bounds the cost: append about 12x slower than push on Bun, random read 2x slower on Node. An RRB vector would also need Array.take, drop and spread-concat support.
- Map and Set gain only 1.4-2x. They stay 7-12x the native JS Map: the trie itself (generic hash, equals, allocation) dominates. A bit-trick popcount gives another 8-15%, and that is a separate change.
- Machine noise: another spike ran at the same time, so the individual runs vary by 10-30% on the 5-70 ms benchmarks. The ordering bias in `run.js` (a first variant can look slower; seen on task_fanout on Bun) is a harness issue to fix by rotating more.
- The baseline-ratio rows for the benchmarks in the table were taken before a final soundness fix (Map or Set literals made only of spreads can return one of their sources, so they are no longer marked unique). That fix does not change any benchmark's emitted code.
