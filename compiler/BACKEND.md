# Tero wasm backend contract

Status: skeleton for M1, design for M2 and M3. Branch `track/backend-contract`, rebased on `feat/compiler`.

This file is the shared understanding between the tracks that build the WebAssembly backend, its runtime and the browser package. Read it fully, and read `CONTRACT.md` (the front end and the Core IR) before you change code. `CONTRACT.md` decides everything above the Core IR. This file decides everything below it.

Sources of the decisions here:

- The backend research report (`files/docs/tero-next/implementation/wasm-backend-research.md`). Its recommendations are adopted.
- Spike S1 (`files/docs/tero-next/implementation/spikes/s1-tail-data-stack.md`). Its discipline is adopted in section 4.5.
- Contract review 1 (`files/docs/tero-next/implementation/reviews/contract-review-1.md`), findings 7, 8, 10, 26 to 31 and 34. Section 12 says what the backend needs on each.
- The Core IR types on `feat/compiler` at `7262988`. The prose of `CONTRACT.md` section 6 does not describe the new fields yet. Section 12.1 lists how this backend reads each new field. A track that finds the prose disagrees follows the prose and reports it.

## 0. Rules for every backend track

1. The Reference in `spec/` decides. Do not edit `spec/`, `examples/` or the front-end crates. Report a Reference error, or a Core IR gap, in your track report.
2. Follow `AGENTS.md`: no code comments, conventional commits, linear history, never push.
3. Every defect names one rule ID and, where the program has a source position for it, one site (section 2.10). An internal error is not a defect: it is a bug in the compiler or the runtime.
4. Do not decide an Open rule. Section 9 says what the backend does for each Open rule it meets. Follow Draft rules.
5. `tero_abi` is frozen. To change it, make a separate commit `feat(abi): ...` that changes only `tero_abi`, regenerates `web/src/abi.ts` (`TERO_REGENERATE=1 cargo test -p tero_web`) and updates this file. Bump `ABI_VERSION` when a layout or a signature changes. The integrator applies these commits first.
6. Entry points never panic and never use `todo!`. A missing feature in the emitter returns `EmitError::NotImplemented` with the span of the construct. A missing feature in the runtime calls `tero_host.internal_error(NotImplemented)`.
7. Before you finish: `cargo build`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, and `cargo build --target wasm32-unknown-unknown -p tero_driver -p tero_wasm -p tero_rt -p tero_web` pass. `node` (22.6 or later) or `bun` must be on the PATH: the toolchain test runs modules under the web host. Use `CARGO_BUILD_JOBS=4`. Run `cargo clean` when you finish.

## 1. Crates

| Crate or folder | Single responsibility | May depend on |
|---|---|---|
| `tero_abi` | Every constant, name, status, signature and `#[repr(C)]` record that the emitter, the runtime and the host share. `no_std`, no logic. | nothing |
| `tero_num` | `Decimal`, Decimal arithmetic and the text of Int, Float and Decimal, written once and used by the compiler (through `tero_base`) and by the runtime, so a result at compile time and at run time cannot differ. `no_std`, no dependencies. | nothing |
| `tero_wasm` | Core IR to one program module: layouts, the module builder, function emission, generated per-type functions, the link section. | abi, base, core, library (`HostCapability`, intrinsic tables), rules, `wasm-encoder` |
| `tero_rt` | The runtime, written in Rust, compiled once to `tero_rt.wasm`: segment pool, data-stack slow paths, scheduler, timers, text and number formatting, collections, Decimal, time. `no_std` on wasm32. | abi, num |
| `tero_web` | The compiler for the browser: the raw C-ABI exports of `tero_compiler.wasm`, the wire format, `compile_project`, and the renderer of `web/src/abi.ts`. | abi, base, driver, wasm |
| `compiler/web/` | The TypeScript package `@tero/web` that the site imports: compile worker, run worker, host, protocol types. | nothing at run time |

Outside dependencies:

| Crate | Where | Why | wasm32 |
|---|---|---|---|
| `wasm-encoder` 0.263 | `tero_wasm` | A typed encoder with no IR and no optimiser. The compiler keeps its own IR, which it needs for specialisation and state machines. Writing an encoder by hand gains nothing. | yes, no imports |
| `libm` 0.2 | `tero_rt` | `exp`, `ln`, `power` and `round` of Float, which `core` does not have. No allocation, no imports. | yes |
| `wasmparser` 0.263 | `tero_wasm` dev-dependency only | Validates every module a test emits, with the exact feature set of section 2.12. | not shipped |

A runtime track that wants another crate (`ryu`, `temporal_rs`, a Unicode table) adds it in its own commit with one line in this table. The crate must build for `wasm32-unknown-unknown` with no imports, and must follow section 6.5 (allocation).

Files inside `tero_wasm/src/` and their owners (section 10):

| File | Owner | Content |
|---|---|---|
| `lib.rs` | frozen | `emit`, the public re-exports |
| `error.rs` | frozen | `EmitError` |
| `layout.rs` | frozen (types), B4 (new shapes) | `Repr`, `Slot`, `Shape`, `BlockLayout`, `Layouts::compute` |
| `link.rs` | frozen | `LinkInfo`, `Site`, the `tero` custom section |
| `module.rs` | B2 | `ModuleBuilder`: index spaces, imports, table, static data, globals |
| `program.rs` | B2 | the order of emission, the program shell (exports, `$main_task`) |
| `function.rs` | B2 | blocks, statements, `Let`, `If`, `Block`, operands, locals, the data-stack fast path |
| `text.rs` | B2 in M1, B4 after | `Interpolate`, `text_T` |
| `handlers.rs` | B2 (host handlers), B5 (defined handlers) | `With`, evidence, operation calls |
| `values.rs` | B4 | `Record`, `Variant`, `InjectUnion`, field reads, `ArrayItem`, `ArraySlice`, `Switch` |
| `typefns.rs` and `typefns/` | B4 | `copy_T`, `relocate_T`, `eq_T`, `compare_T`, `hash_T`, `literal_T` |
| `failures.rs` | B5 | statuses, `FailRoute`, `Catch`, `BlockEnd::Fail`, the main failure report |
| `closures.rs` | B6 | `Closure`, closure calls, closure descriptors |
| `arith.rs` | B7 | `Prim` on Int, Float, Decimal and Bool, checked Int arithmetic |
| `intrinsics.rs` | B8 | `Callee::Intrinsic`, `Grow`, `MatchTemplate`, map and set literals |
| `frame.rs` | B9 | returns, `BlockEnd::TailCall`, self tail calls as loops, the mapper chain |
| `suspend.rs` | B10 | suspendable functions: frames, resume points, cancellation paths |
| `machines.rs` | B13 | machine callbacks |

## 2. ABI of a compiled program

### 2.1 Two modules, one memory

A compiled program is a **program module**. The browser runs it with the **runtime module** `tero_rt.wasm` and a **host** written in TypeScript (`web/src/host.ts`).

```
              host (web/src/host.ts, in a Web Worker)
   creates ─▶ env.memory, env.__indirect_function_table
              tero_host.* functions
                │                          │
     instantiate│first                     │instantiate second, with
                ▼                          ▼  tero_link.static_base, tero_link.table_base
          tero_rt.wasm  ◀── tero_rt.rt_* ──  program.wasm
       (Rust, compiled once)              (emitted per program)
                │                          │
                └──── one linear memory, one funcref table ────┘
```

The host drives only the program module's exports. The runtime is an implementation detail of the program. Section 6.4 justifies two modules.

Load order (implemented in `runProgram`):

1. Read the custom section `tero` of the program (section 2.4). Refuse an `abi` other than `ABI_VERSION`.
2. Create the memory (64 pages at the start, 65 536 at most) and the table (`RUNTIME_TABLE_RESERVE` entries when a runtime is present).
3. Instantiate the runtime with `env` and `tero_host`.
4. `static_base` = the runtime's `__heap_base` rounded up to 16, at least `FIRST_STATIC_ADDRESS`. Grow the memory to hold `static_base + static_size`.
5. `table_base` = the table length. Grow the table by `table_size`.
6. Instantiate the program with `env`, `tero_link`, `tero_host` and the runtime's exports as `tero_rt`.
7. Call `tero_init()`, then the run loop (section 2.5).

### 2.2 Imports of the program module

| Module | Name | Type | Since |
|---|---|---|---|
| `env` | `memory` | memory, 32-bit, not shared | M1 |
| `env` | `__indirect_function_table` | funcref table | M1 |
| `tero_link` | `static_base` | immutable global i32 (global 0) | M1 |
| `tero_link` | `table_base` | immutable global i32 (global 1) | M1 |
| `tero_host` | the functions of `HostImport` | below | per row |
| `tero_rt` | the functions of `RuntimeImport` | below | per row |

The emitter imports a function only when the program uses it. `ModuleBuilder` requires every import before the first defined function, so the emitter scans the Core IR for the import set first.

`HostImport` (the host implements these; the runtime imports some of them too):

| Name | Signature | Meaning | Since |
|---|---|---|---|
| `write` | `(stream: i32, address: i32, len: i32)` | Write UTF-8 bytes to stdout (1) or stderr (2). | M1 |
| `defect` | `(rule: i32, site: i32)` | Stop the program with a defect. Never returns: the host throws. | M1 |
| `internal_error` | `(code: i32)` | Stop the program with a bug report. Never returns. | M1 |
| `steady_now` | `() -> i64` | Steady time in nanoseconds ([host.clock.steady]). | M3 |
| `wall_now` | `() -> i64` | Wall time in nanoseconds since the Unix epoch. | M3 |
| `op_start` | `(kind: i32, ticket: i32, args: i32, len: i32)` | Start an asynchronous host operation (section 2.7). | M3 |
| `op_cancel` | `(ticket: i32)` | Cancel it. | M3 |

`RuntimeImport` (the runtime exports these; `*` marks a call that syncs the registers, section 2.11):

| Name | Signature | Meaning | Since |
|---|---|---|---|
| `rt_init` | `(args: i32) -> i32` | Read `InitArgs` at `args`. Return the address of the register file, or 0 on an ABI mismatch or when `InitArgs.main_task` is outside `[table_base, table_base + table_size)`. `main_task` is an absolute table index. | M1 |
| `rt_run`* | `(fuel: i32) -> i32` | The scheduler. Returns a `RunStatus`. | M1 |
| `rt_exit_code` | `() -> i32` | The exit status set by `rt_set_exit`. | M1 |
| `rt_set_exit` | `(code: i32)` | Set the exit status. | M1 |
| `rt_stack_grow`* | `(size: i32, site: i32) -> i32` | Slow path of a data-stack allocation: link a new segment, return the block address. | M1 |
| `rt_stack_reset`* | `(mark: i32)` | Slow path of a scope release across segments. | M1 |
| `rt_write_int`* | `(value: i64, site: i32)` | Append the decimal text of `value` at the stack top and advance `$sp` by its exact length (1 to 20 bytes). The caller reserves 20 bytes per Int before the call, so text built in one storage stays contiguous. | M1 |
| `rt_write_float`* | `(value: f64, site: i32) -> i32` | Append the text of a Float at the stack top and advance `$sp` (the caller reserves 40 bytes). Returns `number_status::OK`, or `DEFECT` for a form the Reference doesn't fix: a whole number, an exponent, NaN, an infinity, -0 ([lexical.interpolation.text]). The caller raises that defect. | M2 |
| `rt_write_decimal`* | `(low: i64, high: i64, site: i32)` | Append the text of a Decimal, scale kept (the caller reserves 32 bytes). | M2 |
| `rt_decimal` | `(op: i32, a_low: i64, a_high: i64, b_low: i64, b_high: i64) -> i32` | A `DecimalOp`. Returns the address of a `NumberResult` in runtime memory, valid until the next number call: `low` and `high` hold a Decimal (or the Int of `ToInt` in `low`; `Normalize` removes trailing zeros so that equal values have one form), `status` is `number_status`. For `Round` `b_low` is the places. | M2 |
| `rt_decimal_compare` | `(a_low: i64, a_high: i64, b_low: i64, b_high: i64) -> i32` | -1, 0 or 1 by numeric value ([types.equality.decimal]). | M2 |
| `rt_float` | `(op: i32, a: f64, b: f64) -> f64` | A `FloatOp`: `Exp`, `Ln`, `Power` and `Round` (half away from zero). | M2 |
| `rt_float_compare` | `(a: f64, b: f64) -> i32` | -1, 0 or 1 in the total order of [prelude.float.compare]. | M2 |
| `rt_parse` | `(kind: i32, text: i64) -> i32` | `Int.parse`, `Float.parse` or `Decimal.parse` of a String view. Returns a `NumberResult`: `ABSENT` for `Option.None`; a Float is in `low` as bits. | M2 |
| `rt_sum` | `(kind: i32, items: i64) -> i32` | `Int.sum` or `Decimal.sum` of an Array view. Returns a `NumberResult`; `DEFECT` when the sum is out of range. | M2 |
| `rt_next_deadline` | `() -> i64` | The steady time of the next timer, or -1. | M3 |
| `rt_op_buffer` | `(ticket: i32, len: i32) -> i32` | Space for the answer of a host operation, on the waiting task's stack. | M3 |
| `rt_op_complete` | `(ticket: i32, status: i32)` | The host operation ended; make its task ready. | M3 |

Tracks add rows with a `feat(abi)` commit. A runtime function that can stop the program with a defect takes a trailing `site: i32`.

Storage rows (B8, M2). A view is the i64 of section 3.3. `stride` is the item stride in bytes. `site` is the defect site of the allocation. `*` syncs the registers. Capacity and used count items, not bytes.

| Name | Signature | Meaning |
|---|---|---|
| `rt_storage_allocate`* | `(stride, capacity, site) -> view` | New storage with `used = capacity`; the view has `len = capacity`. `capacity` 0 gives the empty view. |
| `rt_storage_grow`* | `(view, stride, extra, floor, site) -> view` | The growth rule of 3.3: room for `extra` more items after the last one. The result has `len + extra`; the new items are not written. `floor` 0 means the operation does not consume: the result is always new storage, also for `extra` 0. A `floor` other than 0 means it consumes: spare capacity may be used, and the storage may take room by moving `$sp` when its header is at or above `floor` (the mark of the activation) and it is the last allocation. |
| `rt_storage_prepend`* | `(view, stride, extra, site) -> view` | New storage; the first `extra` items are not written. |
| `rt_storage_concat`* | `(view, other, stride, floor, site) -> view` | `view` followed by the items of `other`, with the `floor` rule of `rt_storage_grow`. The result never views the storage of `other`, also when `view` is empty. |
| `rt_array_slice` | `(view, start, end, stride) -> view` | The items from `start` up to `end`, clamped ([prelude.array.clamp]). No copy; the view has no `at_storage_start`. |
| `rt_array_reverse`* | `(view, stride, site) -> view` | |
| `rt_array_range`* | `(start, end, site) -> view` | `Array<Int>` ([prelude.array.range]). |
| `rt_string_length` | `(view) -> i64` | Code points. |
| `rt_string_slice` | `(view, start, end) -> view` | By code points, clamped ([prelude.string.ranges]). No copy; no `at_storage_start`. |
| `rt_string_search` | `(text, part, mode) -> i32` | `tero_abi::search`: contains, starts with, ends with. |
| `rt_string_code_points`*, `rt_string_split`*, `rt_string_join`*, `rt_string_replace`*, `rt_string_repeat`*, `rt_string_case`* | | The text functions of [prelude.string.functions]. Parts are views into the text; nothing is copied unless the text changes. |
| `rt_string_trim` | `(view, mode) -> view` | `tero_abi::trim`. No copy; no `at_storage_start`. |
| `rt_string_match_template`* | `(value, pieces, count, site) -> i64` | `pieces` is the address of `count` `TemplatePieceRecord`s; each `text_offset` is relative to the address of its own record, so static data needs no patching. The result is the `Array<String>` of captures, or `TEMPLATE_NO_MATCH`. |
| `rt_map_find` | `(view, kind, key, equal, hash) -> i32` | The entry number, or -1. `kind` is the address of a `CollectionKind`; `key` is the address of a key slot; `equal` and `hash` are absolute table indices, used when `kind.key_kind` is `Callbacks`. |
| `rt_map_insert`* | `(view, kind, entry, equal, hash, floor, site) -> view` | `entry` is an image of one entry (key slot, then value slot at `kind.value_offset`). A key that is there keeps its place and gets the new value. `floor` 0: the result is always new storage (also for a set item that is already there). `floor` other than 0: the entry is added after the last one when there is room, and a value is overwritten in place. |
| `rt_map_remove`* | `(view, kind, key, equal, hash, site) -> view` | Never consumes: new storage, also when the key is not there. |
| `rt_map_entries`*, `rt_set_to_array`* | `(view, kind, site) -> view` | |

Key callbacks: `equal(left: i32, right: i32) -> i32` and `hash(key: i32) -> i64`, both on the addresses of key slots. They allocate nothing and need no register sync.

The emitter passes keys and entries through `SCRATCH_SIZE` bytes of static data.

### 2.3 Exports of the program module

| Name | Signature | Meaning |
|---|---|---|
| `tero_init` | `() -> i32` | Write `InitArgs` in static data, call `rt_init`, cache the register file address. 0 means ready. |
| `tero_run` | `(fuel: i32) -> i32` | Run ready work until a `RunStatus`. Forwards to `rt_run`. |
| `tero_exit_code` | `() -> i32` | Valid after `Done`. |
| `tero_next_deadline` | `() -> i64` | M3. Valid after `Idle`. |
| `tero_op_buffer` | `(ticket: i32, len: i32) -> i32` | M3. Forwards to the runtime. |
| `tero_op_complete` | `(ticket: i32, status: i32)` | M3. Forwards to the runtime. |

The program module exports nothing else. A future single-module build (section 6.4) has the same exports.

### 2.4 The link section

The program module has exactly one custom section named `tero`. It holds UTF-8 JSON:

```json
{"abi":1,"static_size":4096,"table_size":12,
 "rules":["memory.defect.memory","functions.recursion.stack","memory.defect.overflow","host.entry.exit_code","tasks.limit.below_one","host.clock.exact_duration","prelude.int.defects"],
 "sites":[{"path":"app/main.tero","line":4,"column":3}]}
```

- `rules` starts with the `RuntimeRule` list in its fixed order. The emitter appends the other rules that the program can break. A defect names a rule by its index in this list.
- `sites` holds the source positions of defects. Lines and columns start at 1; a column counts code points. A defect names a site by index, or `NO_SITE` (-1).
- `static_size` and `table_size` are what the host must reserve before it instantiates the program.

`LinkInfo` in `tero_wasm/src/link.rs` writes this section. The host reads it once and never reads source text.

### 2.5 The run loop and its statuses

```ts
if (exports.tero_init() !== 0) fail();
for (;;) {
  if (stopRequested) return stopped;
  switch (exports.tero_run(fuel)) {
    case RunStatus.Done:    return { exit: exports.tero_exit_code() };
    case RunStatus.Yield:   await yieldToEventLoop(); break;
    case RunStatus.Idle:    await nextHostCompletionOrDeadline(); break;   // M3
    case RunStatus.Stalled: return stalled;
  }
}
```

| `RunStatus` | Value | Meaning |
|---|---|---|
| `Done` | 0 | Task 0 ended. The exit status is set. |
| `Idle` | 1 | No task is ready. At least one task waits for a host operation or a timer. |
| `Yield` | 2 | The fuel ran out at a safe point. Ready tasks remain. |
| `Stalled` | 3 | No task is ready, no host operation is pending and no timer is set, but task 0 has not ended. Section 11, question 12. |

A defect and an internal error do not return a status. The host import throws a JavaScript exception, which unwinds every wasm frame. The run loop catches it.

### 2.6 Fuel and safe points

`fuel` is the number of **safe points** that `tero_run` may pass before it returns `Yield`. The runtime keeps the count in `Registers.fuel`.

- A safe point is a capability operation call in a suspendable function (section 5.6), and the resumption of a task by the scheduler. Nothing else checks fuel.
- Direct code never yields. A program whose task 0 is direct, such as every M1 program, runs to its end in one `tero_run`. The Stop button still works, because it stops the worker (section 2.8).
- Fuel is fairness and responsiveness, not a limit. A program that runs out of fuel is not stopped. The Reference has no step limit, and this backend does not add one.

Safe points are only at capability calls, so a task that the scheduler preempts and then cancels stops at that capability call. This is exactly [tasks.cancel.stop] (section 5.8).

### 2.7 Host operations

A **synchronous** host operation is a direct call to a `tero_host` import from the operation function of a host handler. `Console` is synchronous in M1: `print(text)` is `write(1, text)` then `write(1, "\n")`.

An **asynchronous** host operation (M3: `Clock.wait` uses the runtime's timers instead, section 7; `Console.read_line` in an interactive playground and `Http` use this path):

1. The operation function is a suspendable leaf. It allocates a ticket, calls `op_start(kind, ticket, args, len)`, records `TaskControlBlock.waiting_on = ticket`, and returns `PENDING`.
2. The host starts the work. `tero_run` returns `Idle` when nothing else is ready.
3. When the work ends, the host calls `tero_op_buffer(ticket, len)`, writes the answer bytes there, and calls `tero_op_complete(ticket, status)`. The runtime makes the task ready.
4. The host calls `tero_run` again. The scheduler resumes the leaf frame, which reads the answer and returns `READY`.

The answer buffer is on the waiting task's data stack, at its top. The task is parked, so its top is stable.

### 2.8 Stop

- **Hard stop** (the Stop button): the page terminates the run worker. No cleanup runs ([capabilities.cleanup.defect] and [host.cancel.signal] are Open; section 9). The page reports `stopped`.
- **Soft stop**: the worker stops calling `tero_run` between slices and reports `stopped`. It works only when the program yields. It exists for a future graceful stop and runs no cleanup either.

### 2.9 Exit status and an uncaught failure of `main`

`$main_task` is a function the emitter writes for every program. It runs as task 0:

1. It calls `main` with no arguments and no evidence.
2. On `ExitCode.Success` it calls `rt_set_exit(0)`.
3. On `ExitCode.Failure { code }` with `1 <= code <= 255` it calls `rt_set_exit(code)`. Another code is the defect [host.entry.exit_code] at the site of `main`'s span.
4. When `main` fails, it writes the failure value to stderr with `literal_T` (the form of [host.test.report]), then a line break, and calls `rt_set_exit(1)` ([host.entry.signature]).

The emitter finds the variants of `ExitCode` by name in the `TypeDef` of `main`'s result.

### 2.10 Defects and internal errors

- The emitter gives each checked operation a site from its span: `Prim.defect`, `Call.defects` (intrinsics and host operations), `Grow`, `RecordUpdate`, `ArrayItem`, and every allocation. An allocation without a span of its own uses the span of the enclosing `Stmt::Let`, else the enclosing block's span.
- A defect in emitted code is `i32.const rule; i32.const site; call $tero_host.defect; unreachable`.
- A defect in the runtime is `tero_host.defect(rule, site)` with the site the emitted code passed to the runtime call.
- [functions.recursion.stack] for the **wasm** call stack is a trap in the engine (a `RangeError` in V8 and JavaScriptCore). The host maps it to that rule with no site. Running out of data-stack memory is [memory.defect.memory] from `rt_stack_grow`.
- `internal_error(code)` reports a bug: `NotImplemented`, `Unreachable` (`BlockEnd::Unreachable` was reached), `AbiMismatch`, `Corrupt`. Any other trap is also reported as an internal error.
- No cleanup runs after a defect.

The playground shows a defect as `defect [<rule ID>] at path:line:column`. What a native host prints and its exit status are Open ([memory.defect.report]).

### 2.11 Registers

The runtime is Rust, which cannot read the globals of another module. So the state of the running task lives in two places:

- In the program module, mutable globals `$sp` (stack top), `$limit` (end of the current segment) and `$base` (first payload byte of the current segment). The emitter keeps them in these globals while program code runs. The fast path of an allocation reads and writes only them.
- In memory, the `Registers` record whose address `rt_init` returns.

Before a call to a runtime function marked `*` in section 2.2, emitted code stores `$sp`, `$limit` and `$base` into `Registers`. After it, emitted code loads them back. A program function that the runtime calls through the table (a resume body, a task entry, a per-type function) loads them on entry and stores them on exit. `Registers.failure`, `Registers.mappers`, `Registers.task` and `Registers.fuel` live only in memory.

### 2.12 Wasm features

Required, and checked by the host before it loads the compiler: MVP, mutable globals, multi-value, bulk memory, reference types (for `call_indirect` on an imported table), sign extension, saturating float-to-int, extended constant expressions, and **tail calls** (`return_call`, `return_call_indirect`). The floor is Chrome 112, Firefox 121 and Safari 18.2.

Not used: SIMD, exceptions, JSPI, stack switching, multi-memory, memory64, threads, GC. The toolchain test validates every module with exactly the required set, and checks that a module with a `return_call` fails without tail calls.

## 3. Values

### 3.1 Representations

Each Core type has one **representation** (`Repr` in `layout.rs`): the wasm values that carry it in locals, parameters and results, and the **slot** it takes in memory.

| `Repr` | Types | Wasm values | Slot (size, align) |
|---|---|---|---|
| `Empty` | Unit, Never | none | 0, 1 |
| `Bool` | Bool | i32 (0 or 1) | 1, 1 |
| `Int` | Int | i64 | 8, 8 |
| `Float` | Float | f64 | 8, 8 |
| `Decimal` | Decimal | i64 `low`, i64 `high` | 16, 8 |
| `Tag` | a sum type whose variants have no fields | i32 variant index | 4, 4 |
| `Pointer` | records, other sum types, function values, time types | i32 address of a block | 4, 4 |
| `View` | String, Array, Map, Set | i64 view (3.3) | 8, 8 |
| `Union` | a failure union (`A \| B`) | i64: member index in bits 32 to 63, the member's i32 in bits 0 to 31 | 8, 8 |
| `Address` | the address of a machine | i64: machine slot in bits 0 to 31, generation in bits 32 to 63 | 8, 8 |

- Brands and `NonZero<T>` are their inner type: the Core IR has already removed them.
- `Option`, `Result`, `Ordering` and `ExitCode` are ordinary sum types. `Option<T>`, `Result` and `ExitCode` are `Pointer`; `Ordering` is a `Tag`.
- Decimal is `coefficient × 10^-scale` ([types.decimal.precision]): `low` holds coefficient bits 0 to 63; `high` holds coefficient bits 64 to 95 in its bits 0 to 31, the scale (0 to 28) in bits 32 to 39, and the sign in bit 63. Equality compares values, not scales ([types.equality.decimal]).

### 3.2 Blocks

A **block** is a fixed-size piece of memory that holds fields in their slots. It is allocated on a data stack, in a machine region or in static data. It is never written after it is built ([memory.value.semantics]), except by the in-place reuse of section 4.5.

- **Record**: one block. Fields are placed in order of decreasing alignment, and in declaration order among equal alignments. `BlockLayout.fields` lists them in **declaration order** with their offsets.
- **Sum type with payloads**: one block per value. The variant index is a u32 at offset 0. Each variant has its own layout, which starts at offset 4 with alignment at least 4. A variant without fields is a 4-byte block. The emitter keeps one such block per variant in static data, so building it allocates nothing.
- **Union**: no block (3.1).
- An empty record (a capability tag) is a 0-byte block at a fixed static address.

`Layouts::compute` in `layout.rs` is the implementation, and its tests are the examples.

### 3.3 Storage: String, Array, Map, Set

These four types grow. Their values are **views** into **storage**.

```
storage:   [ StorageHeader { capacity: u32, used: u32 } ][ item 0 ][ item 1 ] ... [ item capacity-1 ]
                                                       ▲
view (i64): address ───────────────────────────────────┘   len (bits 32-62)   at_storage_start (bit 63)
```

- `address` is the first item the view sees. `len` counts items (bytes for a String). `at_storage_start` is set when `address` is the first item of the storage, so the header is at `address - 8`. The empty view is the i64 0.
- Items have the slot of their type, with stride `round_up(size, align)`. A String's items are UTF-8 bytes.
- `ArraySlice` and `ArrayItem` never copy. `[first, ...rest]` is a load and a new view with `address + stride`, `len - 1` and the flag cleared.
- **Growth rule** (`Grow` with `Append`, `Concat`, `MapInsert`, `SetInsert`; the runtime functions of section 2.2): a storage operation writes into or extends existing storage **only when `consumes` is true**, that is, when the base is a last-use read of an `Owned` local ([CONTRACT.md] 6.2). Then, when the view has `at_storage_start`, `len == used` and the storage has room, the new items are written after the last one, `used` increases, and the result views the same storage with the new `len`; when the storage is also the last allocation on its data stack and its header is at or above the mark of the activation, it gets room by moving `$sp` forward and increasing `capacity` ([memory.alloc.model]: "growing a value moves a pointer forward"). Otherwise, and always when `consumes` is false, new storage is allocated with capacity `max(4, 2 × needed)`, the items are copied, and the result views the new storage. `Prepend` always copies.
- **A storage operation with `consumes` false gives a fresh value**: its result views storage that no other value views, also when nothing changes (appending no items, concatenating with an empty array, inserting a set item that is already there, removing a key that is not there; only an empty result is the empty view). This is the contract of [CONTRACT.md] 6.2 and 6.4: the analysis and the validator treat the result as `Fresh`, so compaction (section 4.5) may move it without moving its base. Spare capacity beyond a view's length belongs to the storage, not to the view: only a consuming operation may use it, because the base is then dead and no value can observe or move the storage under it. Views made by slicing, trimming or splitting never have `at_storage_start`, so even a consuming operation copies them. Operations that build a new value (`Array.reverse`, `Array.range`, `Set.to_array`, `Map.entries`, `String.join` and the like) always allocate.
- Capacity slack is what makes a consumed accumulator linear (S1, variant (e)): measured 4.05x a hand-written loop with 3.6x its peak memory, where every scheme without slack was quadratic. A value that grows without consuming copies its base each time, which is linear in the size of the base and never in place.
- **Map and Set**: the storage holds a `MapHeader` (`index_capacity`, `index_offset`, then the `StorageHeader`), the entries in insertion order (key slot, then value slot; a Set has no value slot), and an open-addressing index of u32 entry numbers (0 is empty, n + 1 is entry n). A view's `len` counts entries, and a lookup ignores an index hit at or past `len`. Up to 8 entries have no index (`index_capacity` 0) and use a linear scan. Visits follow insertion order ([prelude.map.order]).
- String length and indices count code points ([prelude.string.code_points]). Code-point operations scan.
- Literal storage in static data has `capacity == used`, so growing a literal always copies.

### 3.4 Function values

A function value is a `Pointer` to a closure block:

```
[ ClosureHeader { code: table index, descriptor } ][ captures, in Function.captures order ][ evidence: handler record addresses, in Function.evidence order ]
```

- The `ClosureDescriptor` (static data, one per closure function) holds the block size and the table indices of the closure's `copy` and `relocate` functions. A function value can then be copied and moved without knowing which closure it is.
- A function value that is stored or returned has no evidence ([capabilities.lambda.escape]).
- A capture that holds an address borrows from the creator's memory. A function value that can use capabilities never outlives its creator ([capabilities.lambda.escape_check]), so the borrow is safe. A stored function value moves with its holder through `copy` and `relocate` (section 4.4).

### 3.5 Time types

Every time type is a `Pointer` to a block that the runtime defines as a `#[repr(C)]` struct in `tero_abi` (`InstantRecord`, `DateRecord`, `TimeRecord`, `DateTimeRecord`, `YearMonthRecord`, `MonthDayRecord`, `DurationRecord`, `TimeZoneRecord`, `ZonedDateTimeRecord`). Equality is field by field ([types.equality.time]). The text form is Temporal's ([lexical.interpolation.text]).

### 3.6 Static data

Static data starts at `static_base`. It holds literal storage, constants from `Program.constants` built as values, the blocks of fieldless variants, closure descriptors, `InitArgs` and per-type tables. An address in static data is `global.get $static_base` plus a constant. Nothing in static data is freed or moved, so every address into it counts as borrowed.

### 3.7 Generated per-type functions

The emitter writes these on demand, once for each Core type that needs them. `T` is the representation of the type.

| Function | Signature | Use |
|---|---|---|
| `copy_T` | `(T, low: i32, high: i32) -> T` | Copy the parts of a value that lie in `[low, high)` to the stack top. Parts outside the range are borrowed and kept as they are. Moves a value out of a dying frame, into a task or a machine, or out as a snapshot. |
| `relocate_T` | `(T, low: i32, high: i32, delta: i32) -> T` | Add `delta` to every address in the value that lies in `[low, high)`, in place. Used after `memory.copy` moves a range. |
| `eq_T` | `(T, T) -> i32` | `PrimOp::Equal` and map keys. Structural; Decimal by value. |
| `compare_T` | `(T, T) -> i32` (-1, 0, 1) | Ordering ([expressions.comparison.ordering]). |
| `hash_T` | `(T, seed: i64) -> i64` | Map and set keys. Equal values give equal hashes. |
| `text_T` | `(T)` | Append the interpolation text at the stack top ([lexical.interpolation.text]). |
| `literal_T` | `(T)` | Append the value in Tero literal syntax at the stack top ([host.test.report]): `Stage.Firm`, `Line { amount: 12.50d }`, `3i`. |

A type whose representation holds no address needs no `copy_T` or `relocate_T`. A function that the runtime calls (`eq` and `hash` for maps, `copy` for tasks and machines) gets a table entry and a wrapper that syncs the registers.

## 4. Memory

### 4.1 Memory map

```
0 ............ 1 MiB        the runtime's Rust shadow stack (stack-first layout)
1 MiB ........ __heap_base  the runtime's static data: Registers, scheduler state
static_base .. +static_size the program's static data (section 3.6)
pool_base .... memory end   the segment pool; grows with memory.grow, never shrinks
```

`pool_base` is `static_base + static_size` rounded up to `SEGMENT_SIZE`. `tero_init` passes `static_end` in `InitArgs`. Wasm has no guard pages: address 0 is ordinary memory, and code never relies on a trap at a null address.

### 4.2 Segments and data stacks

- The **segment pool** hands out whole segments of `SEGMENT_SIZE` (64 KiB) to data stacks and regions, never to single values. A request larger than one segment's payload gets a **span** of adjacent segments. Released segments go to a free list; its head is reused first, so a stack that crosses a segment boundary back and forth takes the same segment again. A released span is split for smaller requests. Free segments never merge: acceptable for M2, which has one task; B11 owns merging adjacent free segments before many task stacks and machine regions exist (M3). Section 11, question 1, asks the owner to confirm that this is not a heap allocator in the sense of [memory.alloc.model].
- A segment starts with `SegmentHeader { previous, size }`. The payload follows.
- A **data stack** is a chain of segments with a bump pointer. Each task has one (section 4.7).
- Every allocation is 8-aligned and its size is rounded up to 8. The emitted fast path:

```wasm
;; size is a constant or a computed i32
global.get $limit  global.get $sp  i32.sub  local.get $size  i32.lt_u   ;; size > limit - sp: cannot wrap in 32 bits
if  local.get $size  i32.const site  call $rt_stack_grow  local.set $block   ;; syncs registers
else  global.get $sp  local.tee $block  local.get $size  i32.add  global.set $sp  end
```

- A **mark** is a saved `$sp`. Releasing to a mark: when `$base <= mark <= $sp`, `$sp = mark`; else `rt_stack_reset(mark)`. Segments never overlap, so the test is exact for marks in the current segment, and a mark in an earlier segment goes to the slow path.

### 4.3 Scopes

[memory.scope.extent] is Open. The backend releases memory at the end of an **activation**: the body of a function, a function value, an operation, a handler setup or a cleanup; a task; a machine step. Inner blocks, match arms and `with` regions do not release memory, whatever their `ScopeKind`.

Why: Tero has no loops, so an inner block runs at most once in an activation, and the activation bounds its memory. Releasing at inner blocks would move every boxed block result, which costs a copy and frees memory only for the rest of one activation. `ScopeKind::Source` blocks are where a release can be added later if the owner decides so; the backend then needs nothing new from the front end.

### 4.4 Returning a value

[memory.scope.return] says a returned value is built in the caller's memory. The callee's memory starts at the caller's stack top (the callee's **mark**), so everything the callee allocates is already in memory the caller will own. At the end of the activation, the emitter keeps only the result:

1. **No addresses** (`Repr` without addresses): `$sp = mark`.
2. **Result already in place**: a `View` result whose storage header is at `mark`, or a `Pointer` result whose block is at `mark` and whose type holds no address: `$sp` = the end of that storage (with its capacity) or block. Nothing is copied. This is the case of an accumulator built at the start of the activation, and of every self tail loop (section 4.5).
3. **General case** (`frame.rs`): `copy_T(result, mark, $sp)` copies the owned parts to the top, at `[c0, c1)`. Then `memory.copy(mark, c0, c1 - c0)`, `relocate_T(result, c0, c1, mark - c0)` and `$sp = mark + (c1 - c0)`. Parts below the mark are borrowed from the caller or static data and stay.
4. When the activation crossed into another segment, step 3 copies every part in the pool (`[pool_base, 2^32)`), releases to the mark, allocates the copy's size and moves it there. This is correct and slower; it happens once per segment crossing.

A failure value leaves an activation the same way as a result. Section 11, question 3, asks whether "build, then move once" meets [memory.scope.return].

### 4.5 The tail-call sequence

This is the discipline that spike S1 measured as linear in time and flat in memory: release and compact as the always-valid case, in-place reuse where the old value is dead, capacity slack on storage, and self tail calls as loops. The two-space flip is not built. All of it is in `frame.rs` and the runtime's growth functions; no other file knows it.

Input: `BlockEnd::TailCall { call, arg_modes }` and `Function.tail_group`.

**Group entries.** Every function with `tail_group = Some(g)` has two wasm functions:

- `f$outer(params..., evidence...)`: the target of every call from outside group `g`. It takes `base = $sp`, copies each parameter whose `LocalDecl.ownership` is `Owned` and that the caller passed as a borrowed value to the stack top (one copy per group entry), and calls `f$inner`.
- `f$inner(params..., evidence..., base: i32)`: the target of tail calls inside the group. `base` is the group's mark: everything at or above it belongs to the running activation.

**At a tail call**, in this order:

1. Evaluate the new arguments. A `Grow` or `RecordUpdate` with `consumes: true` writes into the storage or block of its base when the base is owned and at or above `base` (record update: read every input first, then overwrite the fields).
2. For each argument by its `ArgMode`:
   - `Scalar`: nothing to keep.
   - `Borrowed`: below `base`; nothing to keep.
   - `OwnedPassThrough`: the parameter passed unchanged; keep it where it is.
   - `Reuses(local)`: built in the storage or block of `local` (step 1); keep it where it is.
   - `Fresh`: built in this activation; keep it, possibly at a new place.
3. **Release and compact**: take the kept values in ascending order of address. Move each one down to the lowest free address at or above `base` with `memory.copy`, skipping the move when it is already there, and call `relocate_T` on it when it moved. Storage keeps its capacity slack. Then `$sp` = the end of the last kept value. Everything else the activation allocated is released.
4. Transfer:
   - A **self** tail call (`call.callee` is the running function): write the arguments to the parameter locals and `br` to the loop that wraps the body of `f$inner`. The arguments stay in wasm locals. S1 measured this as free on V8 and about 1.2x faster on JavaScriptCore.
   - Another function of the group: `return_call g$inner(args..., evidence..., base)`.
   - A function outside the group: `return_call g$outer(args..., evidence...)` after step 3 with `base` as the mark, so `g` starts at the compacted top.
   - From a suspendable function: section 5.6.

Measured (S1, Node, against a hand-written `loop`): Int sum 0.96x, array append 2.7x, string append 1.5x, record fold 2.0x, two arrays growing together with slack 4.05x. Without in-place reuse, append loops were quadratic: 19 576x at n = 10^5.

When the front end gives `Fresh` for a value that could have been `Reuses`, the program stays correct and can become quadratic. That is a missed optimisation in lowering, not a backend bug.

### 4.6 A tail call with a pending `else` mapper

`try f(x) else (error) => Wrap { error }` in tail position is a tail call ([functions.tail.else]), but the mapper must run if `f` fails, after this activation is gone (review finding 8). The backend keeps a **mapper chain** on the data stack:

1. Before step 3 of section 4.5, the emitter builds a `MapperRecord { closure, target_status, previous: Registers.mappers }` and counts the record and its closure as kept values. Then `Registers.mappers` = the record.
2. The tail call proceeds. The wasm stack does not grow.
3. Every non-tail call site that can see a failure saves `Registers.mappers` before the call. When the call returns a failure status and `Registers.mappers` differs from the saved value, the call site runs the chain from the newest record to the saved one: each mapper receives the failure and gives the new failure, whose status is the record's `target_status`. Then it restores `Registers.mappers` and routes the final failure as usual.
4. On success the call site restores `Registers.mappers`; the records die with the callee's memory.

Cost: one record (12 bytes plus the closure and its captures) per pending mapper. The data stack grows by that much per iteration of such a loop, the wasm stack does not. The semantics require every mapper to run (a mapper can use capabilities), so some memory per pending mapper is unavoidable. Section 11, question 5, asks the owner to confirm that this meets [functions.tail.guaranteed].

### 4.7 Tasks and machines

**Tasks.** Each task has a `TaskControlBlock` and its own data stack ([tasks.memory.separate]). The values of `TaskControlBlock.state` (new, ready, running, waiting, done) are ABI: suspendable code (B10) and the scheduler (B11) both read the block. They move from `tero_rt/src/task.rs` to `tero_abi` in a `feat(abi)` commit, the first commit of B11, before B10 starts.

- A child task borrows its captures from its parent: the parent is parked in `Tasks.all`, `Tasks.first` or `Tasks.within` until every child has ended ([tasks.scope.own]), and values are immutable. A program cannot tell this from a copy ([memory.copy.invisible]). Section 11, question 9.
- A result leaves a child by `copy_T` onto the parent's stack, into the slot of its item ([tasks.all.order]). Then the child's segments go back to the pool.

**Machines.** Each machine owns a region: a chain of segments with three parts.

- Two halves for the state and the context. A transition builds the new state and context in the inactive half, reading the old one, then flips and releases the old half ([memory.machine.transition]).
- An event queue. `send` copies the event in with `copy_T` ([memory.machine.copy]). The queue releases its memory when it is empty.
- A snapshot is copied out with `copy_T` onto the asker's stack.

A machine's work runs as a task that the machine owns. Its result is copied into the event queue ([machines.work.ordering]).

### 4.8 Limits

- The pool calls `memory.grow`. When it fails, the defect is [memory.defect.memory] with the site of the allocation. The host's memory maximum is 65 536 pages by default; a site may set a lower maximum for phones.
- Non-tail recursion in direct code uses the engine's call stack. Overflow is [functions.recursion.stack] with no site (section 2.10). Its depth differs by engine.
- In suspendable code the call stack is the data stack, so the limit is memory.

### 4.9 Risks that S1 did not measure

| Risk | How this design handles it | What would show it |
|---|---|---|
| Non-tail recursion that builds its result on the way back (`append(build(n - 1), n)`) | Case 2 of section 4.4: the callee's storage starts at its mark, which is the caller's top, so it is already in place, and the caller then grows it in place. Linear when the caller allocates nothing before the call; otherwise each level moves the result once (quadratic). | A benchmark of the two shapes at n = 10^5. |
| Values with interior addresses (an array of strings, a record that holds an array) | Moves use `memory.copy` plus `relocate_T`, a second pass over the owned parts. Only the general case of 4.4 and step 3 of 4.5 move values; in-place reuse moves nothing. | The S1 programs with `Array<String>` accumulators. |
| Safari | JavaScriptCore charged 5.75x for `return_call` against a loop in Bun. Self tail calls are loops; mutual recursion pays it. Not measured in Safari itself. | S6 on a real Safari. |

## 5. Calling convention

### 5.1 Direct functions

A **direct** function is one with `Function.suspends == false`. It is an ordinary wasm function:

```
params:  repr(param 0) ... repr(param n-1), then one i32 handler record per Function.evidence entry
results: i32 status (only when Function.fails is not empty), then repr(result)
```

- Captures are not parameters; only function values have them (5.5).
- `Unit` and `Never` results add no wasm result.
- A call passes `Call.evidence` resolved to handler record addresses (5.2), in the callee's order.
- A tail group member has the two entries of section 4.5.

### 5.2 Evidence and handler records

Evidence for a capability is the address of a **handler record** (i32):

```
HandlerRecord { operations: u32 table index of slot 0, environment: u32 } [ evidence of the handler's own needs: u32 each ]
```

- `operations + slot` is the table index of the operation function for `OperationSig` number `slot` of the capability. The emitter places each handler's operation functions in adjacent table entries, in slot order.
- `environment` is the address of the setup's result (or 0 when it is Unit). An operation function reads it from the record.
- The evidence that the handler's setup, operations and cleanup use is stored after the record, in the handler's `needs` order. It is the evidence in place where the `with` is written ([capabilities.with.handler_needs]).
- `EvidenceRef::Param(i)` is the i-th evidence parameter. `EvidenceRef::Installed(region)` is the record the enclosing `With` built, held in a local.
- A host handler (`HandlerKind::Host`) has a record in static data with `environment` 0, so `with native_console();` allocates nothing.

An operation call through evidence:

```wasm
local.get $record  args...  local.get $record  i32.load offset=0  i32.const slot  i32.add
call_indirect (type $operation_signature)
```

An operation function's signature is `(record: i32, params..., implicit evidence...) -> [status] repr(result)`. `OperationSig.implicit_evidence` are extra handler records that the **call site** passes, such as the `Clock` of `Tasks.within` ([tasks.within.clock]).

When the whole program has exactly one handler for a capability, the emitter may call its operations directly instead. This changes no signature.

### 5.3 With

`With { region, handler, args, evidence, setup_failure, body, suspends }`:

1. Call the setup function with `args` and `evidence`. On a failure, route it by `setup_failure`; the cleanup does not run ([capabilities.cleanup.setup_failed]).
2. Allocate the handler record on the data stack and fill it. Keep its address in the local of `region`.
3. Run `body`.
4. Run the cleanup with the record, on every exit: the body's value, a failure that leaves the region, and cancellation ([capabilities.cleanup.runs]). Regions end innermost first ([capabilities.cleanup.order]). The emitter generates the cleanup calls on each exit path; there is no run-time list of cleanups.

### 5.4 Failures

A failure is a status plus a value:

- The status is `status::FAILED_BASE + i`, where `i` is the index of the failure's type in the callee's `Function.fails` (or `OperationSig.fails`). 0 is success.
- The failure value is in `Registers.failure`. Failure types are sum types, whose representation is one i32 (a `Tag` or a `Pointer`).
- The caller maps the callee's index to its own `FailRoute` at emit time by comparing failure `TypeId`s.
- `FailExit::Function` returns the status of the running function's own index. `FailExit::Catch(region)` branches to the `Catch` block's exit with `Result.Err`. `FailAction::Map` calls the mapper first ([failures.try.else]).
- A function value never fails ([failures.lambda.no_fail]), so a closure call has no status.
- `BlockEnd::Fail` stores the value and returns the status.

### 5.5 Function values

- `Closure { function, captures, evidence }` allocates a closure block (3.4).
- A direct closure function's signature is `(closure: i32, params...) -> repr(result)`. It reads its captures and evidence from the block.
- A call is `call_indirect` through `ClosureHeader.code`. It is never a tail call ([functions.tail.function_values] is Open).

### 5.6 Suspendable functions

A function with `Function.suspends == true` is a **state machine** whose frame is on the task's data stack.

```
FrameHeader { body: table index of f$body, resume_point, parent: frame address, result_slot: address }
[ one slot per Core local, in Function.locals order ]
```

Two wasm functions:

- `f$enter(params..., evidence..., result_slot: i32, parent: i32) -> i32 status` allocates the frame, stores the parameters and evidence in their slots, and tail-calls `f$body(frame, 0, READY)`.
- `f$body(frame: i32, resume_point: i32, code: i32) -> i32 status` runs the body.

Statuses (`tero_abi::status`): `READY` (0), `PENDING` (1), `CANCELLED` (2), `FAILED_BASE + i` (16 and up). The result goes to `result_slot` (a slot in the parent's frame, or in the task control block for a task's first frame). A failure value goes to `Registers.failure`.

**Locals live in the frame.** In a suspendable function every Core local is a frame slot. Liveness analysis that keeps some in wasm locals is a later optimisation.

**Resume points.** Every call with `suspends == true`, and every `With` or `FailAction::Map` with `suspends == true`, is a resume point. Resume points are numbered 1, 2, ... in source order.

**Structured re-entry.** Core blocks are trees and Tero has no loops, so each statement, each `If` branch and each `Switch` case covers a contiguous range of resume points. `f$body` is emitted from the Core tree with one guard per construct that contains resume points: when `resume_point` is not 0, a statement outside the range is skipped, and `If` and `Switch` take the branch whose range holds `resume_point` instead of testing their condition. No CFG and no relooper are needed, and direct functions share the same expression emitter. Core IR operands are locals or literals, so no wasm operand is pending at a resume point.

**A call at a resume point:**

1. Fast path: call `g$enter(args..., result_slot = this local's slot, parent = frame)`. On `READY`, read the slot and continue. On a failure, route it.
2. On `PENDING`: store `resume_point` in the frame and return `PENDING`. Each parent does the same. The leaf that first returned `PENDING` has already stored its frame in `TaskControlBlock.innermost`.
3. On resume, the scheduler calls the innermost frame's body with `(frame, its resume_point, READY)`. When a body returns `READY` or a failure, the scheduler reads that frame's `parent` (saved before the call) and calls the parent's body with the child's status as `code`. The wasm stack never holds more than one Tero frame on resume.

**Tail calls from a suspendable function.** Pop the frame (keep the header fields in wasm locals first). To a suspendable callee: `return_call g$enter(args..., result_slot, parent)`, so the callee inherits the parent and the slot. To a direct callee: call it, store the result in `result_slot`, return `READY` (one wasm frame, bounded, because a direct callee cannot call back into suspendable code).

**Entry from direct code** never happens: a function that calls a suspendable function is suspendable.

### 5.7 Specialisation by callback suspension

The front end specialises each function with function-typed parameters by `InstanceKey.callback_suspends`, one bit per parameter. The backend emits each instance as it is given and does not specialise again. A function value whose function is suspendable has the closure signature `(closure: i32, params..., result_slot: i32, parent: i32) -> i32 status`; only an instance whose bit is set calls it that way.

### 5.8 Cancellation

Cancellation is a resume code, not a failure:

- The scheduler resumes a cancelled task's innermost frame with `code = CANCELLED`. The body jumps to the cancel path of that resume point: it runs the cleanups of the `With` regions active there, innermost first ([tasks.cancel.cleanup], [capabilities.cleanup.order]), releases its frame and returns `CANCELLED`. The scheduler passes `CANCELLED` to the parent, and so on up to the frame that owns the cancelled scope (`TaskControlBlock.cancel_until`): `Tasks.within`'s frame turns it into the failure `TimedOut`; a `Tasks.first` child simply ends.
- A `Catch` tests only failure statuses, so it never sees `CANCELLED`.
- **Where a task stops.** The runtime is single-threaded ([tasks.parallel] allows it). A task can be cancelled only while it is not running: parked in a capability call that waits, ready after such a call ended, or preempted at a safe point. Every one of these points is a capability call (section 2.6). So the cancelled task stops at a capability call and runs no more code, as [tasks.cancel.stop] and [tasks.within.stop_point] require. A synchronous capability call in a suspendable function is a safe point because the fuel check precedes it. A multi-core runtime would need a check at every capability call; this design keeps `Callee::Operation` and `Callee::Machine` visible in the emitter so that check can be added in one place.
- A cleanup that itself waits runs to its end: the task is not cancelled again inside a cleanup. Section 11, question 7.

## 6. The runtime module

### 6.1 Written in Rust, compiled once (`tero_rt`)

- Initialisation, the register file, `InitArgs`.
- The segment pool, the data-stack slow paths, region chains.
- The scheduler, task control blocks, the ready queue, the timer heap, host-operation tickets, cancellation (section 7).
- Machine regions, event queues and the machine turn loop (M3).
- Text: Int and Float to text, Decimal to text, UTF-8 and code-point scans, string search and templates.
- Numbers: Decimal arithmetic ([types.decimal.precision]), Float text ([prelude.float.text]).
- Storage operations of section 3.3 that work on bytes: growth, concat, map and set index maintenance. They take `eq_T` and `hash_T` as table indices.
- Time types and Temporal operations (later; a lazy tz table).

Every runtime function is direct: it never suspends and never calls a Tero function that can suspend.

### 6.2 Emitted per program (`tero_wasm`)

- Every Core function, as direct or suspendable code.
- `$main_task`, the program shell (section 2.3), `InitArgs` and the link section.
- Operation functions of host handlers (thin calls to `tero_host` or the runtime).
- The per-type functions of section 3.7, closure descriptors, static data.
- Checked Int arithmetic inline: `+` and `-` with a sign test, `*` with a widening check, `/` with the `MIN / -1` test, unary `-` with the `MIN` test ([memory.defect.overflow], [expressions.arithmetic.negate_overflow]).

### 6.3 Written in Tero or Core IR

Every library function that takes a function value (`Array.map`, `filter`, `reduce`, `Map.update`, sort with a comparator) is written in Tero in `tero_library` and specialised by the front end like user code. It can then suspend when its callback suspends. A Rust function cannot: it would have to stop in the middle of a Rust loop. Such Tero functions use `Grow` with `consumes` and `ArrayItem`/`ArraySlice`, so they run in linear time.

### 6.4 Linking: two modules, one memory

**Decision: the program module imports the runtime module's functions, and both import one memory and one table from the host.** The compiler does not link.

Why:

1. **No linker in the compiler.** Static linking means merging a Rust-built module into each program: renumbering functions, types, globals, table and data, or reading relocations. That is real work in the compiler bundle, and it is not needed for M1 to M3.
2. **Compile once.** `tero_rt.wasm` is built by `cargo` with the normal Rust toolchain and cached by the browser. Program modules stay small (the M1 module is a few hundred bytes), and the compiler bundle does not carry the runtime.
3. **The cost is small.** Calls from the program into the runtime are cross-instance calls, which no engine inlines. The hot paths do not cross: allocation, scope release, field access, arithmetic and the per-type functions are emitted inline. The runtime is called on segment overflow, on formatting, and on whole-collection work.
4. **Nothing is locked in.** The program module's exports and the runtime's export names do not depend on the decision. A later single-module output for [host.target] is a post-pass that merges `tero_rt.wasm` into the program (with `wasm-encoder`'s re-encoder), and it changes no ABI.

How the runtime is built (`crates/tero_rt/build.rs`): `--import-memory`, `--import-table`, `--export=__heap_base`, `--export=__data_end`. The skeleton's toolchain test instantiates the real `tero_rt.wasm` with a program module under Node and Bun.

### 6.5 Allocation inside the runtime

The runtime has no global allocator in M1. A runtime track that needs a crate that allocates adds a `GlobalAlloc` that bumps in a **scratch region** (segments from the pool) and resets it at the end of each runtime call. Allocations that must outlive a call (lazy statics in `temporal_rs`, Unicode tables) go to a **permanent region** that is never released. Risk R3 of the research report; a track that adds such a crate measures it.

## 7. Scheduler, timers, Tasks and machines

This section is a design for M3. M1 builds the run loop with only task 0, and the ABI above does not change when the rest arrives.

**Tasks.** A `TaskControlBlock` per task. Task 0 runs `$main_task`. `rt_run(fuel)`:

1. Fire due timers (steady time from `steady_now`, or the fake clock), in due-time order, then creation order.
2. Run machine turns (below) until no machine has a queued event.
3. Take the next ready task in FIFO order. Resume it (section 5.6). Count one safe point.
4. Repeat until task 0 ends (`Done`), the fuel runs out (`Yield`), or nothing is ready (`Idle` or `Stalled`).

Ready order, timer order and machine order are explicit data in the runtime, so a run is deterministic, and the "settle" of [host.test.settle] is "run steps 1 to 3 until nothing is ready".

**`native_tasks`** (`Capability.host == Some(Tasks)`, slots from `OperationSig.declaration_index`):

- `Tasks.all(items, limit, run)`: a suspendable runtime-backed operation. It allocates the result storage with `len(items)` slots on the parent's stack, starts at most `limit` child tasks (a limit below 1 is [tasks.limit.below_one]), each calling the closure on its item through the suspendable closure signature, copies each result into its slot when the child ends, starts the next item, and resumes the parent when all have ended.
- `Tasks.first`: the same, but the first `Result.Ok` cancels the other children; the parent resumes only after every child has ended ([tasks.first.form], [tasks.scope.own]).
- `Tasks.within(limit, run)`: runs `run` in the caller's task under a frame that owns a timer from the `Clock` evidence passed at the call site ([tasks.within.clock]). When the timer fires, the task is cancelled up to that frame, which then fails with `TimedOut`. A value that the function returns before it is stopped is returned ([tasks.within.late_value] is Open; section 9).
- A Tero handler for `Tasks` is an ordinary handler ([tasks.capability.replace]).

**Clock.** `native_clock`'s `wait(duration)` puts the task in the timer heap and returns `PENDING`; no host operation is needed. Durations with calendar units are [host.clock.exact_duration]. A fake clock is a Tero handler; timers then use virtual time.

**Machines.**

- `with M.run()` creates a **machine scope** object; every machine started in it belongs to it. When the region ends, the scope cancels unfinished work and timers ([machines.capability.region_end]).
- `start` allocates a region (4.7), runs `MachineInitial`, enters the start state, and returns an `Address` (slot and generation). A stale generation means the machine is gone.
- `send` copies the event into the queue and marks the machine runnable. It never waits.
- A **machine turn** takes one event ([machines.on.one_at_a_time]), calls `MachineOnEvent` for the current state (a direct function: transitions are pure, [machines.transition.pure]), and applies the outcome: stay, enter a state (cancel the state's work and timers, [machines.leave.cancel]; then start the new state's work and timers), or reject (answer a waiting `wait` with the rejection).
- Work runs as a task owned by the machine, using the evidence captured at `run()`. Its completion is queued as an event behind events already queued ([machines.work.ordering]). A completion from a state that was left carries an old generation and is dropped.
- `wait`, `snapshot` and `done` are suspendable operations: the asker parks until the machine has handled every event queued before the call.
- A machine in a final state keeps a tombstone with its final snapshot until its scope ends ([memory.machine.free] is Open).

## 8. The browser API

### 8.1 The compiler module

`tero_web` builds to `tero_compiler.wasm` (no imports). Its exports:

| Export | Signature | Meaning |
|---|---|---|
| `memory` | | the compiler's own memory |
| `tero_alloc` | `(len) -> address` | space for the input |
| `tero_free` | `(address, capacity)` | free it |
| `tero_compile` | `(address, len) -> record` | compile; `record` is `{ kind: u32, data: u32, len: u32, capacity: u32 }` |
| `tero_output_free` | `(record)` | free the output |

Input: u32 file count, then for each file a u32 length and the UTF-8 path, a u32 length and the UTF-8 text (little endian). Output `kind`: 0 a program module, 1 diagnostics as JSON, 2 unreadable input (a message).

A diagnostic in JSON: `{ kind, rule, path, start: { line, column, offset }, end, message, labels: [{ path, start, end, message }] }`. `kind` is `rule`, `undecided`, `unsupported`, `not_implemented` or `internal`. `rule` is the rule ID or `null`. Lines and columns start at 1; columns count code points; offsets are bytes.

`compile_project(&VirtualProject)` is the same function for Rust callers and tests.

### 8.2 The TypeScript package `@tero/web`

The site imports one module, `compiler/web/src/index.ts`:

```ts
export function createCompiler(): Compiler;
interface Compiler {
  compile(files: Record<string, string>): Promise<CompileResult>;
  dispose(): void;
}
type CompileResult = { ok: true; module: Uint8Array } | { ok: false; diagnostics: Diagnostic[] };

export function runModule(
  program: Uint8Array,
  output: (stream: "stdout" | "stderr", text: string) => void,
  fuel?: number,
): RunHandle;
interface RunHandle { stop(): void; done: Promise<RunEnd> }
type RunEnd =
  | { kind: "exit"; code: number }
  | { kind: "defect"; defect: { rule: string; site: { path: string; line: number; column: number } | null } }
  | { kind: "stopped" } | { kind: "stalled" } | { kind: "error"; message: string };
```

`web/src/abi.ts` is generated from `tero_abi` by `tero_web::render_typescript`; a test fails when it is stale.

### 8.3 Worker protocol

Compile worker (`compile-worker.ts`), one per `Compiler`:

- page → worker: `{ type: "compile", id, files }`
- worker → page: `{ type: "compiled", id, result: CompileResult }`

Run worker (`run-worker.ts`), one per run:

- page → worker: `{ type: "run", program, runtime: WebAssembly.Module | null, fuel }`, `{ type: "stop" }` (soft stop)
- worker → page: `{ type: "output", stream, text }` for every write, then exactly one `{ type: "end", end: RunEnd }`

`RunHandle.stop()` is the hard stop: it terminates the worker and resolves `done` with `stopped`. Output is posted as it is written, so a program in a long pure computation still shows its output.

### 8.4 Build and packaging

- `compiler/web/scripts/build-wasm.sh` runs `cargo build --profile web --target wasm32-unknown-unknown -p tero_web -p tero_rt` and copies the results to `compiler/web/dist/tero_compiler.wasm` and `dist/tero_rt.wasm`. The `web` profile is `release` with `opt-level = "z"`, LTO, one codegen unit and `panic = "abort"`.
- The package exports its TypeScript sources (`"exports": { ".": "./src/index.ts" }`). Vite compiles them, bundles the workers from `new Worker(new URL("./x.ts", import.meta.url), { type: "module" })`, and emits the two wasm files from `new URL("../dist/....wasm", import.meta.url)`. No `wasm-bindgen` and no npm dependencies.
- The sources use only erasable TypeScript, so Node 22.6+ and Bun run them directly; the toolchain test does.
- Skeleton sizes (web profile, front end mostly empty): `tero_compiler.wasm` 203 KB (56 KB gzip), `tero_rt.wasm` 1.2 KB.

## 9. Open and Draft rules the backend meets

| Rule | Status | What the backend does |
|---|---|---|
| [memory.scope.extent] | Open | Releases at the end of an activation, a task and a machine step only (4.3). |
| [memory.scope.captured] | Open | A stored function value's captures move with it through `copy` and `relocate` (3.4). |
| [memory.copy.cost] | Open | Copies happen only at the places listed in 4.4 to 4.7. No limit, no report yet. |
| [memory.machine.free] | Open | Tombstone with the final snapshot until the machine's scope ends (section 7). Owner. |
| [memory.defect.report] | Open | Playground: rule ID and `path:line:column`, no exit status (2.10). Native: undecided. Owner. |
| [memory.defect.proven] | Open | No compile-time diagnostic; the defect happens at run time. |
| Every rule in `Program.undecided` | Open | `Expr::Undecided` compiles to a stop that reports its Open rule and span through `tero_host.defect`, like a defect (`CONTRACT.md` 6.9). A program that never reaches it runs normally. |
| [failures.defect.list] | Open | Only the rules in the Reference are defects; anything else that stops the program is an internal error (2.10). |
| [functions.tail.handlers] | Open | The front end makes no `TailCall` under a `With`; the backend makes an ordinary call. |
| [functions.tail.function_values] | Open | Closure calls are ordinary calls, never `return_call_indirect`. |
| [functions.tail.else] | Provisional | A tail call with a mapper chain (4.6). Owner: question 5. |
| [capabilities.cleanup.defect] | Open | No cleanup runs after a defect: the host stops the run at once. Owner. |
| [host.cancel.signal] | Open | The Stop button is a hard stop with no cleanups (2.8). Owner. |
| [host.wasm] | Open | M1: `Console` only; `read_line` gives `Option.None` (end of input, [host.console.read_line]). M3 proposal: `Clock`, `Tasks`, `Random` ([host.random.native] through `crypto.getRandomValues`), `Args` and `Env` from the page. Owner. |
| [host.clock.not_positive] | Open | M3: `wait` with zero or a negative duration yields once and returns. Owner. |
| [host.clock.exact_duration] | Draft | A duration with calendar units given to `wait`, a timer or `Tasks.within` is that defect. |
| [host.console.no_fail] | Provisional | Writes to the page cannot fail; the playground never reports this defect. |
| [types.map.duplicate] | Open | At run time a duplicate key in a map value keeps the first position and the last value; a set keeps the first item. Owner. |
| [tasks.first.error_order] | Open | Item order (deterministic). Owner. |
| [tasks.first.empty] | Open | `Result.Err` with an empty array, from [tasks.first.all_fail] with no runs. Owner. |
| [tasks.within.late_value] | Open | The value is returned: the single-threaded scheduler cannot stop a function that does not reach a capability call (5.8). Owner. |
| [tasks.within.stop_point] | Draft | Followed by construction (5.8). |
| [tasks.limit.below_one] | Provisional | Defect, raised by the runtime with the call's site. |
| [machines.after.same_moment] | Open | The front end rejects it; the runtime fires equal timers in creation order if they ever exist. |
| [machines.after.not_positive] | Open | Same as [host.clock.not_positive]. Owner. |
| [machines.done.already_ended] | Open | `done` on a machine in a final state answers at once from its tombstone. Owner. |
| [machines.capability.other_region] | Open | An address from another `run()` region is not checked in M3. Owner. |
| [machines.wait_event.never] | Draft | Followed. |
| [machines.capability.region_end] | Draft | Followed (section 7). |
| [memory.eval.statements] | Draft | Statements run top to bottom, each to its end. |
| [expressions.arithmetic.negate_overflow] | Draft | Defect on unary `-` of the smallest Int. |
| [capabilities.with.statement_cleanup], [capabilities.with.setup] | Draft | Followed (5.3). |
| [lexical.interpolation.text] | Provisional | Followed. A Float is written as the shortest text that reads back, with a point and digits on both sides and no exponent, when its form is fixed. A whole number, a number that needs an exponent, NaN, an infinity and -0 stop the program with this rule at the interpolation or the `Float.to_string` call, as the compile-time evaluator does (question 10). |
| [host.entry.exit_code] | Provisional | A code outside 1 to 255 is that defect, at `main`'s site (2.9). |

## 10. Tracks

Each track works in its own worktree and branch from the integration branch, edits only the files it owns, and adds a test for each behaviour. "Done" means its tests pass and the gates of section 0 pass after integration with the other tracks of the same milestone. Tests that compile a whole program need the front end; until it lowers that program, a track builds `tero_core::Program` values by hand in its tests (`tero_wasm/tests/`), which is how the backend tracks run in parallel with the front-end tracks.

| Track | M | Owns | Input → output | Done when | Must not touch | Parallel with |
|---|---|---|---|---|---|---|
| **B1 Runtime core** | **M1** | `tero_rt/src/*` except the files of B7, B11, B12, B13 | `InitArgs` → register file, segment pool, `rt_stack_grow`, `rt_stack_reset`, `rt_run` with task 0 only, `rt_write_int`, `rt_set_exit` | A hand-written program module that allocates across three segments, writes Ints, and exits, runs under the web host; [memory.defect.memory] fires at the memory maximum | `tero_abi` (except by `feat(abi)`), `tero_wasm` | B2, B3 |
| **B2 Emitter core** | **M1** | `module.rs`, `program.rs`, `function.rs`, `text.rs`, `handlers.rs` (host handlers), `lib.rs` body of `emit` | Core IR → module: shell, `$main_task`, `InitArgs`, direct functions, `Let`/`Block`/`If`, literals, `Interpolate` of Int and String, `With` of `Host(Console)`, operation calls through records, `return_call` for `TailCall` between different functions, site table | A hand-built Core IR of `programs/hello` (plus an Int interpolation and a tail call) emits a module that validates and prints under Node and Bun with B1's runtime; then the real `hello` once T10 lowers it | `tero_rt`, `web/` | B1, B3 |
| **B3 Web** | **M1** | `tero_web/**`, `compiler/web/**` | the TS package, workers, build script, a Vite example page in `compiler/web/example/` | `createCompiler().compile(hello)` then `runModule` prints `Hello, Tero` and exit 0 in a browser and in a Bun test; Stop works on an infinite recursion | `tero_wasm`, `tero_rt` | B1, B2 |
| B4 Values | M2 | `values.rs`, `typefns.rs`, `typefns/`, `layout.rs` shapes, `text.rs` (from B2) | records, sums, unions, `Switch`, field reads, `ArrayItem`, `ArraySlice`, every per-type function | Valid examples of chapters 6 and 9 that print run and match their expected output | `frame.rs`, runtime | B5, B6, B7, B8 |
| B5 Failures and handlers | M2 | `failures.rs`, `handlers.rs` (defined handlers) | statuses, `FailRoute`, `Catch`, `BlockEnd::Fail`, setup, environment, cleanup on every exit, the main failure report | Chapters 11 and 12 programs: cleanups run once and in order on success and failure; uncaught failure prints the literal and exits 1 | `values.rs`, runtime | B4, B6, B7, B8 |
| B6 Function values | M2 | `closures.rs` | closures, captures, evidence capture, descriptors, `call_indirect` | `Array.map` written in Tero with a capturing lambda runs | other emitter files | B4, B5, B7, B8 |
| B7 Numbers and text | M2 | `arith.rs`, `tero_rt/src/{decimal,float,int}.rs` | checked Int, Float, Decimal; text forms | [memory.defect.overflow] at each operator; Decimal and Float differential tests against an oracle | other files | B4, B5, B6, B8 |
| B8 Storage and intrinsics | M2 | `intrinsics.rs`, `tero_rt/src/{storage,string,map}.rs`, time records in `tero_abi` by `feat(abi)` | section 3.3, `Grow`, `MatchTemplate`, the Core-tier intrinsics | Map and Set order and lookup tests; append loops linear at n = 10^5 | `frame.rs` | B4 to B7 |
| B9 Frames and tail calls | M2 | `frame.rs` | sections 4.4 to 4.6: releasing an activation whose result or failure holds addresses (M1 keeps them until the caller's activation ends), and `TailCall` with `Fresh`, `Reuses` and `OwnedPassThrough` arguments (M1 lowers only `Scalar` and `Borrowed`) | Both are lowered; the S1 programs P1 to P5 and P7, written in Tero, run flat in memory and linear in time; a function returning a string 10^5 times in a tail loop keeps memory flat; a `try ... else` tail loop at depth 10^6 | other files | after B4 starts `relocate_T`; in parallel otherwise |
| B10 Suspension | M3 | `suspend.rs` | section 5.6, 5.8 | A hand-built state machine resumes from three depths; cancellation runs cleanups in order | runtime scheduler | B11 |
| B11 Scheduler and Clock | M3 | `tero_rt/src/{scheduler,timers,ops}.rs`, the M3 host imports in `web/` | section 7 (tasks, timers, host operations), `Idle` in the host | `Clock.wait` works in a browser and under a fake clock with exact settle order | `suspend.rs` | B10 |
| B12 Tasks | M3 | `tero_rt/src/tasks.rs`, `native_tasks` operations in `handlers.rs` | `Tasks.all`, `first`, `within` | Chapter 14 examples, including cancellation and `TimedOut` | other files | after B10 and B11 |
| B13 Machines | M3 | `machines.rs`, `tero_rt/src/machines.rs` | section 7 machines, 4.7 regions | Chapter 13 examples | other files | after B10 and B11 |

**M1 subset: B1, B2 and B3**, in parallel. The integration order is B1, B2, B3. M1 is done when `programs/hello` and a variant with `"{count} items for {name}"` (an Int and a String) compile in the browser, run in a Web Worker, print, and exit with status 0, with the final ABI of this file.

## 11. Questions for the language owner

Each has the choice this backend made until the owner decides.

1. **Is a segment pool a heap allocator** in the sense of [memory.alloc.model]? Choice: no. It hands whole segments to stacks and regions, never memory to one value.
2. **[memory.scope.extent]**: which forms free memory? Choice: activations, tasks and machine steps (4.3).
3. **[memory.scope.return]**: does "build directly in the caller's memory" allow building in the callee's part of that memory and then moving the result once? Choice: yes (4.4).
4. **Does "stack space" in [functions.tail.guaranteed] include the data stack?** Choice: yes; the discipline of 4.5 keeps it flat for every argument that the front end marks correctly.
5. **A tail call with a pending `else` mapper** keeps one mapper record per level on the data stack (4.6). Does that meet [functions.tail.guaranteed]? Choice: yes for the wasm stack; the records are data.
6. **[memory.defect.report]**: the playground reports the rule ID and position and no exit status. What should a native host print, and with which status?
7. **Cleanups during cancellation**: may a cleanup that runs because of cancellation wait and call capabilities? Choice: yes, and the task is not cancelled again inside it ([tasks.cancel.stop] against [capabilities.cleanup.runs]).
8. **[host.wasm]**: confirm the browser's capabilities (section 9 row).
9. **[tasks.memory.separate]** says captures are copied into a task. The backend lets child tasks borrow them, because the parent waits and values are immutable, so no program can tell. Confirm that the rule describes what a program sees, not the mechanism.
10. **Float text**: [lexical.interpolation.text] says "shortest text that reads back", but not the form: `1.0` or `1`, when to use an exponent, and how NaN and infinity are written.
11. **Stack overflow position**: the engine reports a wasm call-stack overflow without a position. Is a defect without a position acceptable?
12. **A program that waits forever** (no ready task, no host operation, no timer, `main` not ended): the playground reports `stalled`. Is that a defect, and which rule?
13. **Duplicate map keys at run time** ([types.map.duplicate]): first position, last value?
14. **[tasks.first.error_order]** and **[tasks.first.empty]**: item order, and `Result.Err([])`?
15. **A zero or negative wait** ([host.clock.not_positive], [machines.after.not_positive]): yield once and return?
16. **Fuel**: the backend has no step limit and runs pure code until it ends or the user stops it. Confirm that the playground needs no step limit.
17. **Stop**: is a hard stop with no cleanups the right meaning of the Stop button ([host.cancel.signal], [capabilities.cleanup.defect])?

## 12. Requests to the front end

The amendments on `feat/compiler` (`8e2e283` to `7262988`) already give the backend most of what the review findings ask for: `BlockEnd::TailCall` with `ArgMode`, `Operand::Local.last_use`, `LocalDecl.ownership`, `Function.tail_group`, `Grow` and `RecordUpdate` with `consumes`, `ArrayItem`, `ArraySlice`, `MatchTemplate`, `ScopeKind`, `InstanceKey.callback_suspends`, `OperationSig.declaration_index`, `type_args` and `implicit_evidence`, `Capability.host`, `HostCapability::Tasks`, `FailAction::Map.suspends`, `With.suspends`, `Call.defects`, intrinsic defects and `UNIVERSAL_DEFECTS`. The backend is designed on those types. Below is what it still needs.

### 12.1 How the backend reads the new fields (please confirm in `CONTRACT.md` section 6)

The prose of section 6 still describes the old IR (`Call.tail`, "every `Block` is a scope"). Until it is rewritten, the backend reads the fields so:

1. `BlockEnd::TailCall`: the only form of a guaranteed tail call. `arg_modes[i]` describes `call.args[i]`. `Reuses(l)` means the argument was built by a `Grow` or `RecordUpdate` with `consumes: true` whose base is `l`, and `l` is dead after it. **Confirmed** (`CONTRACT.md` 6.4).
2. `Function.tail_group`: the functions that tail-call each other share a number; a call into the group from outside is never a `TailCall`. **Confirmed, with the definition corrected:** a group is a connected component of the `TailCall` graph with edge direction ignored (it was "strongly connected"), so a `TailCall` never leaves its group and a call into a group from outside is an ordinary `Call` (6.4).
3. `LocalDecl.ownership`: for parameters, `Owned` means the group's tail calls pass this argument as `OwnedPassThrough`, `Fresh` or `Reuses` (the external entry copies a borrowed argument once, 4.5). **Confirmed.** Every local has an ownership, not only parameters (6.2).
4. `Operand::Local.last_use`: true at the last read of the local on every path through the function. **Confirmed, worded exactly:** true at a read after which no path reads the local again (6.2).
5. `ScopeKind`: `Source` marks a block that the Reference calls a scope; `Synthetic` blocks are lowering artefacts with no lifetime meaning. **Confirmed.** A local in a `Synthetic` block belongs to the nearest `Source` block (6.2).
6. `InstanceKey.callback_suspends[i]`: bit i is for the i-th parameter of function type. When the bit is false, every function value passed there is direct. **Confirmed** ("direct" meaning it never waits; 6.7).
7. `OperationSig.declaration_index` is the operation's position in its effect declaration; the backend uses the position in `Capability.operations` as the slot (5.2), and `HandlerKind::Defined.operations[slot]` must match it. **Confirmed.** `Callee::Operation.operation` is that slot too (6.6).
8. `OperationSig.implicit_evidence`: the call site passes this evidence; `Call.evidence` of an operation call holds exactly these, in this order. **Confirmed** (6.6).
9. `Call.defects` lists every rule the call can break, beyond `UNIVERSAL_DEFECTS`; the backend gives the call one site and passes it to the runtime. **Confirmed** (6.9).

### 12.2 Changes the backend still needs

| # | Request | Why | Finding | Needed by |
|---|---|---|---|---|
| R1 | One Core `Handler` per (handler declaration, `CapabilityId`): `with h() for Db<Primary>` and `for Db<Replica>` give two `Handler`s, or `With` names the `CapabilityId` it provides. | A handler record has one operation table (5.2); two tags of one capability are two `CapabilityId`s. | 27 | M2 |
| R2 | `FailAction::Map.mapper` is always an `Operand::Local` bound by `Let` to an `Expr::Closure` in the same function, or add the `FunctionId` to `FailAction::Map`. | The mapper chain (4.6) and suspension of the mapper need its function statically. | 7, 8 | M2 |
| R3 | State that a `TailCall` may carry `FailAction::Map` routes, and that the front end never drops the tail call because of them. | The backend implements 4.6 for them; [functions.tail.else] is Provisional. | 8 | M2 |
| R4 | `ArgMode::Fresh` and `Reuses` only for values whose storage or block is at or above the group's base, and `Borrowed` only for values below it. Give `Ownership` to every local, not only parameters. | The compaction of 4.5 trusts these modes; a wrong `Borrowed` keeps dead memory, a wrong `Fresh` moves a value the caller owns. | S1 6.2 | M2 |
| R5 | Mark the operations of host capabilities that wait (`Clock.wait`, `Console.read_line` when interactive, `Http`, `Fs`), in `tero_library` next to `host_defects`, and set `Call.suspends` from that table. | The backend and the front end must agree on which host operation is a suspendable leaf (2.7). | 7 | M3 |
| R6 | Every implicit invocation that can wait sets the matching flag: handler setup and cleanup (`With.suspends`), mappers (`FailAction::Map.suspends`), callbacks (`callback_suspends`), machine-region teardown and the joins of `Tasks`. A function with any such flag true has `suspends: true`. | A direct frame must never be on the stack at a suspension (5.6). | 7, 26 | M3 |
| R7 | The machine callbacks' conventions: for each `FunctionKind::Machine*`, its parameters (machine parameters, context, state fields record, event), its result (the outcome sum with the context update and the target state's fields), and that `MachineWorkStart` and timer durations take the evidence captured at `run()` as their evidence parameters. | The runtime calls them through the table with a fixed signature (section 7). | 30 | M3 |
| R8 | Done in `CONTRACT.md` 6.9: `Expr::Undecided` stops the program and reports its rule like a defect; `Program.undecided` lets the playground show the uses before a run. | — | 34 | M1 |
| R9 | Keep `TypeDef.name` the name a program writes in a literal, without type arguments, and `VariantDef.name` the variant's name. | `literal_T` prints `Option.Some { value: 3i }` for the main failure report ([host.test.report]). | — | M2 |
| R10 | Give `Stmt::Do` and `Expr::Grow`, `RecordUpdate` and `Closure` a span, or state that the enclosing statement's span is the defect site for an allocation. | Every allocation can break [memory.defect.memory]; the backend uses the nearest span (2.10). | 31 | M2 |

Parts of this contract that assume these requests: 4.5 (R4), 4.6 (R2, R3), 5.2 (R1, 12.1 item 7), 5.6 and 5.7 (R6), 2.7 and 7 (R5), 7 machines (R7), 2.9 and 3.7 (R9).
