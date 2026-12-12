# S7: Data representation and matching

Prototype: branch `spike/s7-data-match`, commit `a618aa1`. Benchmarks are on `spike/js-perf` (`benchmarks/`).
Recommendation of the spike: **adopt-with-changes**. The verified numbers are in [synthesis.md](synthesis.md); where they differ, the synthesis wins.

## Answer

Best layout: one JS class per field-name shape, with the tag stored as an ordinary field, generated $equals/$hash methods, and == on user-declared record and variant types calling a.$equals(b) directly. This cuts record_equality from 6.9x to 2.8x of JS on Bun and from 25.9x to 6.2x on Node. A class per variant (the plan's proposal) is a loss: the interpreter is 2.7x slower on V8 because tag reads become megamorphic, and about 7% slower on JSC. Switch or decision-tree matching adds only about 5-13% (hand-edited bound), because the baseline already omits the test on the last exhaustive arm and its matches already run at 1.05-1.4x of JS.

## Measurements (taken with two spikes running at a time)

Method: cold = fresh process per sample, one variant per process, interleaved against the baseline binary (--tero-bin), median of 11 samples (new run.js --cold flag). Ratio = Tero ms / JS ms. All outputs identical to JS. Noise about +-3% on small programs.

COLD, baseline -> prototype ratio (Bun | Node):
- record_equality 6.92x -> 2.79x | 25.86x -> 6.25x
- record_keys 13.20x -> 8.68x | 8.56x -> 3.96x
- map_set 19.55x -> 17.36x | 11.02x -> 10.05x
- interpreter 1.22x -> 1.27x | 1.08x -> 1.08x
- wide_match 1.18x -> 1.21x | 1.39x -> 1.39x
- tree 1.30x -> 1.26x | 0.95x -> 1.13x (V8: class allocation costs about +19% on this allocation-heavy program)
- The other 12 benchmarks are unchanged (prototype time / baseline time 0.96-1.03). machine_events looked faster (0.91 Bun, 0.83 Node), not investigated.

WARM (README protocol: repeated runs in one process, 15 rounds after 3 warm-up):
- Node matches cold, except tree 0.97x -> 0.77x.
- Bun interpreter 1.05x -> 3.18x and wide_match 1.17x -> 1.38x are a measurement artifact: the classes are redefined on every run, which defeats JSC's compiled code. Cold shows no change.
- This artifact applies to any class-based output measured with the README protocol.

Class per variant (interpreter): V8 32.4 ms baseline vs 87 ms (cold), 29.3 vs 84.2 ms (warm); JSC 42.6 vs 45.4 ms cold.

Hand-edited switch/decision tree vs class output, cold, including about 20 ms of runtime start-up:
- interpreter: 43.0 -> 40.0 ms (Bun), 32.7 -> 30.6 ms (Node)
- wide_match: 32.1 -> 29.7 ms (Bun), 29.4 -> 27.7 ms (Node)

Hand-edited fully typed equality on record_equality (V8, cold): baseline 311 ms, generic class $equals 186 ms, typed 70 ms. On JSC: 142, 77 and 59 ms.

Output size: +0.2 to +10 KB per program (the +10 KB is on the pattern-heavy ones), about 0.3-17% over the 60 KB runtime.

## Adoption plan

Layer: JS emitter plus a small Core IR change; no runtime redesign.

1. Keep the prototype: one class per field-name shape (variants carry $tag as a constructor field), generated $equals/$hash. Hashes match the generic runtime hash, so runtime-built plain objects still work in Maps.
2. Equality::Data is a new Core IR equality kind, chosen in lowering for user-declared Record/Sum types (Project/Standalone modules only). The C and wasm backends can map it to a generated per-type equality function.
3. Make equality typed. Today a nested field uses a guarded dynamic call (this.f.$equals !== undefined ? ... : equals(...)). Giving the emitter each field's static type would allow a direct nested $equals and a plain === for primitive fields. The hand-edited bound for this is V8 186 -> 70 ms, JSC 77 -> 59 ms.
4. Allocation hybrid, to be measured: V8's `new Class` costs about +19% on allocation-heavy code such as tree. Option: use plain object literals for types that are never compared with == or used as Map or Set keys, and classes only for the rest.
5. Hashing: fast-path int hashing is already in. The remaining record_keys gap is the persistent map itself (S9).
6. Decision-tree/switch compile: low priority (5-13% at best, often a few ms). Do it when the Core IR match pass is built for native, because the same tree helps C and wasm. The JS emitter can then emit `switch` on $tag. The last arm without a test already exists.
7. Effort: typed equality about 1-2 days, hybrid allocation about 1 day, decision trees about 3-5 days. Main risk: std values built by runtime natives are plain objects (Option, Result, host errors), so equality on std types must stay generic. Interaction with S1/S2: none. Interaction with S9: Map or Set keys go through $hash, which this spike already speeds up (record_keys 2.1-2.6x faster than baseline).
8. Native: classes map to tagged heap blocks. Equality::Data and per-type hash/eq correspond to generated drop and equality functions, and the small-int tag is the block header tag.

## Language implications

- Record and variant identity must stay structural. The generated $equals relies on the same field names meaning the same shape, and a record type must never be compared with another type of the same field names.
- Runtime-built values (Option, Result, host errors, task results) are plain objects. They compare and hash correctly via the generic path only because the class hash is defined to equal the generic object hash. Any new language feature that adds data kinds must keep that equivalence.
- No spec change needed. This spike confirms M1 (values never change) is what makes generated equality and hashing safe to cache. Record update lowers to a full record construction, which keeps every user record an instance of a known class.

## Caveats

- Matching: only hand-edited switch/decision trees were measured, not compiler-generated ones. The bound is about 5-13% on V8 and 4-5% on JSC, and might be smaller after a compiler pass.
- The README protocol (repeated runs in one process) penalizes class-based output on JSC, up to 3x on allocation-heavy code, because classes are redefined each run. I added `--cold` to benchmarks/run.js for a single-run view; I did not change README.md (docs need approval), so the flag is documented only in run.js usage. Decide which mode is the official one.
- The Tero-side numbers include runtime start-up (about 20-25 ms in cold mode), which dominates the small programs. Absolute gaps to JS on tree, interpreter and wide_match are mostly that fixed cost.
- tree on V8 cold is 19% slower with classes (1.13x vs 0.95x of JS), and a repeated-run (warm) V8 measurement shows it faster (0.77x vs 0.97x). Treat this as unresolved. The hybrid allocation idea would address it but is not built.
- The new benchmarks record_equality, record_keys and wide_match are in benchmarks/programs. record_keys' JS side uses string keys with a native Map, the usual hand-written way. wide_match prints '0 0' as its result because the program ends with Reset; the work is still done.
- Equality::Data excludes std types, so Option/Result equality still uses the generic equals. A user type built by a host handler would crash on .$equals; none exists today.
- Verification: cargo test passes, 442 unit and 4 example tests. 3 asserts that encoded the old object-literal output were updated. machine_events variation was not investigated. All runs used CARGO_BUILD_JOBS=4 and one benchmark process at a time; scratch files are deleted.
