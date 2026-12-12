# S5: Strategy for code that waits

Prototype: branch `spike/s5-waiting-strategy`, commit `b0dc81e`. Benchmarks are on `spike/js-perf` (`benchmarks/`).
Recommendation of the spike: **adopt-with-changes**. The verified numbers are in [synthesis.md](synthesis.md); where they differ, the synthesis wins.

## Answer

On the JS backend the waiting mechanism barely moves throughput. Generators, async/await and hand-lowered state machines (SM: a frame stack plus a driver loop) land within about ±30% of each other, or about 2× in a few cells. The 7–46× gap to hand-written JS is the shared runtime (Fiber, Wait, Signal, handler objects), which all three schemes carry. The mechanism decides two other things. Nested `yield*` costs O(depth) per resume and overflows the stack at about 3.3k–12k frames. SM resumes in O(1) and survived at least 13M frames; at depth 3000 SM and async ran about 45× faster than generators. SM is within 1.2× of the best option in about 5 of 8 timing cells. The misses are Bun machine_events (1.6×) and Bun task_fanout (1.5×). A head-index ready queue instead of Array.shift gives 1.5–2.3× on fan-out with no strategy change.

## Measurements (taken with two spikes running at a time)

Setup: Bun 1.4.0 (JSC) and Node v26.13.1 (V8), M2 Pro. Every variant plus the hand-written JS ran interleaved in one process through benchmarks/measure.js (same strict-mode new Function loader; the time includes runtime start-up). 25 rounds after 5 warm-up; values are medians. Ratio = variant ms ÷ hand-written JS ms.
Variants: a = baseline compiler output (generators + scheduler, today). queue = a with a head-index ready queue (the only change). async = async/await on a Promise-based scheduler, produced by a text transform of the generated JS and runtime. sm = hand-lowered state-machine frames with a driver loop. async and sm are hand-edited bounds, not compiler output.
Noise: another spike and the user's own work shared the machine. Spread (max−min over median) was 36–86% on Bun fan-out, 23–51% on Bun pipeline and machine, 10–34% on Node pipeline and machine, and up to 198% on Bun task_sleeping. Differences under about 1.3× are not reliable.
Workload sizes: the existing benchmarks use 20k tasks, a 300k-item pipeline and 1M machine events, not the plan's 10k / 1M / 100k. New programs: deep_walk (depth 3000, two yields per level), deep_once (depth 3000, one wait at the bottom) and task_sleeping (10k tasks each sleeping 1 ms).

Ratio vs JS (JS ms in brackets):
task_fanout. Bun [0.93 ms]: a 11.6, queue 7.1, async 7.6, sm 10.8. Node [2.18 ms]: a 20.6, queue 9.1, async 10.1, sm 9.4.
generator_pipeline. Bun [3.80 ms]: a 42.3, queue 44.0, async 46.1, sm 42.5. Node [8.11 ms]: a 29.6, queue 30.3, async 19.1, sm 20.5.
machine_events. Bun [8.17 ms]: a 24.9, queue 25.1, async 42.3, sm 40.9. Node [5.90 ms]: a 46.0, queue 45.8, async 63.5, sm 55.6.
deep_walk. Bun [133 ms]: a 1.42, queue 1.42, async 0.03, sm 0.03. Node [212 ms]: a 1.43, queue 1.43, async 0.03, sm 0.03. In absolute terms, Bun a ≈ 188 ms and async/sm ≈ 4.4 ms; Node a ≈ 303 ms and async/sm ≈ 6–7 ms.
deep_once. Bun [0.41 ms]: a 1.31, async 0.70, sm 1.18. Node [0.37 ms]: a 1.66, async 1.15, sm 1.91. This is mostly start-up, so it is noisy.
task_sleeping. Bun [3.0 ms]: a 5.6, queue 4.4, async 3.9, sm 3.3. Node [4.5 ms]: a 5.7, queue 5.7, async 8.1 (spread 185%), sm 3.3. Timers dominate here.

Stack depth, deepest working depth for a non-tail `needs` recursion with one wait at the bottom (bisected to about 5%):
Bun: a 12000, async 14800, sm at least 13.1M, hand-written JS generators 14400.
Node: a 3300, async 5400, sm at least 13.1M, JS 4400.
The hand-written JS also overflows, so generators do not overflow earlier than comparable JS; SM is unbounded.

Peak RSS in MB (median of 7 fresh processes, cold, one run each; empty runtime = 16.3 on Bun and 51.2 on Node):
task_fanout. Bun: a 56.4, queue 56.4, async 59.5, sm 51.9, JS 28.8. Node: a 89.0, queue 92.6, async 96.9, sm 89.2, JS 65.8.
generator_pipeline. Bun: a 51.6, async 43.3, sm 44.7, JS 35.3. Node: a 65.0, async 63.5, sm 64.8, JS 58.0.
machine_events. Bun: a 49.3, async 43.5, sm 42.6, JS 33.8. Node: a 64.8, async 65.1, sm 62.6, JS 57.4.
task_sleeping (10k suspended tasks). Bun: a 60.7, async 57.7, sm 49.0, JS 33.1. Node: a 102.7, async 120.7, sm 92.1, JS 70.2.
deep_walk. Bun: a 46.3, async 36.7, sm 37.6. Node: a 62.1, async 57.3, sm 63.3.
Per fiber that is about 1–2 KB for every scheme (20k fibers add 36–40 MB over the empty runtime). The fiber object and scheduler dominate; the coroutine itself does not.

Output size: tero output 60.6–63.7 KB. async is 3.5 KB smaller (generator syntax gone). sm is about +3.4 KB because it carries my frame classes. Hand-written JS is 0.3–1 KB.

## Adoption plan

Do not change the JS waiting scheme now. Do four things instead.

1. Scheduler (JS runtime, scheduler.js). Replace `readyQueue.shift()` with a head-index queue that compacts once the head passes 1024 and half the length. This is about 30 lines. I measured 1.5–2.3× on fan-out on both engines. My first version of the queue grew without bound in the 300k-item pipeline (peak RSS reached 110 MB on Node); the committed version compacts and its RSS matches today's. The same change is needed in tasks and machines wherever they use Array.shift.

2. Shared waiting design. S5's rule (SM within 1.2× of the best → use it) is not met cleanly: about 5 of 8 timing cells pass. Even so, a state-machine representation in Core IR is worth keeping as the shared scheme for the native and wasm backends, where it has no engine-optimized generators to compete with. In Core IR, every function that waits (S2 decides which) becomes a frame with a pc, locals, a caller link and a step function. try/finally lowers to cleanup pcs. Cancellation is a CANCELLED throw (cancel = resume with throw). The prototype in sm/*.js is the reference lowering. Hand-lowering the machine, feed and task runtime took roughly 500 lines.

3. JS emitter, optional SM mode. Offer the SM emitter behind a flag for programs that need deep waiting recursion (finding #72, O(depth) resume). It is faster at 3000 levels and unbounded in depth. Keep generators as the default until SM frame cost is tuned. Frame cost is where SM loses on Bun machine_events and fan-out. First experiments: slim the Frame base fields, merge thin wrapper frames such as Send→Hold, and skip frames for callees that cannot suspend (S2 plus S1). I did not measure these.

4. Order. Do S1+S2 first. Once handlers are static and non-waiting functions are plain, the per-event machine path loses most of its waiting frames. Re-measure SM against generators after that, because machine_events is the cell where SM loses (1.2–1.6×) and S1/S2 should shrink it.

Effort: queue fix, half a day. SM lowering in Core IR, about 2 weeks. Risks: SM dispatch is megamorphic in JSC and V8; try/finally and cancel semantics are subtle (see caveats); every handler operation changes from a generator method to a frame-returning method.

Native relevance: this is the N3 design. Frame memory is about 1–2 KB per fiber here, mostly the Fiber object, not the frame.

## Language implications

- Deep non-tail recursion in `needs` functions is stack-bounded on generators and async (about 3.3k–12k frames); the hand-written JS equivalent is too. Frames on the heap lift this limit entirely. If Tero wants a guarantee here (finding #72), the SM representation is the only one that gives it. A native backend needs it anyway.
- Waiting recursion that yields at every level, such as recursive tree walkers yielding at each node, costs O(depth) per resume under `yield*`: 250–300 ms at depth 3000 with two yields per level. Async and SM resume in O(1). Most programs have shallow depth, so this only bites deep recursion.
- Cancellation must be a throw-like unwinding that `catch` clauses in lowered code can see, or must bypass them. With async or SM, Tero `catch` that swallows a CANCELLED sentinel would break cancel. `generator.return()` cannot be caught, so today this does not arise. The compiler must make cancellation un-catchable. I handled it by hand in the feed produce frame.
- async/await has no fiber identity. Shield and cancel need the current fiber. Threading it through evidence means every `with` must carry it, because `with` rebuilds evidence from known keys. My async variant ignored shield and cancel of waiting fibers; the benchmarks never exercise them. Generators and SM keep the fiber in the scheduler.
- Fiber start order and wake order are deterministic in the generator and SM schedulers (FIFO ready queue). Under async they depend on microtask order. This matters for `seeded_tasks`, which promises reproducible interleavings; it would need an explicit ready queue on top of promises.
- A program whose `main` waits on the host (timers, Clock.sleep) returns before it finishes under today's `run`, so the test loader cannot await it. The benchmark loader needs a completion promise from `run`. I faked it with a print hook in task_sleeping.

## Caveats

- Measurement-only prototype. No compiler source changed, so cargo test and scripts/check were not run. The queue, async and sm variants are produced by build.js from the baseline compiler output plus hand-written runtime files, not by the emitter.
- The SM variants are hand-lowered for exactly these programs. Not lowered: Task.first, Task.within, spawn scopes, machine `then` work, and cancellation of a fiber that is waiting in a handler. Fiber and shield cancel code exists in the scheduler but is not exercised by the benchmarks. A synchronous throw inside a frame that has its own cleanup does not run that frame's cleanup in the prototype.
- The async variant is a lower bound: shield and cancel of waiting fibers are no-ops, and fibers start through a microtask instead of the FIFO ready queue.
- Both SM and async keep today's waiting-function marking, so the three strategies are compared on equal terms. Non-waiting `transition`, `initial` and handler factories still run as frames or async functions. S1 and S2 would remove many of them, and the gaps would shrink or change.
- The hand-written JS references (existing and new) use plain generators, async/Promise or loops. They do no rendezvous scheduling, no lock and no Fiber objects, so the absolute ratios (7–46×) mostly measure Tero's runtime design, not the strategy.
- Noise: another spike and the user's own work shared the machine. Medians over 25 rounds still had spreads of 10–198%. Treat differences under about 1.3× as unresolved; the SM-vs-best verdict near 1.2× in several cells is not significant. The O(depth) and stack-depth findings are an order of magnitude larger than the noise and are solid.
- RSS is peak process RSS, single cold run per process, median of 7. It includes JIT and engine overhead, so it is only good to a few MB. I did not measure heap per suspended task in isolation.
- task_sleeping A, queue and sm variants use a harness-only patch: the program's run call is wrapped so it returns a Promise resolved on the final print, because the unmodified A output returns before the timers finish. deep_once overflows A on Bun at the plan's 20k depth, so the committed depth is 3000 (depth.js probes the real limit). The depth probe's SM value is capped by its doubling search (13,107,200); the true limit is higher.
- Committed in benchmarks/spikes/s5/: build.js, compare.js (the strategy-vs-JS time table), depth.js and depth-once.js, memory.js and memory-once.js, the async/, queue/ and sm/ runtime files, and three new paired programs in programs/. I added no README because documentation changes need approval. Scratch outputs were deleted.
