# Tero: compilation spikes and the native memory plan

Status: proposal, 2026-12-12. Based on `feat/full-spec` (~/development/tero-spec).

## Ground rules for every spike

- The language will change, so a spike answers one question with a number. It is not production code.
- Each spike has a question, a prototype, a measurement and a decision rule.
- Measure against comparable JS: same behaviour, same loading, strict mode on both sides, Bun (JavaScriptCore) and Node (V8). Report Tero time ÷ JS time, plus output size.
- Do optimizations in the Core IR when they are not specific to JS. The C and wasm backends then get them too.

## Part A: spikes for the JS output

### S0. A benchmark suite in the repo (prerequisite)
- Question: is a change faster, and on which engine?
- Build `benchmarks/` with paired programs (`x.tero` and `x.js` doing the same thing): fib, counting loop, effect operations, Fail/abort, record tree, pattern-heavy interpreter, Map/Set building, Array pipelines, Decimal sums, machine events, Task.all fan-out, a generator pipeline.
- One command prints the ratio table for Bun and Node and the output size. It fails when a ratio gets worse by more than 10%.
- Done when: every later spike reports its numbers through it.

### S1. Static handler resolution (biggest expected win)
- Question: how much of the 3–8.5× effect cost goes away when the compiler knows which handler is behind each operation?
- Fact: a program is closed. `main` provides every handler, and modules hold only declarations. So for most operation calls the handler is known at compile time.
- Prototype: a Core IR pass that follows evidence from each `with` to each call. It specializes a function per handler set it is called with (bounded: at most N copies, else fall back to evidence objects). Known operations become direct calls to the handler's operation function. A handler with no parameters and no setup becomes static functions.
- Measure: effects, Fail, machines; code size growth.
- Decide: adopt if effects ≤ 1.3× on both engines and code size grows ≤ 2× on the examples.

### S2. Waiting analysis: plain JS for code that never waits
- Question: how much do generators cost when nothing waits?
- Today a function waits if it has `needs` or a `with`. Most handlers never wait (only Clock.sleep, Http, Task, Spawn, Generator/Feed and machines with `then` can).
- Prototype: after S1, mark a function "waits" only if one of its resolved handlers can wait. Emit plain JS otherwise. Where the handler is not known statically, emit two versions (plain and generator) and choose at the call site.
- Measure: effects and Fail benchmarks, stack depth of non-tail recursion in `needs` functions (finding #72).
- Decide: adopt if most of the examples' `needs` functions become plain.

### S3. How to implement abort
- Question: exceptions or return values?
- Options to measure: (a) throw a preallocated tagged object (today); (b) return a sentinel and check after each call that can abort (only calls whose effect set includes an aborting handler, known from S1); (c) labelled-break when the abort and its `with` are in one function after inlining.
- Measure: Fail benchmark with 0%, 1% and 50% failures, on both engines. V8 was 5.8× slower on 50% failures.
- Decide: the fastest option at 1% failures that is no worse than 1.5× at 50%.

### S4. Cheap `with`
- Question: what does a `with` cost when S1 does not apply?
- Prototype: no marker unless the handler aborts; evidence as an object with a fixed shape per with-site (no spread, no `extend`); handler instances reused when they have no parameters or setup; no try/finally when there's no `finally` and no abort.
- Measure: a loop that enters a `with` 1M times.

### S5. Strategy for code that really waits
- Question: generators, async/await, or compiled state machines?
- Prototype the same 3 programs (Task.all fan-out of 10k actions, a generator pipeline of 1M items, a machine with 100k events) with: (a) generators + scheduler (today); (b) async/await on microtasks; (c) the compiler writing state-machine functions, which is what the native backend will do (§13 "waiting is compiled").
- Measure: time, memory, stack depth.
- Decide: if (c) is within 1.2× of the best option, use it, because one scheme then serves JS, C and wasm.

### S6. Int representation
- Question: what does the safe-integer check cost on each `+`, `-`, `*`?
- Options: (a) today (number, BigInt when out of range); (b) range analysis that removes the check when both sides are known small (loop counters, lengths); (c) record what a 64-bit Int with a panic on overflow would save, as data for a possible spec change.
- Measure: fib, loop, an Int-heavy hash.

### S7. Data representation and matching
- Question: what layout do JS engines optimize best?
- Prototype: one JS class per record type and per variant (a stable hidden class), tags as small integers, `switch` on the tag; equality and hashing generated per type instead of the generic `runtime.equals`; match compiled as decision trees, with no test in the last arm of an exhaustive match.
- Measure: tree, interpreter and Map-building benchmarks.

### S8. Generics: specialization or dictionaries
- Question: should generic functions get one copy per type (no witness arguments) or keep dictionaries?
- Prototype: specialize functions with Printable, Ordered, Number or key-relevant parameters up to N copies.
- Measure: Array.sort, Array.sum, generic Fail code (`attempt`); code size.

### S9. Collections and in-place updates
- Question: can Array append and Map insert run in place when the old value is never used again?
- Prototype: a last-use analysis in the Core IR (the same analysis the native drop insertion needs). When a collection's last use is an update, emit a mutating update. Compare with a persistent vector (RRB) for arrays.
- Measure: build an array of 1M items with spread, build a map with `#{...found, k: v}` (the spec's own reduce idiom, O(n²) today for arrays).

### S10. Lambdas in pipelines
- Question: can `Array.map(xs, x => ...)` with a known lambda become a plain loop?
- Prototype: inline known lambdas into the library loops for map, filter, reduce, for_each, some, every and find.
- Measure: Array pipeline benchmark.

### S11. Tail calls
- Question: what does it cost to make all tail calls stack-safe, not only self calls?
- Prototype: (a) loops for groups of functions that call each other in tail position, merged into one function with a dispatch; (b) a trampoline only for those groups; (c) strict mode plus a direct `return f(...)` (JavaScriptCore reuses frames; V8 does not).
- Also cover tail calls inside `with` bodies and in waiting functions.

### S12. Output tooling
- Question: should the emitter build a JS syntax tree (oxc) instead of text?
- Gains: source maps (runtime errors point at `.tero` lines), minifying, and removing unused runtime parts (today every program carries about 60 KB of runtime).
- Measure: output size of hello world and of the full example, compile time.

### Order
S0 → S1 + S2 (together) → S3 → S7 → S6 → S9 → S5 → S8, S10, S11, S4, S12.
S1 and S2 address the biggest measured problem. S5 decides the shared waiting design for native.

## Part B: memory safety and efficiency when native

### What "memory safe" means here
1. No use after free, double free, out-of-bounds access, uninitialized reads or data races, in generated code and in the runtime.
2. No leaks: every value is freed when its last user stops using it, with no garbage collector.
3. No crash outside the program's control: a stack overflow or an out-of-memory condition ends with a clean panic, not a segfault.

### The model (recommended): Perceus reference counting, as in Koka
- **Value layout.** Small Ints, Bool and Unit are unboxed, tagged in the low bit. Everything else is a heap block with a header: a 32-bit count, a tag, the field count, and how many fields hold pointers. Records whose fields are all scalars are stored flat.
- **The compiler inserts the counting.** A pass over the A-normal-form Core IR adds `dup` and `drop`. It follows Perceus: a value is dropped right after its last use, not at the end of its scope.
- **Borrowing.** A parameter that a function only reads is borrowed: no dup at the call and no drop inside. This is inferred, not written.
- **Reuse in place (FBIP).** When a value is unique (count 1) and dropped where a value of the same size is built, the new value is written into the same memory. `Invoice { ...invoice, paid: true }` and a Map insert on a unique map then do no allocation.
- **Drop specialization.** For known types, dropping inlines the field drops instead of calling a generic function.
- **Collections.** Arrays as RRB vectors and Maps/Sets as HAMTs. Both update in place when unique.
- **Strings.** UTF-8, counted, with small strings stored inline.
- **Int.** A tagged small int, with an overflow check (`__builtin_add_overflow`) that moves the value to a big integer.

### Language rules that must stay true (the memory contract)
Each rule is what lets reference counting stay correct with no cycle collector. A future feature that breaks one of them needs a new memory design.

| # | Rule | What breaks without it |
|---|---|---|
| M1 | Values never change after they are built. Only a machine's current state is replaced. | Mutation could make a cycle (a record pointing to itself). |
| M2 | `let` is not recursive, and only top-level functions can call themselves. Lambdas can't refer to themselves. | A recursive closure points to itself: a cycle. |
| M3 | Closures capture values by copy, never variables. | A captured variable that changes later could point back. |
| M4 | Machine states hold only data: no functions, no handlers (already a checker rule, incl. through generics). | A state holding a closure that refers to the machine is a cycle. |
| M5 | No identity, no weak references, no finalizers that the program observes. | Code that depends on when memory is freed. |
| M6 | Resources are closed by `finally` at the end of a `with`, never by freeing memory. | Cleanup order would depend on counting. |
| M7 | Handlers, tasks, feeds and machine `then` work live inside a `with` block. They are freed when it ends. | Work that outlives its handlers would hold freed handlers. |
| M8 | No laziness: no thunk that is filled in later. | A lazy value can be tied to itself. |
| M9 | There is no index syntax. Every access by position goes through a library function that checks the bounds and returns `Option`. | Out-of-bounds reads. |
| M10 | No `null` and no uninitialized `let`. | Reading memory that was never written. |

The current spec already holds M1, M2 (to confirm for lambdas), M3, M4, M6, M7, M9 and M10. M5 and M8 should be written into the spec as rules.

### Threads
- Values start thread-local, with plain counting.
- When a value becomes reachable from a second thread (a Task action, a Spawn job, or a machine shared between tasks), the runtime marks it and everything it reaches as shared. Shared values use atomic counting. This is what §13 already says.
- A machine is the only shared mutable place. It is a lock (or one queue per machine) around one pointer: the current state. A transition replaces the pointer and drops the old state.
- Wasm without threads never marks anything as shared.

### Waiting
- Functions that can wait (S2 decides which) are compiled into state machines. Their local variables go into a heap frame, which is counted like any other value. No separate stacks, no stack switching. It works the same way on C and wasm.
- Cancelling a task drops its frame, which drops what it holds, and runs the `finally` blocks of its open `with`s in reverse order.

### Stack safety
- Tail calls: `__attribute__((musttail))` in clang (zig cc) for all tail calls, plus loops for self calls.
- Deep non-tail recursion: each function checks the stack pointer against a limit when it starts. Past the limit, it panics with "stack overflow in <function>". This turns a segfault into a clean error.

### Keeping the runtime itself safe
- The generated C only calls the runtime API. It has no pointer arithmetic of its own.
- The runtime is small and in C (or Rust built as a static library; a spike decides). It runs under AddressSanitizer, UndefinedBehaviorSanitizer and ThreadSanitizer in tests.
- **The leak check is a test oracle.** Because there are no cycles, every program must end with zero live blocks. A debug build counts allocations, and every example asserts zero at exit. Any missing or extra `drop` fails a test.
- Fuzzing: generate random well-typed programs, run them on the JS backend and the native backend, and compare outputs and the zero-leak check.

### Spikes for native
- **N1. Counting and reuse.** Hand-write the C that the compiler would produce for the tree, Map-building and interpreter benchmarks, with and without reuse in place. Compare with Koka, OCaml and Rust.
- **N2. Borrow inference.** Count the dup/drop operations removed on the examples.
- **N3. Waiting as state machines in C.** A Task.all fan-out and a generator pipeline. Measure memory per waiting task.
- **N4. Cost of the shared marking.** One task versus 8 tasks reading the same large Map.
- **N5. Stack limit check.** Its cost on fib.
- **N6. Tagged Int.** The cost of the overflow check on fib and loop.
- **N7. The zero-leak oracle and the differential fuzzer.** These come first, because they make every later native change safe to try.

### Order
N7 → N1 → N2 → N3 → N6 → N5 → N4. This follows S1, S2 and S5 on the JS side, because the native backend uses the same Core IR passes.