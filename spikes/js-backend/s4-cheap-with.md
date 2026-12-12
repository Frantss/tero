# S4: Cheap `with`

Prototype: branch `spike/s4-cheap-with`, commit `939bcfb`. Benchmarks are on `spike/js-perf` (`benchmarks/`).
Recommendation of the spike: **adopt-with-changes**. The verified numbers are in [synthesis.md](synthesis.md); where they differ, the synthesis wins.

## Answer

The baseline already had most of S4: no marker unless the handler aborts, fixed-shape evidence at known with-sites, and no try/finally without finally or abort. What made `with` slow was building a handler object whose operations are generator-method closures on every entry (about 250-590 ns). Emitting each handler as a JS class (operations on the prototype, captured values as fields, one shared instance when nothing is captured) makes a `with` entry 2.5-3.2x faster on Bun and about 9x faster on V8. with_static goes from 65x to 20x on Bun and from 216x to 22x on V8. The remaining gap is generator machinery (S2), not `with`.

## Measurements (taken with two spikes running at a time)

Tero time / hand-written JS, interleaved in one process against the baseline binary (--tero-bin), median of 12-15 rounds after 3 warm-up rounds. Bun 1.4.0 (JSC), Node 26.13.1 (V8).

with_static (parameterless handler, 1M entries): Bun 64-68x -> 20.1-20.8x (3.1-3.2x faster); Node 216-234x -> 21.8-23.3x (9.5-9.9x faster). Output 60627 -> 60727 B.
with_entry (handler with one parameter): Bun 27-31x -> 9.5-10.8x (2.5-2.8x faster); Node 80-82x -> 9.2-9.6x (8.6-8.8x faster). Output 60769 -> 60914 B.
with_abort (marker plus try/catch, no throw): Bun 23.1-23.6x -> 24.6-25.0x (neutral); Node 8.2-8.8x -> 8.0-8.3x (neutral). Output 61871 -> 62060 B.
effects (10M performs on a singleton handler): Bun 35.6-40.8x -> 36.4-43.9x (0.82-1.12x, noise); Node 28.8x -> 29.0x.
Other 14 benchmarks, both engines: speedup 0.94-1.09x, output +0 to +96 B.

Noise check: for task_fanout the generated JS is byte-identical for both compilers, yet Bun showed 0.67-0.72x in repeated runs. So the harness has a position bias of up to about 30% on Bun for programs under 15 ms. Node noise is about 5%. Only the with_static and with_entry gains are well above the noise.

Hand-edit bounds (ms for 1M entries; hand-written JS is 4.2 on Bun, 2.6 on Node):
- with_static baseline 263 Bun / 585 Node.
- Hoisted instance and constant evidence: 50 / 43.
- Hoisted instance only: 54 / 44.
- Factory as a plain function, instance still built per entry: 248 / 565 (no gain, so the factory generator is not the cost).
- Instance reuse plus all functions and operations plain (S2 bound): 5.8 / 11.4, close to the JS time.
- with_entry baseline 285 / 606; class with fields 84 / 70; class with a plain factory 64 / 55; shared function plus fields object 81 / 69.
- with_abort baseline 97 / 93; marker allocation removed 92 / 81 (the marker is only about 5-13%); all plain with a real marker and try/catch 17 / 15.
- Replacing `extend` with Object.assign or Object.create chains in fail_0: within +/-20% noise, no clear win.

## Adoption plan

Build it in the JS emitter only (src/js/emitter.rs, names.rs); no Core IR change is needed. The prototype is already there. It runs a probe emission of the operations and finally block to find which handler-level locals they read, makes those fields, and emits `class $hN_name$Handler` plus a module-level singleton when there are no fields. Setup statements still run in the generator factory, so effects in setup keep working. Changes before merging: (1) a handler operation named `constructor` breaks the class form, so rename it or fall back to an object literal for that handler; (2) add emitter tests for a stateful handler with finally and for an aborting handler, plus an example that exercises a handler with captured setup; (3) replace the probe pass with an explicit free-variable walk if the probe feels hacky. Effort: about half a day for the hardening. Risks: handlers whose state is only in the closure now need field plumbing, and any runtime code that spreads or enumerates a handler object would break (none found; the runtime only reads `$finally` and calls operations as members). Interactions: S1 will inline or specialize known handlers and make much of this moot where it applies, but this stays the fallback for unknown handlers. S2 is needed to close the remaining gap, since the plain bound is 5.8 ms against 50 ms with generators. S3 changes how aborts are emitted but not the handler layout. For native, the same split (static handler code plus a small per-entry state record) maps directly to a handler vtable plus a state struct.

## Language implications

- Handler operations are called only as members of the evidence object, so `this` can carry handler state. If the language ever lets an operation be passed as a first-class value, the class layout needs bound functions.
- Operation names become class method names in JS output, so `constructor` (and possibly `__proto__`) must be handled by the emitter.
- Handler state is immutable captured values, which is why fields on a shared prototype work. Mutable handler state would break the singleton reuse and the memory contract (M1).

## Caveats

- `cargo test` passes (442 unit tests, 4 example tests). I updated one emitter text assertion (handler_factory_emits_setup_operations_and_finally) for the new class shape.
- Bun noise is high. The baseline-versus-prototype `effects` ratio swung between 0.82x and 1.12x, and byte-identical task_fanout showed 0.7x. Treat Bun deltas under about 30% on programs under 15 ms as noise. The with_static and with_entry gains are far above that.
- Most of the baseline's per-entry cost is already the closure creation, not the marker, the try/catch or the evidence object. The marker is only about 5-13% of with_abort, and `extend` replacements made no measurable difference, so I did not change them.
- `extend` (spread with a computed key) is still emitted where the evidence set is not statically known (inside effect-polymorphic code like std `attempt`). Removing it was not tested end to end because the key depends on a runtime type witness.
- The benchmarks/baseline.json was not regenerated; run --compare against it still reflects the earlier compiler.
- The bundled runtime is about 60 KB per program, so the +100 B size change is invisible. Handler classes add a few lines per handler.
