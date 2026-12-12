# S8: Generics: specialization or dictionaries

Prototype: branch `spike/s8-generics`, commit `f414575`. Benchmarks are on `spike/js-perf` (`benchmarks/`).
Recommendation of the spike: **adopt-with-changes**. The verified numbers are in [synthesis.md](synthesis.md); where they differ, the synthesis wins.

## Answer

Specialization beats dictionaries where a shared function sees a polymorphic witness, or where the witness call sits in a hot loop. Array.sum is 2.2x to 3.4x faster on Bun and about 2x on Node. Array.sort with mixed key types is 15 to 20% faster. User generics (`label<T: Printable>`) and `attempt` gain only 0 to 12%, and 0 to 22%. On a single-type program the witness call is already cheap and the gain is small. The remaining gaps are intAdd (S6), generators and abort (S1 to S3), not dictionaries. Code size growth is negligible.

## Measurements (taken with two spikes running at a time)

All numbers are medians. Bun is 1.4.0 (JavaScriptCore), Node is v26.13.1 (V8). Ratio = Tero ms / hand-written JS ms. "alt" is the unmodified baseline compiler, run interleaved with the prototype in one invocation (`--tero-bin`). Timing is 21 rounds after 4 warm-up rounds for the full-suite run, and 25 rounds after 5 warm-up rounds for the targeted runs. Hand-edit runs used 25 rounds after 5 warm-up rounds. Run-to-run noise is about ±3% on programs over 40 ms. On programs under 10 ms it is up to about ±0.7 ms.

Prototype (spec) vs baseline (full-suite run):

| benchmark | engine | baseline ratio | prototype ratio | baseline/prototype speedup |
|---|---|---|---|---|
| array_sum | Bun | 6.13x | 2.82x | 2.18x |
| array_sum | Node | 0.90x | 0.46x | 1.94x |
| array_sum_mixed (Int + Float) | Bun | 6.32x | 1.85x | 3.42x |
| array_sum_mixed | Node | 1.28x | 0.65x | 1.98x |
| array_sort (Int key) | Bun | 1.64x | 1.49x | 1.10x |
| array_sort | Node | 1.95x | 1.75x | 1.11x |
| array_sort_mixed (Int, String and Float keys) | Bun | 1.02x | 0.88x | 1.16x |
| array_sort_mixed | Node | 0.91x | 0.79x | 1.15x |
| generic_label (one type) | Bun | 1.03x | 1.00x | 1.03x |
| generic_label | Node | 1.48x | 1.47x | 1.01x |
| generic_mixed (Int, String, Float, Bool) | Bun | 1.42x | 1.27x | 1.12x |
| generic_mixed | Node | 1.14x | 1.09x | 1.04x |
| fail_0 (attempt) | Bun | 56.5x | 51.7x | 1.09x |
| fail_0 | Node | 59.3x | 48.8x | 1.22x |
| fail_1 | Bun | 28.3x | 26.3x | 1.08x |
| fail_1 | Node | 54.7x | 45.5x | 1.20x |
| fail_50 | Bun | 17.8x | 17.3x | 1.03x |
| fail_50 | Node | 34.6x | 31.7x | 1.09x |

Other benchmarks (array_append, array_pipeline, decimal_sum, effects, fib, generator_pipeline, interpreter, loop, machine_events, map_set, tree, with_entry): no change, alt/tero between 0.95x and 1.13x on both engines. These programs use no generics with closed witnesses, so the differences are noise. The one exception is task_fanout on Bun, which is 0.75x (9.8 ms vs 7.4 ms). It does call Array.sum, but the slowdown stayed the same when I swapped the sum loop for three other forms. It looks like a fixed cost of about 0.7 ms from the 1.4 KB of extra runtime text. Only a small Bun run showed it; Node was unchanged.

Hand-edit bound (editing the generated JS before building the compiler prototype):
- Array.sum with only an Int specialization and a `for..of` loop gave no gain on Bun (141 ms, same as baseline) and a 2x slowdown on Node (292 ms vs 147 ms).
- An indexed loop alone, with the dictionary kept, also gave no gain: 143 ms on Bun and 302 ms on Node.
- Specialization plus an indexed loop gave 63 ms on Bun and 89 ms on Node. The array_sum gain therefore needs both changes. The Bun gap that remains (2.8x vs JS) is the `Number.isSafeInteger` check inside intAdd: plain `+` gave 43 ms.
- Specializing `attempt` on its type-name argument gave 0.85x to 0.98x of baseline time.

Output size:
- Every program grows by a constant 1,377 bytes (about 2%). This is the new runtime natives (`Array_sum$Int`, `Array_sum$Float`, `Array_sort$Int`, `Array_sort$Float`, `Array_sort$String`).
- The 22 benchmark programs show the same +1.4 KB; array_sort_mixed and generic_mixed (63,258 and 63,246 bytes) are about +1.2 KB.
- Copies of user generics add only a few hundred bytes. In `examples/`, 29 of 30 programs grew by exactly the runtime constant or less; the exception is concurrency_tasks (+2,429 bytes), which has about 1 KB of copies.
- Programs shrink when a generic original becomes unreachable and is pruned: never_values is 86 bytes smaller than the constant and pipes is 41 bytes smaller.

## Adoption plan

Build the real version as a Core IR pass; the JS emitter and runtime change only a little.

Core IR pass (`src/core/specialize.rs`, about 450 lines including a visitor):
- It runs after lowering and before emit.
- It clones a function for each distinct tuple of closed witnesses at its call sites, and substitutes the witness locals in the clone (key parts, printers, comparators, numbers).
- Cloning is bounded to 4 copies per function; beyond that the call keeps its dictionary arguments.
- It works through a worklist, so a clone's own calls specialize in turn.
- Unreachable originals are dropped and function ids renumbered.
- A visitor trait lets the same walker serve call rewriting, substitution, reachability and renumbering. The Rust IR is not JS-specific, so a C or wasm backend gets the same pass.

Changes before merging:
1. Handlers and machines with witnesses are not specialized yet. `$h0_fail_to_result` still receives a type-name argument it never uses. Specialize them the same way. This overlaps S1 (static handler resolution), so do it with S1.
2. Merge copies with identical bodies after substitution. In generic_mixed, three of the four `label` copies are textually the same (Int, String and Bool all emit as a template-literal interpolation). Deduplicating makes the bound on size tighter.
3. The runtime-side specialized natives need work:
   - Add `first_by` and the Decimal sum, and consider `Array.includes` and `index_by`, which take a Key.
   - Generate the three sort copies from one source instead of writing them by hand. JavaScriptCore shares type feedback between closures of one function, so a closure factory would not give each copy its own feedback; the copies must be separate functions.
4. Do not ship the indexed sum loop on its own, because it does nothing without specialization. Prefer the S10 loop inlining for sum and sort, which also removes the `callPlain` key call and the object decoration in sort.
5. Add Core IR unit tests for the pass and an example that checks a generic called with two witnesses.

Effort: about 2 to 3 days for the pass plus handler specialization and dedup.

Risks:
- Code size is bounded at 4x per generic function, and the examples grew only by the fixed runtime constant.
- Polymorphic recursion is capped by the copy limit.
- Witnesses that reach a call through a lambda or a handler remain dictionary-passed.

Interactions:
- S10 (known lambdas in pipelines): inlining a known key lambda into a specialized sort or sum composes with this.
- S6 (Int representation): the Bun sum gap is intAdd's safe-integer check.
- S1 and S2: specialization makes handler evidence constants visible.
- S12: tree-shaking would remove the fixed 1.4 KB runtime cost for programs that use none of the specialized natives.

## Language implications

- No spec change is needed. Specialization is an optimization over closed constraints. The closed-program property is what makes it sound: `main` provides everything, and witnesses are constants at nearly every call site.
- The generics rules already help: type-name witnesses, printers, comparators and numbers are lowered as explicit witness locals. The pass substitutes them without a type system hook.
- Dictionaries are still needed where a witness is not closed (a lambda argument, a higher-rank use, or past the copy bound). A native backend should keep the dictionary calling convention as the fallback, not remove it.
- Native relevance: in C or wasm there is no JIT to inline a witness call, so specializing on the closed witness should matter more than it does on JS engines. The pass is IR-level, so it carries over.

## Caveats

- The prototype is a measurement prototype that also passes the suite. `cargo test --release` passes: 442 unit tests plus 4 example tests. I did not add a dedicated test for the specialization pass.
- The array_sum gain needs both specialization and an indexed loop. With a `for..of` loop only, specialization gave no gain on Bun and was 2x slower on Node. The Node regression looks like a V8 quirk of the loop with a heap-number accumulator, and I did not root-cause it. Read the array_sum result as specialization plus loop form together, not specialization alone.
- Single-type programs gain little: generic_label is within 3%, and array_sort with one key type gains about 10%. The gains in the mixed benchmarks come from separating the feedback of one shared runtime function across several witnesses. The hand-written JS is also generic in generic_mixed (one `label` using template literals), so the comparison there is a fair one.
- Fail and `attempt` improve only 3 to 22%; the 17x to 50x gap to hand-written JS is generators, markers and the abort throw, which this spike does not touch (S1 to S3).
- task_fanout on Bun is about 0.7 ms (about 25%) slower with the prototype. It is an unchanged program that uses Array.sum, and the slowdown was the same with three different sum loops. I did not isolate the cause; it may be a startup cost of the larger runtime.
- I did not measure specialization of handlers or machines, or of Key-constrained natives (`Array.includes`, `index_by`, `first_by`).
- The examples size check used the 30 `.tero` files in `examples/`. The three project directories (`invoice_sync`, `layers`, `report`) gave identical output sizes for both compilers, so I excluded them and made no claim about them.
- The earlier interrupted attempt left three benchmark pairs (array_sort, array_sum, generic_label). I kept them, added three mixed-type pairs (array_sort_mixed, array_sum_mixed, generic_mixed), and committed them with the prototype. Scratch files were deleted. `benchmarks/baseline.json` was not updated.
