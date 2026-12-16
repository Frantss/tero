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
| `ixdtf` 0.6.7 | `tero_rt` | ISO time, duration and zone syntax for [prelude.time.from]. No allocation, no imports. | yes |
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
| `expect.rs` | B8 | `Expect.equal` and `Expect.not_equal` on Int, Bool, String, Unit, the time types and sums whose variants have no fields, `Expect.at_most` and `Expect.at_least` on Int, String and the ordered time types, and their brands: the compared type is `Call.type_args[0]`, ordinary equality or comparison, a defect ([expressions.comparison.duration_order]) at the call when a duration comparison is unordered, and `literal_T` of both values only on a failure; the internal intrinsic `expect_literal<T>` that `Expect.every` and `Expect.some` call for the first failing item, on the same types as `Expect.equal`, one `literal_T` call |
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
| `undecided` | `(rule: i32, site: i32)` | Stop at an Open rule. Report `undecided` with the rule and source location. Never returns. | M3 |
| `defect` | `(rule: i32, site: i32)` | Stop the program with a defect. Never returns: the host throws. | M1 |
| `explicit_defect` | `(rule: i32, site: i32, address: i32, len: i32)` | Stop for [memory.defect.explicit]. Read the exact UTF-8 reason from the String view before throwing. Never returns. | M3 |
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
| `rt_write_float`* | `(value: f64, site: i32) -> i32` | Append the text of a Float at the stack top and advance `$sp` (the caller reserves 40 bytes). The text is the shortest digits that `Float.parse` reads back as the same value, in plain decimal notation with `.0` kept, and an exponent from 10^21 or below 10^-6 (`0.001` gives `0.001`, `3.0` gives `3.0`, `-0.0` gives `-0.0`, 10^21 gives `1.0e21`). Returns `number_status::OK`, or `DEFECT` for NaN and the infinities, for which `Float.parse` accepts no text ([lexical.interpolation.text]). The caller raises that defect. | M2 |
| `rt_write_float_literal`* | `(value: f64, site: i32) -> i32` | As `rt_write_float`, but in Tero literal syntax for a failure or test report: a point with at least one digit after it, the whole part grouped by `_` in threes, no exponent, no suffix (the caller writes `f`). Returns `DEFECT` for NaN, the infinities and a value whose literal needs more than 39 bytes. | M2 |
| `rt_write_decimal`* | `(low: i64, high: i64, site: i32)` | Append the text of a Decimal, scale kept (the caller reserves 32 bytes). | M2 |
| `rt_decimal` | `(op: i32, a_low: i64, a_high: i64, b_low: i64, b_high: i64) -> i32` | A `DecimalOp`. Returns the address of a `NumberResult` in runtime memory, valid until the next number call: `low` and `high` hold a Decimal (or the Int of `ToInt` in `low`; `Normalize` removes trailing zeros so that equal values have one form), `status` is `number_status`. For `Round` `b_low` is the places. | M2 |
| `rt_decimal_compare` | `(a_low: i64, a_high: i64, b_low: i64, b_high: i64) -> i32` | -1, 0 or 1 by numeric value ([types.equality.decimal]). | M2 |
| `rt_float` | `(op: i32, a: f64, b: f64) -> f64` | A `FloatOp`: `Exp`, `Ln`, `Power` and `Round` (half away from zero). | M2 |
| `rt_float_compare` | `(a: f64, b: f64) -> i32` | -1, 0 or 1 in the total order of [prelude.float.compare]. | M2 |
| `rt_parse` | `(kind: i32, text: i64) -> i32` | `Int.parse`, `Float.parse` or `Decimal.parse` of a String view. Returns a `NumberResult`: `ABSENT` for `Option.None`; a Float is in `low` as bits. | M2 |
| `rt_sum` | `(kind: i32, items: i64) -> i32` | `Int.sum` or `Decimal.sum` of an Array view. Returns a `NumberResult` with `DEFECT` on the first overflowing addition from left to right for `Int` ([prelude.int.defects]) or an out-of-range sum for `Decimal` ([prelude.decimal.empty]). | M2 |
| `rt_write_time`* | `(kind: i32, value: i32, site: i32)` | Append the Temporal text of the time value whose block is at `value` and advance `$sp` by its exact length. `kind` is a `time_kind`. The caller reserves `TIME_TEXT_MAX_BYTES` (192), plus the length of the zone name for `ZonedDateTime` and `TimeZone`. | M2 |
| `rt_duration_compare` | `(left: i32, right: i32) -> i32` | The order of two `DurationRecord` blocks by length, a day being 24 hours ([expressions.comparison.duration_order]): -1, 0 or 1. `DURATION_UNORDERED` (2) when a duration has years, months or weeks and the two are not equal unit by unit: the caller raises the defect at its site. | M2 |
| `rt_task_group`* | `(items: i64, limit: i64, callback, entry, copy, input_stride, output_stride, first, result, site: i32) -> i32` | Start bounded workers for all or first. Entry and copy are absolute table indices. | M3 |
| `rt_within`* | `(duration, parent, body, slot, site: i32) -> i32` | Install a deadline frame on the calling task and return its address. | M3 |
| `rt_clock_watch`* | `(frame, clock, entry: i32)` | Use the supplied Clock record’s `wait` in place of a native alarm. The frame joins this wait on every exit. | M3 |
| `rt_within_end`* | `(frame, code: i32) -> i32` | Disarm the deadline, detach the frame, translate its cancellation into TimedOut. | M3 |
| `rt_task_poll` | `() -> i32` | Check active deadlines before an operation. Return READY or CANCELLED. | M3 |
| `rt_time_field`* | `(kind: i32, value: i32, field: i32, site: i32) -> i64` | `TimeField` getter. Returns an Int, a packed string view or a zero-extended Bool or zone pointer. Strings and zones have independent storage (CONTRACT §6.12). | M3 |
| `rt_time`* | `(op: i32, a: i64, b: i64, c: i32, site: i32) -> i32` | `TimeOp` with a count, packed view or zero-extended block pointers. Returns the result block, or zero for a text failure or a [prelude.time.defect] at the call. | M3 |
| `rt_machine_open`* | `(scope: i32)` | Initialise a region and give it a fresh address generation. | M3 |
| `rt_machine_start`* | `(scope, parameters, site: i32) -> i64` | Copy parameters, initialise context and enter the first state. | M3 |
| `rt_machine_ask`* | `(scope: i32, address: i64, operation, event, reply, layout, ended, site: i32) -> i32` | Queue an event or request. Return a status, using the call's failure order. | M3 |
| `rt_machine_close`* | `(scope: i32) -> i32` | Cancel and join every worker before releasing the region. | M3 |
| `rt_wait` | `(duration: i32, site: i32) -> i32` | Park the current task until the steady deadline. A zero or negative duration reads no clock and yields: the task goes to the back of the ready queue ([host.clock.not_positive]). | M3 |
| `rt_op_begin` | `(response: i32, site: i32) -> i32` | Register the current task and the address of its three response words (pointer, byte length, status). Returns the ticket. | M3 |
| `rt_next_deadline` | `() -> i64` | The steady time of the next timer, or -1. | M3 |
| `rt_op_buffer` | `(ticket: i32, len: i32) -> i32` | Space for the answer of a host operation, on the waiting task's stack. | M3 |
| `rt_op_complete` | `(ticket: i32, status: i32)` | The host operation ended; make its task ready. | M3 |

Frame rows (B9, M2, ABI 3). All arguments and results are i32. The mapper calls of 4.6 sync the registers.

| Name | Signature | Meaning |
|---|---|---|
| `rt_walk_top` | () → address | Top live value-walk slot, or 0. Save it as the walk's floor. |
| `rt_walk_push` | (site) → address | Push 16 scratch bytes on a separate segment chain, or raise [memory.defect.memory] at site. |
| `rt_walk_pop` | () → address | Invalidate the top slot, release its segment if empty, and return the new top. |
| `rt_copy_lookup` | (address, length) → address | Find a forwarded block (length 0) or view. Different slices can start at the same byte. Zero means missing. |
| `rt_copy_record` | (address, length, destination, site) | Add a forwarding entry to the scratch table. |
| `rt_copy_end` | () | Return the forwarding table to the pool. |
| `rt_frame_room`* | (mark) → bytes | Payload remaining in the segment containing the mark. |
| `rt_frame_slide`* | (mark, roots, count, first) | Slide each segment's live `FrameRoot { address, size }` blocks in address order, writing back addresses; release dead segments. If first is nonzero, keep the new chain beginning at that payload above them. |
| `rt_frame_peak`* | (mark, reset) → bytes | Test probe: 1 sets the floor to mark and resets; 0 samples and returns the peak; 2 samples and returns live bytes. Segment headers and unused ends do not count. |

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
| `rt_map_rehash` | `(view, kind, equal, hash)` | Record every entry of the view in its index, which the caller has zeroed. A map or set constant in static data has its entries and a zeroed index; `tero_init` calls this for each one that has an index, after it adds `static_base` to the addresses that the static data holds and after `rt_init`. `equal` and `hash` are as in `rt_map_find`. It allocates nothing. | M2 |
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
{"abi":3,"static_size":4096,"table_size":12,
 "rules":["memory.defect.memory","functions.recursion.stack","memory.defect.overflow","host.entry.exit_code","tasks.limit.below_one","host.clock.exact_duration","tasks.first.empty","tasks.first.error_order","tasks.within.late_value","host.clock.not_positive","machines.after.not_positive","machines.after.same_moment","machines.done.already_ended","machines.capability.other_region","prelude.int.defects"],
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
    case RunStatus.Stalled: return defect(RUNTIME_RULES.Stalled);
  }
}
```

| `RunStatus` | Value | Meaning |
|---|---|---|
| `Done` | 0 | Task 0 ended. The exit status is set. |
| `Idle` | 1 | No task is ready. At least one task waits for a host operation or a timer. |
| `Yield` | 2 | The fuel ran out at a safe point. Ready tasks remain. |
| `Stalled` | 3 | No task is ready, no host operation is pending and no timer is set, but task 0 has not ended. Reported as the defect [host.run.stalled]; section 11, question 12. |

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

The playground shows a defect as `defect [<rule ID>] at path:line:column`. For [memory.defect.explicit] it appends `: ` and the exact reason. What a native host prints and its exit status are Open ([memory.defect.report]).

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

- `NonZero<T>` is its inner type. A brand is a Core type of its own with the layout of its inner type (`Program.brands`): every operation takes the layout and the kind of the inner type, and only `literal_T` writes the brand's name.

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

Conventions of the blocks. Every `reserved` field is zero. An `Instant` holds `seconds` as the floor of its epoch nanoseconds divided by 10^9, and `nanosecond` from 0 to 999 999 999. A `ZonedDateTime` is an `InstantRecord` at offset 0 and a `TimeZoneRecord` at offset 16, whose `offset_seconds` is the UTC offset at that moment. A `TimeZoneRecord` has `kind` `TIME_ZONE_OFFSET` when its identifier is a fixed UTC offset such as `+01:00`, and `TIME_ZONE_NAMED` otherwise. Its `name` is the view of the identifier, in static data or in a storage of its own, so a `TimeZone` and a `ZonedDateTime` hold an address and move with `copy` and `relocate` like a record that holds a String. Two zones are equal when their kinds and names are equal; two `ZonedDateTime` values are equal when their moments and zones are equal, and ordered by moment. A time value built from a literal is a block in static data when it holds no name, and a block on the data stack when it holds one.

### 3.6 Static data

Static data starts at `static_base`. It holds literal storage, constants from `Program.constants` built as values, the blocks of fieldless variants, closure descriptors, `InitArgs` and per-type tables. An address in static data is `global.get $static_base` plus a constant. Nothing in static data is freed or moved, so every address into it counts as borrowed.

**Constants.** Compound constants share immutable child storage from evaluation through Core. In each emission pass the emitter visits the reachable nodes in postorder with an explicit stack. It caches the image of each node by its identity and Core type. Each incoming edge writes a pointer or view into the parent. Each physical address slot appears once in the relocation table, and each indexed storage appears once in the rehash list.

Repeated static record and variant keys have a read-only lookup table by block offset. A slot gives the exact structural class (zero for a value containing NaN) and the effect of hashing that subtree on any incoming seed. Mixing a word computes `(seed + word) * prime` modulo 2⁶⁴. Composing these steps in field order gives `seed * factor + hash`. A generated key walker can therefore skip a shared subtree without changing the result for an equal, dynamically built key. Equality compares classes, never hash codes.

A scalar, a Bool, a Decimal and a fieldless sum are immediate operands. A record, a sum with fields and a time value are blocks; a String, an Array, a Map and a Set are storages with `capacity == used`, so a growing operation always copies them. Static data does not know `static_base`, so an address that it holds is an offset from the start of static data, and the emitter keeps the byte offset of each such word in a relocation table, also in static data. `tero_init` adds `static_base` to every listed word before `rt_init`. A Map or Set of more than 8 entries has its entries and a zeroed index; after `rt_init`, `tero_init` calls `rt_map_rehash` for it, so the hash of a key is computed once, by the code that every later lookup uses. A constant is never written: [CONTRACT.md] 6.4 gives it provenance `Static`, `rt_storage_grow` refuses to extend storage that has no spare room or lies below the floor, and `rt_map_insert` writes a value in place only when the map's header is at or above the floor. A constant that is a function value, a failure union or an address is not a program value that can exist, so no constant has one.

### 3.7 Generated per-type functions

The emitter writes these on demand, once for each Core type that needs them. `T` is the representation of the type.

| Function | Signature | Use |
|---|---|---|
| `copy_T` | `(T, low: i32, high: i32) -> T`; B9 adds `delta: i32` and sharing (4.4) | Copy the parts of a value that lie in `[low, high)` to the stack top. Parts outside the range are borrowed and kept as they are. Moves a value out of a dying frame, into a task or a machine, or out as a snapshot. |
| `relocate_T` | `(T, low: i32, high: i32, delta: i32) -> T` | Add `delta` to every address in the value that lies in `[low, high)`, in place. B9 does not use it: a relocation pass shifts a shared block twice (4.4). |
| `eq_T` | `(T, T) -> i32` | `PrimOp::Equal` and map keys. Structural; Decimal by value. |
| `compare_T` | `(T, T) -> i32` (-1, 0, 1) | Ordering ([expressions.comparison.ordering]). |
| `hash_T` | `(T, seed: i64) -> i64` | Map and set keys. Equal values give equal hashes. |
| `text_T` | `(T)` | Append the interpolation text at the stack top ([lexical.interpolation.text]). |
| `literal_T` | `(T)` | Append the value in Tero literal syntax at the stack top ([host.test.report]): `Stage.Firm`, `Line { amount: 12.50d }`, `3i`, an Int and a Decimal with the integer part grouped in threes, `12_345i` and `12_345.50d` ([lexical.number.grouping]), a brand as its constructor `Code { value: 7i }`, a function value as `<function>`, and `Duration`, `TimeZone`, `YearMonth`, `MonthDay` and `ZonedDateTime` as a call of their `from`: `Duration.from("PT1H")`. |

**Collections ([expressions.comparison.collections]).** `eq_T` of an Array compares the lengths, then the items in order. Items that hold no address are compared in a loop; items that do are one range job on the walk stack, whose `remaining` word holds the count left, shifted by one, with the low bit set for an 8-byte item, so the job steps both arrays without a second slot. `eq_T` of a Map or a Set compares the lengths, then looks up each key of the left value in the right one with `rt_map_find` (one lookup per item) and compares the values of a map: a value that holds addresses is a job. `hash_T` of an Array mixes the length and then the items in order. `hash_T` of a Map or a Set adds the hashes of its entries, so values that are equal in any insertion order hash equal.

A type whose representation holds no address needs no `copy_T` or `relocate_T`. A function that the runtime calls (`eq` and `hash` for maps, `copy` for tasks and machines) gets a table entry and a wrapper that syncs the registers.

**Walking compound values.** The entry saves the scratch top, runs one step, then drains the jobs above that floor. A step visits a single block. It emits leaf operations directly and queues child slots in reverse order, so the last field consumes the current job before adding its own. A range job advances one element at a time. A job holds the table slot of the field operation, the address of the field, and either a second address for equality or a stride and remaining count. No address into a popped job survives the pop.

Copy jobs patch fields in the new block, returning already shifted addresses. Look up each shared source before copying. Record the result when another branch can still reach it; the last outstanding branch of an acyclic graph cannot revisit its own ancestors. Closure descriptors schedule captures on the same walk. Equality discards queued siblings on a mismatch. Hashing threads the seed through jobs in field order. The literal bound sums jobs; the writer represents adjacent identical delimiters with a repeat count. A list with a scalar head and recursive last field thus needs constant traversal space, including the closing braces. The output and the copied value occupy their own storage.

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

- The **segment pool** hands out whole segments of `SEGMENT_SIZE` (64 KiB) to data stacks and regions, never to single values. A request larger than one segment's payload gets a **span** of adjacent segments. Released spans go on an address-ordered free list. Coalesce both neighbors and rewind the pool frontier when the free span reaches it. Take an exact fit before splitting a larger span. Section 11, question 1, asks the owner to confirm that this is not a heap allocator in the sense of [memory.alloc.model].
- A segment starts with `SegmentHeader { previous, size, previous_sp }` aligned to 8 (16 bytes, ABI 3). On a stack, `previous_sp` is the live end of the preceding segment when the link was made or compacted. The payload follows.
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

[memory.scope.extent] (Provisional) is the extent that the Reference states. The backend releases memory at the end of an **activation**: the body of a function, a function value, an operation, a handler setup or a cleanup; a task; a machine step. Inner blocks, match arms and `with` regions do not release memory, whatever their `ScopeKind`.

Why: Tero has no loops, so an inner block runs at most once in an activation, and the activation bounds its memory. Releasing at inner blocks would move every boxed block result, which costs a copy and frees memory only for the rest of one activation. `ScopeKind::Source` blocks are where an earlier release can be added: the Reference doesn't require one ([memory.reuse.in_place]), and the backend then needs nothing new from the front end.

### 4.4 Activations, marks and releasing a value

Sections 4.4 to 4.6 cite the numbered "backend obligations for ownership" of `CONTRACT.md` 6.4 as O1 to O7. In brief: O1, borrowed storage lies outside the activation and is never overwritten; O2, the external group entry gives each owned parameter its own copy; O3, `$copy<T>` is a deep, independent copy; O4, call results and failures have unknown origin; O5, only `consumes: true` writes into a base; O6, a fresh constructor has independent root storage; O7, a tail frame keeps and relocates every reachable activation-local part of every kept argument and pending mapper.

**Marks.** Every activation has one **mark**, the value of `$sp` when it starts.

- In a function outside a tail group, an operation, a handler setup and a cleanup, the mark is `$sp` in the prologue, held in a local.
- In a tail group (4.5), `f$outer` takes `$sp` as the group's **base** and passes it to `f$inner`. Every member of the group uses `base` as its mark, and a tail transfer never changes it.
- Everything in `[mark, $sp)` belongs to the activation: this is **activation-local** memory. Everything below the mark, in static data or in another task belongs to someone else and is never written (O1).

**Moving deep values.** B9 changes `copy_T` to `(T, low: i32, high: i32, delta: i32) -> T`. It copies the parts that lie in `[low, high)` to the stack top, and writes every address that points into the copy already shifted by `delta`. The copy is then moved as one block by `delta` with `memory.copy`, and no relocation pass is needed. A part that the value reaches twice, which an immutable value may do (`Pair { a: p, b: p }`), is copied once: `copy_T` keeps a forwarding table, an open-addressing map from source address to copy address that the runtime keeps in scratch memory and releases after the copy. Without the table a copy of a shared graph is a tree and can grow exponentially, and a relocation pass would shift a shared block twice. Types whose values cannot reach one address twice, such as flat types and strings, skip the table.

**Range.** `copy_T` takes a range `[low, high)` and copies only the parts inside it. For a release they get `[mark, $sp)` when `$base <= mark`, that is, when the activation has not left the segment of its mark. Otherwise they get `[pool_base, 2^32)`, which also copies borrowed parts in the pool. That is correct, because copies are invisible ([memory.copy.invisible]), and it costs one extra copy per segment crossing.

**Segment boundaries.** The single `memory.copy` below requires the copy to fit in one source segment and in the remaining space of the mark's segment. Otherwise discard the tentative copy and copy once into new segments with zero delta; `rt_frame_slide` links them above the retained roots. Root-only arguments in different segments slide within their own segments; no move crosses a header. Only a segment with a retained root or the mark survives. Segment order is chain order, not numeric address order.

**Two kinds of value.** The emitter decides the kind statically, from the type:

- **Root-only**: a scalar, or a value of a *flat* type in the sense of `tero_core::analysis`: a record whose fields are scalars, an array or set of scalars, or a map of scalars to scalars. Only its root block or storage can be activation-local.
- **Deep**: every other type that holds addresses. Any part of it can be activation-local. A `$copy<T>` result is `Fresh` and deep (O3), and a call result can hold anything (O4).

**Releasing at the end of an activation.** A release happens at the body's `Yield` and at every failure exit (4.6), after the cleanups of the regions that the exit leaves. The value that leaves is the result or the failure value.

1. **No addresses** (a `Repr` without addresses, or a `Tag` failure): `$sp = mark`.
2. **Root-only and already at the mark**: a flat `View` whose storage header is at `mark`, or a flat `Pointer` whose block is at `mark`. Then `$sp` = the end of that storage (with its capacity) or block, and nothing moves. This is the normal end of a self tail loop whose accumulator stayed at the base (4.5).
3. **Otherwise**:
   1. `c0 = $sp`.
   2. `v' = copy_T(v, low, high, mark - c0)` copies the activation-local parts to the top, at `[c0, c1)`, with addresses already shifted.
   3. `memory.copy(mark, c0, c1 - c0)`.
   4. `$sp = mark + (c1 - c0)`.

   Parts outside the range stay where they are and stay valid (O1, O4).

Why step 3 may overwrite `[mark, c0)`: after the copy, nothing in the activation is live. Every scope of the body has ended, handler records die with their regions, and the caller sees only `v'`. `memory.copy` handles the overlap.

Cost: one copy and one relocation of the value's activation-local parts per return. This replaces what B2 and B5 do today, which is to leave `$sp` where it is when the value holds addresses.

### 4.5 The tail-call sequence

Input: `BlockEnd::TailCall { call, arg_modes }`, `Function.tail_group` and `LocalDecl.ownership`. A `TailCall` always targets a member of its own group (`CONTRACT.md` 6.4).

**Group entries.** Every member `f` of a tail group has two wasm functions:

- `f$outer(params..., evidence...)` is the target of every ordinary call. It sets `base = $sp`. It gives each parameter whose ownership is `Owned` an independent deep copy, `copy_T(p, pool_base, 2^32)`, even when two parameters receive the same value (O2). Then it calls `f$inner` and returns its result, which is already released to `base` (4.4). When the group's callers expect a status and the callee returns none, `f$outer` adds `READY`.
- `f$inner(params..., evidence..., base: i32)` is the target of the group's tail calls. Its body is wrapped in a `loop` for self tail calls.

**At a tail call, in this order:**

1. **Evaluate** the arguments and the evidence. A `Grow` or `RecordUpdate` with `consumes: true` reads every input first, then writes into its base's storage or block when that storage is at or above `base`, and copies otherwise (O5; B8's floor test). A `consumes: false` operation always builds disjoint storage.
2. **Push the mappers** (4.6) when the call has `Map` routes. This copies every activation-local part of the mapper captures out of the activation, so that step 4 may overwrite them.
3. **Classify** each argument by its `ArgMode`:

   | Mode | Its storage | Kept |
   |---|---|---|
   | `Scalar` | none | no |
   | `Borrowed` | wholly below `base` or static: lowering proved it, or inserted `$copy` | no; never written (O1) |
   | `OwnedPassThrough` | at or above `base` | yes |
   | `Fresh` | root created in this activation | yes |
   | `Reuses(l)` | the storage or block of `l`, at or above `base` | yes |

   The kept arguments have disjoint activation-local storage, and it is also disjoint from the mapper captures (`CONTRACT.md` 6.4). Every other byte in `[base, $sp)` is dead: the tail call ends every scope of the frame, and no handler record exists, because no `TailCall` stands under a `With` of the same function.
4. **Compact** the kept arguments:
   1. Compute `d`, the end of the root-only area after step 2, from the root-only sizes without moving anything. Set `c0 = $sp`. For each **deep** kept argument, `a' = copy_T(a, base, c0, d - c0)`. The copies are at `[c0, c1)`, above every source, and their addresses already point to where they will be.
   2. Take the **root-only** kept arguments in ascending order of root address, with a cursor at `base` at the start. Move each root block, or each storage with its header and its full capacity, down to the cursor with `memory.copy`. Skip the move when the root is already there. After a move, write the new address into the argument; a `View` keeps its length and flag. Then move the cursor to the end of the root, rounded up to 8. At the end the cursor equals `d`. A destination never overlaps an unmoved source, because sources are in ascending order and each destination is at or below its source.
   3. `memory.copy(d, c0, c1 - c0)`. The deep arguments are now `a'`.
   4. `$sp = d + (c1 - c0)`.

   Why overwriting is safe: steps 4.2 and 4.3 write only in `[base, $sp)`. Before them, every live activation-local byte that a deep argument or a mapper can reach has been copied above `c0` or out to the mapper stack. The root-only roots are disjoint, and nothing else in `[base, c0)` is live. Borrowed parts are below `base`, so no write range contains them (O1, O7).
5. **Transfer:**
   - A **self** tail call stores the arguments in the parameter locals and does `br` to the loop of `f$inner`.
   - A call to another member `g` does `return_call g$inner(args..., evidence..., base)`.

A synchronous transfer from a function with a wasm result to a `Never` function has incompatible wasm result lists. After compaction, call the inner entry with the same base. Only a failure can return, in which case forward its status with zero result slots. The transfer can occur at most once in a tail chain: from `Never` only another `Never` result fits. Recursive transfers still use `return_call` or `return_call_indirect`.

**Failure lists.** When the caller's and the callee's ordered failure lists are identical, there are no routes, and the status passes through unchanged. Otherwise every failure has a `Map` route, which is either an explicit `else` or an identity forwarder, and 4.6 applies.

**Cost per step:**

- A root-only argument already in place costs O(1). An accumulator at the base that grows in place never moves: this is a `Reuses` of a flat array, string, map or set, or a scalar record update (S1 (d) and (e), linear).
- A root-only `Fresh` value moves its root once per step (S1 (b)), which keeps memory flat and costs a constant per step when the value has a constant size.
- A deep argument is copied and relocated once per step. For a growing deep accumulator this is quadratic. Section 4.10 says how tier 2 recovers it.
### 4.6 Failures, the mapper stack and the failure path

**Failure exit.** An activation that ends with a failure runs the cleanups of the `With` regions the exit leaves, innermost first. It then releases to its mark as in 4.4, with the failure value as the value that leaves, stores the value in `Registers.failure` and returns the status. B5 keeps `$sp` on this path today; B9 adds the release.

**The mapper stack.** Each task has a second bump stack, the **mapper stack**, built from pool segments like the data stack. Pending mappers live there, never on the data stack. On the data stack, each pushed record would pin memory under the tail arguments: a growing accumulator could no longer stay at the base, and 4.5 would become quadratic.

B9 adds these with one `feat(abi)` commit:

- `TaskControlBlock` fields `mapper_sp`, `mapper_limit`, `mapper_base`. `Registers.mappers` stays the address of the newest frame, or 0.
- `MapperFrame` replaces `MapperRecord`:

```
MapperFrame { previous: u32, size: u32, base: u32, routes: u32, source: u32, target: u32 } [ closure: u32 per route that has a mapper ]
RouteTable  { count: u32 } [ Route { mapper: i32 (closure index, or -1 for identity), target: u32 } x count ]
```

  `source` and `target` are static failure lists (one u32 token per failure type, in `fails` order) of the callee and of the caller. `routes` is a static `RouteTable` for the tail-call site, or 0 for an **identity frame**. `base` is the base of the group activation that pushed the frame.
- `RuntimeImport` rows (all syncing): `rt_mapper_frame(size: i32, site: i32) -> i32` allocates a frame on the mapper stack. `rt_mapper_enter()` and `rt_mapper_leave()` swap the data-stack registers with the mapper stack's, so that ordinary allocation and `copy_T` write to the mapper stack in between. `rt_mapper_release(head: i32)` frees every frame newer than `head`.

**Pushing (step 2 of 4.5).** At a tail call whose routes are not all plain `Exit(Function)`:

1. **Identity collapse.** When every route is an identity forwarder, and the newest frame is an identity frame with `frame.base == base`, set `frame.source` to the callee's failure list and push nothing. A run of identity transfers in one group activation therefore keeps one frame, and mutual recursion across differing failure lists runs in constant memory.
2. Otherwise call `rt_mapper_frame`. Fill `previous = Registers.mappers`, `base`, `routes` (0 when every route is identity), `source` (the callee's list) and `target` (the caller's list). Then `rt_mapper_enter()`. For each route with an `else` mapper, build its closure block there, and give each capture `copy_T(capture, base, $sp_data, 0)`, where `$sp_data` is the data stack's top saved by `rt_mapper_enter`. Then `rt_mapper_leave()` and `Registers.mappers` = the frame.

Why this is safe and complete. `CONTRACT.md` 6.4 makes each tail mapper capture one of three things: a scalar, a value proven to lie wholly outside the activation, or a dedicated last-use result of `$copy<T>`. The capture and all its descendants belong to the pending mapper. `copy_T` with the range `[base, $sp_data)` copies every activation-local part of that graph into the mapper stack and leaves the parts outside the activation where they are (they stay alive until the call site that applies the mapper, O1). After the push, nothing the mapper reaches is in `[base, $sp)`, so step 4 of 4.5 may overwrite the originals. The whole capture graph moves, not only the closure block. This settles the review's suspicion that captures dangle. The mapper's evidence is parameters of the running function, which lie below `base`.

**Applying at the call site.** Every ordinary `Call` whose callee is a member of a tail group that has a `TailCall` with `Map` routes (a static fact) does this:

1. Before the call, save `h = Registers.mappers`.
2. **Success:** when `Registers.mappers != h`, call `rt_mapper_release(h)`.
3. **Failure** with status `FAILED_BASE + i`, where `i` indexes the failing function's list. While `Registers.mappers != h`, take the newest frame `f`:
   - Identity frame: `i` = the index in `f.target` of `f.source[i]`.
   - Otherwise take route `r = f.routes[i]`. When `r.mapper >= 0`, call closure `r.mapper` on `Registers.failure`; its result, built on the caller's data stack, becomes `Registers.failure`. Then `i = r.target`.
   - `Registers.mappers = f.previous`.

   Then `rt_mapper_release(h)`, and route `i` through the call's own `on_failure`. After the loop, `i` indexes the list of the function the call site called, so the usual routing of 5.4 applies. Mappers run innermost first, and each mapped type is renumbered in its caller's list before an older mapper sees it (`CONTRACT.md` 6.4).

A mapper that suspends (`FailAction::Map.suspends`) makes the call site suspendable (M3, B10). Cancellation releases the mapper stack to the head that the cancelled frame saved (B10).

**Cost.** One frame per pending `else` mapper: 24 bytes, plus 4 per mapper, plus the closure and the copies of its captures. That is inherent, because every mapper must run and a mapper can use capabilities. Identity forwarders cost at most one frame per run of identity transfers. Section 11, question 5.
### 4.7 Tasks and machines

**Tasks.** Each task has a `TaskControlBlock` and its own data stack ([tasks.memory.separate]). The values of `TaskControlBlock.state` (new, ready, running, waiting, done) are ABI: suspendable code (B10) and the scheduler (B11) both read the block. `tero_abi::task_state` defines the values; the generated web ABI exports them as `TaskState`.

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

### 4.9 Risks

| Risk | State after B9 tier 1 | What shows it |
|---|---|---|
| Non-tail recursion that builds its result on the way back (`Array.append(build(n - 1), n)`) | Quadratic. The call result has unknown origin (O4), so the grow does not consume it and copies it. Each level's release (4.4, step 3) moves it once more. At n = 10^4 Ints that is about 5·10^7 element copies. Tier 2.4 fixes it. | The test in 4.11, item 3. |
| Values with interior addresses | Correct through the deep path (4.4, 4.5). Quadratic when they grow in a loop, until tier 2.3. | 4.11, items 1 and 2. |
| Safari | JavaScriptCore charged 5.75x for `return_call` against a loop, in Bun. Self tail calls are loops, and mutual recursion pays the cost. Not measured in Safari itself. | S6 on a real Safari. |
| A flat 100 000-step pipe takes about 50 s in a debug build | Lowering or validation, not the backend: request R16. | A release-build profile of the front end. |

### 4.10 Recovering reuse

**Tier 1, which B9 builds for milestone 2.** Sections 4.4 to 4.6 with the Core analysis as it stands. Every program and every library function runs correctly. The costs:

| Shape | Time | Memory |
|---|---|---|
| Int sum; record fold with scalar fields; S1 P5 and P6 | linear | flat |
| `Array<Int>` append, `Set<Int>` and `Map<Int, Int>` insert, a generic loop at `Int` | linear (in place at the base) | ≤ 2.5 × the result |
| Two flat arrays that grow together (S1 P7) | linear (capacity slack) | ≤ 4 × the result |
| Arrays of records or strings; a generic loop at a record type | quadratic: lowering copies the accumulator with `$copy`, and 4.5 moves it deep every step | flat (2 × the result) |
| A string built by interpolation in a loop | quadratic: new storage every step (measured: 9.7 s at 4·10^4 pieces) | flat |
| `map`, `map_indexed`, `filter`, `flat_map`, `flatten` and `sort`, all through `reduce` | quadratic: the accumulator comes back from a closure call, so it is copied every step, and so is the callback | flat |
| Non-tail recursion that builds on the way back | quadratic (4.9) | ≤ 2 × the result |

**Tier 2.** Each item gives the rule, what the front end must add or prove (these are requests, listed again in 12.3), the gain, and its place in the order.

**2.0: an unchanged parameter is never copied.** Rule: at a tail call, an argument that is a non-`Owned` parameter passed on unchanged is `Borrowed`, and lowering never wraps it in `$copy`. O1 already proves that it lies outside the activation. Today `reduce` copies `combine`, and with it the closure's captures (`left` and `right` in `sort`), at every step. Front end: lowering only; the validator already accepts `Borrowed` for a parameter below the mark. Gain: removes an O(captures) copy per step from every library loop that takes a callback. Order: first.

**2.1: library loops without `reduce`.** Rule: write `map`, `map_indexed`, `filter`, `flat_map`, `flatten` and the merge of `sort` as their own tail loops, whose accumulator is a local `Grow` with `consumes: true`. `sort` merges with `merge(left, right, i, j, acc)`. With the current analysis this makes them linear whenever the appended item is scalar or a projection of a borrowed input:
- `filter` of any type, and `sort` merging any type, because their items are `ArrayItem`s of borrowed parameters;
- `map`, `map_indexed` and `flat_map` whose callback returns a scalar.

`map` whose callback returns a record stays quadratic until 2.3. Front end: library sources only (the owner of `tero_library`). Gain: sorting 10^4 Ints goes from about 3·10^8 element copies (accumulator plus captures, at every step of every merge) to about 1.4·10^5. Order: with 2.0.

**2.2: consuming interpolation.** Rule: when the first part of an `Interpolate` is a last-use read of an `Owned` `String` local `acc`, lowering emits `Grow { op: Concat, base: acc, consumes: true }` of the text of the other parts, and the result is `Reuses(acc)` at a tail call. The backend already appends to strings in place. Front end: lowering, plus a validator rule that treats this form like any consuming grow. Gain: S1 P4 measured 1.5x a hand-written loop, against 9.7 s at 4·10^4 pieces today. Order: with 2.0.

**2.3: owned trees and incremental compaction.**

The M2 backend can already pin a growing spine. At a self transfer with a single kept argument, a final `$copy` of a just-built variant can transfer the variant instead when its last field is the last use of the corresponding owned parameter and every other field is address-free. The argument mode is `Fresh`; the field's last use proves independence, not the tail operand's last use. No mapper can retain the old parameter. The backend compares the stack top immediately before the constructor with the saved iteration top. When equal, every new byte belongs to the new node. The entire previous spine stays reachable, including across segment links. This costs O(1) per transfer. When the only owned parameter is also the result and the stack top still equals the iteration top, every live block already belongs to the result and release needs no traversal. Temporaries, aliases, more kept roots and unknown origins use full compaction.

**Design (M3).** Three facts. The analysis in `tero_core` derives each one, and the validator checks it again without sharing code with the analysis. An **iteration** of a group activation starts at the entry of `f$inner` and at each self transfer; a part is **old** when it existed when the iteration started, and **new** otherwise.

- (a) **Transfer** (R14a). An operand of `Record`, `Variant`, `Set`, `Map`, an `Array` item, a `Grow` argument, a `RecordUpdate` field or a closure capture that is a last-use read of an `Owned` local is moved into the container, which stays `Fresh`; a consuming grow of it stays `Reuses`. Validator: such a read of a private local counts as separate storage. Any other read of a private local still makes the container uncertain.
- (b) **Element copy** (R14a). When a tail argument has no provable mode and the same block defines it by one of these constructors or by a consuming `Grow` or `RecordUpdate`, the analysis wraps each operand of unknown origin in `$copy<T>`, also inside constructors of that block that the definition takes at their last use. Only when that does not prove the mode is the whole argument copied. The validator needs nothing new: a `$copy` result is private.
- (c) **Frontier** (R14b). `TailCall.frontiers[i]` says which parts of argument i can be new: `Whole` (no claim; the default), `Clean` (no old part reaches a new part), or `Appended(l)` (the argument is the storage of `l`, an old array, extended by consuming `Append` or `Concat`: items below the length of `l` are the items of `l` and reach only old parts, items from that length on are `Clean`). Only a consuming update writes into an old part, so the validator tracks one state per local: `Old` (parameters, captures, literals, constants, scalars and projections of `Old` values), `Clean`, `Appended(l)` and `Dirty`. A consuming `Append` or `Concat` of an array whose items hold addresses gives `Appended(l)` from an `Old` base `l` or an `Appended(l)` base when its arguments are `Old` or `Clean`. Any other consuming update gives `Clean` when what it writes holds no address and its base is `Old` or `Clean`, and `Dirty` otherwise. Every other expression is `Clean` when no operand and no called closure is `Appended` or `Dirty`, and `Dirty` otherwise. Branches join equal states, `Old` with `Clean` gives `Clean`, and anything else gives `Dirty`. `Clean` requires `Old` or `Clean`; `Appended(l)` requires that exact state and the mode `Reuses`; `Whole` is always accepted.

Rule, backend (B9b), at a self transfer:
- `f$inner` keeps three locals: `kept`, which is `$sp` at the start of each iteration; `live`, the bytes pinned from `base`; and `grown`, an upper bound on the dead bytes among them since the last full compaction. `[base, kept)` is pinned.
- **Incremental step**, when every deep kept argument has `Clean` or `Appended`, `kept` lies in the current segment, the segment has room for `2 × ($sp - kept)` more bytes (a copy is never more than twice its source), and `2 × grown ≤ max(live, 4 KiB)`. An old root that grew in place past `kept` (a storage extended by moving `$sp`) raises the step's floor to its end.
  1. Every root in `[floor, $sp)` (a root-only kept argument, or the storage of an `Appended` argument) slides down to `kept` with its full capacity, in ascending address order as in 4.5 step 4.2; `d` is where the last one ends.
  2. Before the slide, copy up with the range `[kept, c0)` and the delta `d - c0`: a `Clean` argument with `copy_T`, which stops at old parts because none of them reaches a new part; for `Appended(l)`, each item from the length of `l` on, written back into its slot.
  3. Slide, `memory.copy(d, c0, c1 - c0)` and set `$sp = c1 + d - c0`. `live` grows by `$sp - kept`, which is all reachable. `grown` grows by the storage an `Appended` root left behind when it moved.
- **Dropped parameters.** A pinned part becomes dead only when the owned parameter that reached it is dropped: not passed on, not the base of a `Reuses`, and not held by a kept argument along the path to the transfer (a `$copy` holds nothing). Before the step, `grown` grows by each dropped parameter's activation-local bytes: its root size when it is root-only, and otherwise the size of a measuring copy that is released at once. Each dropped byte is measured once, so this is amortised O(1).
- **No move**, when `kept` lies in an earlier segment or the room check fails: nothing moves, `[kept, $sp)` joins the pinned region, and both `grown` and `live` count its bytes through the segment chain.
- Otherwise do the full compaction of 4.5 step 4, then set `live` to the bytes from `base` to `$sp` and `grown` to 0.
- At the end, when the only owned parameter is the result (a pointer or a view) and nothing was allocated since `kept`, the result is released in place without a copy, as for the spine above.
- Mutual transfers, `Whole` arguments, deep `Map` and `Set` inserts, `Prepend` and consuming updates of deep record fields keep the full compaction.

Why it is safe: a part below `kept` changes only through a consuming update, whose base was a last use, so only its result reaches the written slots. `Clean` and `Appended` say exactly which slots of the kept arguments can reach new parts, and the step copies everything new that those slots reach. Everything else in `[kept, $sp)` is dead. Cost: what the iteration created, plus one full compaction each time the dead bytes reach half of the pinned bytes, which is amortised O(1) per allocated byte. The pinned region is at most twice its live bytes (plus 4 KiB) before a full compaction; with capacity slack and the copy of a full compaction, peak memory stays within 5 × peak live + 16 KiB (`tests/frame_pinned.rs`).

Measured (Node, `cargo run -p tero_wasm --example scaling`), ms at 10^4 / 10^5 / 10^6: `Array.map` Int to record 2.3 / 21 / 289 (was 2 660 at 10^4); appending records 2.0 / 20 / 286 (was 2 683 at 10^4); a record of `Array<String>` kept in a history (n = names alive) 3.2 / 32 / 391; `G<String>` list 2.7 / 26 / 267; recursive field first 1.1 / 10 / 91; a tree 3.7 / 33 / 377. `tests/frame_reuse.rs` counts the copy walker's steps at 10^4 and 10^5.

Gain: arrays of records and strings, generic loops at record types, and `map` over records go from O(n² · item) to O(n · item). The expected cost is 3 to 5 times a hand-written loop (the shape of S1 (e); not measured with deep values). Order: third, first after milestone 2.

The `fix/fa2` assessment agrees on difficulty, and so does this design:
- Arrays of records are **medium**: exclusive transfer is (a), disjointness from surviving roots is (c), and relocating only the reachable owned records is the written-slot rule.
- Arrays of strings are **medium to hard**, because string payloads and views must be tracked. The written-slot rule above avoids the traversal of the prefix.
- `reduce`, `map` and `filter` are **hard** through verified consuming callbacks and owned returns (2.4). That is why 2.1 specialises the known callbacks away instead: the library writes its own loops.
- General `copy_T` compaction alone is safe and stays quadratic. That is tier 1.

**2.4: owned returns and owned callbacks.** Rule, front end:
- (a) A summary per function instance, `returns_owned`: every `Yield` is a `Fresh` value, or a last-use `Owned` local that no parameter can reach. A call to such an instance gives an `Owned` result, not one of unknown origin.
- (b) Function values are specialised by an ownership bit per parameter and for the result, as `InstanceKey.callback_suspends` does for suspension. A callback that consumes its first argument and returns an owned value lets `reduce` keep its accumulator `Owned`, and its tail argument becomes `Reuses`.
- (c) The validator checks each summary against the body, and checks that a call site that treats a result as `Owned` calls only instances that carry the bit.

Gain: user `reduce` with a non-scalar accumulator, and non-tail recursion that builds on the way back, become linear. Order: last; it is the largest front-end change.

**Pull into milestone 2: 2.0, 2.1 and 2.2.** They are front-end and library changes, and B9 needs nothing more for them. The estimates below take the rate from the one measurement: 9.7 s for about 8·10^8 piece copies at 4·10^4 pieces, which is about 12 ns per copied element.

- **Sorting 10^4 numbers** costs about 3·10^8 element copies today, which is 1 to 4 s depending on how much of it is bulk `memory.copy`. A visitor sees a hang. After 2.0 and 2.1 it is about 1.4·10^5 element moves, under 10 ms.
- **Building a report string in a loop**: 5 000 lines is about 9.7 s × (5 000 / 40 000)² ≈ 0.15 s, and 20 000 lines about 2.4 s. After 2.2 it is linear and under a millisecond. 2.2 is a small lowering change.
- **Mapping over a few thousand items**: Ints are linear after 2.1. Over 3 000 records, tier 1 costs about 4.5·10^6 deep element copies ≈ 55 ms, and over 10^4 records ≈ 0.6 s. That is slow, not broken, so 2.3 waits for the start of milestone 3.

### 4.11 The tests that prove B9 done

They run under Node with the real runtime (`tero_web/tests` or `tero_wasm/tests`). Memory is the peak of `$sp` above the activation's mark. B9 adds a high-water mark to the runtime and reads it through `probes.rs`. Time growth is the ratio of median times at n = 10^5 and 10^4: at most 14 means linear. Memory growth is the ratio of peaks: at most 1.1 means flat.

1. **The S1 programs written in Tero**, at n = 10^3, 10^4 and 10^5 (P1, P3, P5 and P6 also at 10^6), each with its value checked:

   | Program | Time | Peak data stack above the mark |
   |---|---|---|
   | P1 Int sum | linear | 0 |
   | P2 append to `Array<Int>` | linear | ≤ 2.5 × the result's storage |
   | P3 record fold, scalar fields | linear | ≤ 64 B |
   | P4 string of pieces | tier 1: quadratic, recorded and not asserted; linear after 2.2 | ≤ 2 × the result |
   | P5 mutual recursion, 72 B temporary | linear | ≤ 256 B |
   | P6 4 104 B temporary per step | linear | ≤ 8 KiB |
   | P7 two arrays together | linear | ≤ 4 × the results |
   | P2 with `Array<String>` and with an array of records | correct at 10^3; quadratic copies, recorded | ≤ 2 × the result |

2. **Library functions**: every prelude function that takes or returns an `Array`, `Map`, `Set` or `String` runs on 10^4 Ints and on 10^3 records, with the values checked against a reference written in the test. The `stages` program and the `reduce`-based functions run from source.
3. **Deep non-tail recursion** that builds on the way back: `build(n) = Array.append(build(n - 1), n)` at n = 5·10^3 with Ints, and with records. The value is correct, and after the call the stack holds only the result: peak after return ≤ the result plus 8 KiB.
4. **Failures and cleanups under a memory ceiling** (host maximum 256 pages, 16 MiB):
   - A tail loop of 10^6 steps that allocates 4 KiB per step and then fails through `Exit(Function)`: the failure value is correct, and the peak is ≤ 1 MiB.
   - Mutual recursion of 10^6 steps across differing failure lists (identity forwarders) that fails at the end: it runs under the ceiling with at most 2 mapper frames.
   - A `try ... else` tail loop at depth 10^5 whose mapper captures a `$copy` array: the failure is the 10^5-deep wrap, the mappers run innermost first (the test checks the order), and the captured values are intact after every compaction.
   - The same loop at depth 10^7 ends with the defect [memory.defect.memory] and a site, not a trap.
   - An ordinary call that allocates 1 MiB and fails, under a handler with a cleanup and inside `catch`, called 10^3 times in a tail loop: each cleanup runs once and in order, and the peak is ≤ 4 MiB.
   - After a loop with deep mapper chains returns normally, the mapper stack is empty.
5. **Mutations.** `frame.rs` keeps each step in its own function. A hidden entry, `tero_wasm::emit_with_mutation(program, sources, Mutation)`, which `tero_web` never calls, skips one step. For each of these, a named test of items 1 to 4, 6 or 7 must fail: `ResultRelease`, `FailureRelease`, `OuterEntryCopy`, `DeepCopyUp`, `RootSlide`, `CopyDelta`, `CopySharing`, `MapperCopyOut`, `MapperReleaseOnSuccess`, `MapperReleaseOnFailure`, `IdentityCollapse`. `tests/frame_mutations.rs` holds the table of mutation and test, and runs it.
6. **The front end's generated programs.** The 2,048 seeded programs of `crates/tero_lower/tests/ownership/` are compiled and run under Node. Each must give the evaluator's value, or the defect that the evaluator's fault stands for. The mutated Core facts of `mutate.rs` stay rejected by the validator, so they never reach the backend.
7. **Coverage of O1 to O7.** `CONTRACT.md` 6.4 marks five of the seven obligations untested or partly tested on the backend side. B9 closes all seven with an address test each. Each test reads addresses and the stack top through `probes.rs`, not only values:
   - **O1**: after a tail loop and after a return, every borrowed argument keeps its address, lies below the mark, and its bytes are unchanged (a checksum before and after).
   - **O2**: one value passed as two `Owned` parameters gives two roots at different addresses, and consuming one leaves the other unchanged.
   - **O3**: `$copy` of a record that holds an array of strings and a closure with captures gives a graph that shares no address with its source, and a source that reaches one part twice gives a copy that reaches its copy twice, with no more blocks than the source.
   - **O4**: a call that returns its argument, a projection of it, and a closure that captures it, made after a tail compaction in the callee: each result stays valid and the argument is untouched.
   - **O5**: `RecordUpdate` with `consumes: false` gives a block at a new address and leaves the base's bytes unchanged. This closes the record row of O5.
   - **O6**: every constructor (record, variant, array, map, set, interpolation, closure) gives a root that no other live value's root shares.
   - **O7**: one tail loop that uses all five argument modes and has a pending `else` mapper whose captures are `$copy` results. Its values are checked after 10^4 steps, the peak stays flat, and every kept root is at or above `base`.

### 4.12 The front end's evaluator and this design

`crates/tero_lower/tests/ownership/eval/stack.rs` is the front end's executable reading of 4.4 to 4.6. Where it and this design differ:

| Point | Evaluator | This design | Which is right |
|---|---|---|---|
| Compacting a tail frame | Marks every cell reachable from the kept roots and the pending mapper records, then slides the live cells down in place, keeping their order, with a forwarding index per cell (`compact`). | Deep values are copied up with `copy_T`, root-only roots slide down, then the deep block moves (4.5, step 4). | Both meet O7 and give the same values. The evaluator's in-place mark-compact needs object boundaries in `[mark, $sp)`, which wasm memory does not have: a block has no header that says its type or size. Only a type-directed copy can find the parts. The design is right for the backend; the evaluator is right as the reference meaning. |
| Releasing a returned value | Copies the value with floor `mark`, then compacts it to the mark. Nothing moves when the root is at the mark and no field points at or above it, which is checked at run time. | The same three cases (4.4). Case 2 uses a static test (flat type) instead of a run-time scan. | Equivalent. A run-time scan of an array's fields costs O(n) per return, so the backend keeps the static test. |
| Where pending mappers live | On the data stack, as `Pending` cells that every later compaction of the group keeps as roots. | On a separate mapper stack (4.6). | Same values and same order of application. On the data stack every pending record is traversed at every later transfer, which is quadratic in the number of pending mappers, and records pin memory under a growing accumulator. The design is right on cost. |
| Identity forwarders | One `Pending` record per forwarder. | A run of identity transfers collapses into one frame. | Both correct: an identity forwarder has no captures and no effect except renumbering. The collapse is an optimisation that the evaluator need not model. |
| What a mapper owns | Only captures marked `copied` (results of `$copy`) are traversed. | Every activation-local part of every capture is copied to the mapper stack. | Equivalent under the validator, which allows only scalars, captures proven outside, and dedicated `$copy` results. The design does not depend on that check being complete. |
| Copying a value that reaches one part twice | `Stack::copy` copies field by field with no memory of visited cells, so a shared graph becomes a tree. | `copy_T` keeps a forwarding table (4.4). | The design. A tree copy of `Pair { a: p, b: p }`, nested n times, has 2^n cells: a tail loop of 40 steps would exhaust memory. A relocation pass without a table would also shift a shared block twice. Request R18. |
| Owned parameters at entry | `independent` copies everything, static data included. | `copy_T(p, pool_base, 2^32, 0)` leaves static data shared. | Equivalent: static data is immutable and is never a write target (O1, O5). |
| Kept storage below the mark | The fault `OutsideFrame`. | Assumed by O7 and proved by the validator. | B9's debug builds check it: a kept root below `base` calls `internal_error(Corrupt)`. |
| Segments | One flat stack. | Marks in earlier segments widen the range to the whole pool (4.4). | Not in the evaluator's scope. |

No point found where the evaluator is right and the design is wrong. The evaluator's 2,048 generated programs are also a test of B9 (4.11, item 6).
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
- An ordinary call uses `call_indirect` through `ClosureHeader.code`. A tail call uses `return_call_indirect` to the group's inner entry ([functions.tail.function_values]). The table holds the ordinary entry first, then the inner entry for a group member. In modules with suspension, each entry is followed by its suspendable form.
- For an indirect tail transfer, save the closure and arguments before compacting their reachable activation-local storage to the group base. Keep the closure as a deep root. With empty argument modes, keep all address-bearing arguments as deep roots too. For the proven `OwnedPassThrough` of CONTRACT 6.4, use the same root slide as a named transfer (4.5), preserving capacity and skipping movement at the base. The closure cannot reach that root: the unique target has no captures or evidence. Ordinary calls still use the outer entry and its independent parameter copy. Pass the base as the last parameter. In a suspension frame, save the result slot and parent before compaction, restore the parent as the task's top frame, and forward both to the suspendable entry. An adapter for a direct target passes the same base to its inner entry.

### 5.6 Suspendable functions

`Function.suspends` selects the calling convention. A direct function keeps its wasm locals and its existing signature. A suspendable function has a frame on the task's data stack:

```
FrameHeader { body: table index of f$body, resume_point, parent: frame address, result_slot: address }
mark, saved mapper head, cleanup owner, deferred cancellation
failure, union member, cleanup stop depth, continuation after cleanup
result and scratch (16 bytes each)
aligned slots in Function.locals order, evidence, installed handler records' addresses
```

`f$enter(params..., evidence..., result_slot, parent) -> i32` saves the parameters, captures and evidence, sets `TaskControlBlock.innermost` and tail-calls state zero. `f$body(frame, resume_point, code) -> i32` dispatches by indexing a contiguous run of state functions in the table. Each state takes `(frame, code)`. Straight-line expressions share the direct emitter. Branches and joins tail-call the next state directly. Resuming skips the code before the wait, including any tests that selected a branch.

Before entering a child, the parent saves its continuation number and passes the address of the destination slot. The call is a wasm tail call, even for a non-tail Tero call. A completed child sets `innermost` to its parent before releasing its frame. The task-entry loop dispatches the parent with `READY` (result in the slot), `FAILED_BASE + i` (value in `Registers.failure`) or `CANCELLED`. The root result slot is reserved on the initial segment and recorded in `TaskControlBlock.result_slot`.

A capability call checks fuel before invoking the operation. Exhaustion saves the state immediately before the operation, marks the task ready and returns `PENDING` to the runtime. The next run resumes the innermost frame. No wasm operand or native call chain survives the yield. The web `Console.read_line` implementation still returns `None`; a yield before the call is distinct from waiting for host input.

**Tail transfers** keep the parent, result slot and group mark in wasm locals while compacting arguments and saving mappers (section 4). The next inner entry reuses that mark. A fallible group has one extra frame per external entry, not per transfer. It holds the pending mapper cursor, failure and index across calls to mappers. The cursor advances before each call. Success, failure and cancellation all restore the saved mapper head.

### 5.7 Specialisation by callback suspension

The front end specialises by `InstanceKey.callback_suspends`. Direct calls through a function value use its code slot. In modules with suspension the adjacent slot accepts `(closure, params..., result_slot, parent) -> i32 status`. It points to the suspendable entry or to an adapter for a direct callback. This also lets a pending mapper be either kind. A capability operation uses the suspendable signature if any implementation of that slot can wait; direct implementations of the same slot use adapters.

### 5.8 Cancellation

Cancellation is a resume code, not a failure:

- The scheduler resumes a cancelled task's innermost frame with `code = CANCELLED`. The body jumps to the cancel path of that resume point: it runs the cleanups of the `With` regions active there, innermost first ([tasks.cancel.cleanup], [capabilities.cleanup.order]), releases its frame and returns `CANCELLED`. The scheduler passes `CANCELLED` to the parent, and so on up to the frame that owns the cancelled scope (`TaskControlBlock.cancel_until`): `Tasks.within`'s frame turns it into the failure `TimedOut`; a `Tasks.first` child simply ends.
- A `Catch` tests only failure statuses, so it never sees `CANCELLED`.
- **Where a task stops.** In a program with `native_tasks`, lowering marks every `Callee::Operation` and `Callee::Machine` call as a safe point, including calls that never wait. The suspension analysis propagates this through helpers and callbacks. Before dispatch, the task checks for cancellation and polls due timers. This catches limits that passed during pure work ([tasks.cancel.stop], [tasks.within.stop_point]). A pure return does not poll ([tasks.within.late_value]).
- A cleanup that itself waits runs to its end. Its descendants inherit the outermost cleanup owner's frame address. A cancellation delivered there sets a deferred bit on that owner. On return the owner continues unwinding the remaining outer regions. Section 11, question 7.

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

B11 schedules task 0. B12 adds child tasks. Machine turns are the B13 design. The ready FIFO uses the task blocks' links. The timer heap and the indexed ticket table grow in segments from the pool. An idle tick reads the heap root at most once and allocates nothing. The host waits for the next absolute steady deadline or a completion, then calls `tero_run` again. A wake can be early; only wasm decides which tasks become ready.

**Tasks.** A `TaskControlBlock` per task. Task 0 runs `$main_task`. `rt_run(fuel)`:

1. Fire due timers (steady time from `steady_now`, or the fake clock), in due-time order, then creation order.
2. Run machine turns (below) until no machine has a queued event.
3. Take the next ready task in FIFO order. Resume it (section 5.6). Count one safe point.
4. Repeat until task 0 ends (`Done`), the fuel runs out (`Yield`), or nothing is ready (`Idle` or `Stalled`).

Ready order, timer order and machine order are explicit data in the runtime, so a run is deterministic, and the "settle" of [host.test.settle] is "run steps 1 to 3 until nothing is ready".

**`native_tasks`** (`Capability.host == Some(Tasks)`, slots from `OperationSig.declaration_index`):

- `Tasks.all(items, limit, run)`: a suspendable runtime-backed operation. It allocates the result storage with `len(items)` slots on the parent's stack, starts at most `limit` child tasks (a limit below 1 is [tasks.limit.below_one]), each calling the closure on its item through the suspendable closure signature, copies each result into its slot when the child ends, starts the next item, and resumes the parent when all have ended.
- `Tasks.first`: the same, but the first `Result.Ok` cancels the other children; the parent resumes only after every child has ended ([tasks.first.form], [tasks.scope.own]).
- `Tasks.within(limit, run)`: runs `run` in the caller's task under a frame that owns a timer from the `Clock` evidence passed at the call site ([tasks.within.clock]). When the timer fires, the task is cancelled up to that frame, which then fails with `TimedOut`. A value that returns after the timer fired but before any capability call stopped the work is returned, and the pending cancellation of that frame is dropped ([tasks.within.late_value]).
- The front end rejects a Tero handler for `Tasks` under [tasks.capability.handler_form].

The group allocates one worker slot per active item, bounded by the limit. Each slot holds a control block, result spill and 1 KiB initial stack segment. Overflow segments come from the pool. A completed worker copies its result through a type-specific table function with the parent's stack active, then returns its overflow segments and can run another item. The parent keeps all captured values live through the join. Cancellation walks the worker tree iteratively and removes outstanding waits by ticket or heap index. A cleanup already in progress defers cancellation until it ends.

When a program uses native Tasks deadlines, the Clock operation table has a final timer entry. The caller passes its Clock record. A nonpositive limit keeps an alarm due immediately for either kind of Clock ([host.clock.not_positive]). For a positive limit, a native Clock arms a heap timer and a Tero Clock runs its `wait` operation in a scoped timer worker that the caller cancels and joins on early return. The callback itself never changes tasks.

A deadline frame occupies the caller's stack between the awaited closure and its caller. It inherits the cleanup shield. Each alarm owns a back-pointer into the heap, so leaving a scope removes the alarm without scanning other timers. Cancellation propagates to the frame that owns the deadline, which supplies `TimedOut.After { limit }` to the ordinary failure route.

**Clock.** `native_clock`'s `wait(duration)` puts the task in the timer heap and returns `PENDING`; no host operation is needed. Durations with calendar units are [host.clock.exact_duration]. [host.test.fake_clock_form] orders timers by due time; creation order is this scheduler's fixed order for equal deadlines [host.test.settle]. When timers of one state pass at the same moment, the first `after` line in source order wins [machines.after.same_moment].

The native Clock binding is exercised through source programs that [host.wasm] now admits. Tests inject a fake clock at the host boundary. Wall reads, parsing and conversions support UTC and fixed offsets [prelude.time_zone.offset]. Named-zone lookup, offset validation, local-time resolution and transitions require compiled data [prelude.time_zone.rules]. An already resolved zoned record carries its instant and offset, so its local projections need no lookup.

**Machines.**

- `with M.run()` creates a **machine scope** object; every machine started in it belongs to it. When the region ends, the scope cancels unfinished work and timers ([machines.capability.region_end]).
- `start` allocates a region (4.7), runs `MachineInitial`, enters the start state, and returns an `Address` (slot and generation). A stale generation means the machine is gone.
- `send` copies the event into the queue and marks the machine runnable. It never waits.
- A **machine turn** takes one event ([machines.on.one_at_a_time]), calls `MachineOnEvent` for the current state (a direct function: transitions are pure, [machines.transition.pure]), and applies the outcome: stay, enter a state (cancel the state's work and timers, [machines.leave.cancel]; then start the new state's work and timers), or reject (answer a waiting `wait` with the rejection).
- Work runs as a task owned by the machine, using the evidence captured at `run()`. Its completion is queued as an event behind events already queued ([machines.work.ordering]). A completion from a state that was left carries an old generation and is dropped.
- `wait`, `snapshot` and `done` are suspendable operations: the asker parks until the machine has handled every event queued before the call.
- A machine in a final state keeps its final state and context until its scope ends ([memory.machine.free], Provisional).

A scope records the evidence supplied to `run()` and a fresh epoch. An address pairs that epoch with the machine block’s offset. The runtime checks the epoch before it reads the block, including after the original scope has returned. Each state has a fixed-size table entry. It names the transition callback, copy function, final flag and slice of jobs. Callback indices are relative to the program table base, plus one so zero means absent.

Machine turns share the ready FIFO with tasks. Only the first event on an empty queue schedules the machine. Each turn removes one event and puts the machine at the tail if more remain. A queued request holds the return slot of a parked task. Cancellation detaches the task before its stack can be reused. A `done` waiter lives on its caller’s stack and unlinks in constant time.

Native timers enqueue their outcomes when the timer heap fires. A Tero Clock runs its `wait` as a child task. A state entry owns its work inputs until cancellation has run the child's cleanup. If entry-only lowering omits a Tero Clock's implicit `wait` operation, the web compiler requests `Roots::Every` to retain the handler body ([machines.after.clock]).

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
- worker → page: `{ type: "compiled", id, result: CompileResult, memoryBytes?: number }`

Run worker (`run-worker.ts`), one per run:

- page → worker: `{ type: "run", program, runtime: WebAssembly.Module | null, fuel }`, `{ type: "stop" }` (soft stop)
- worker → page: `{ type: "output", stream, text }` for every write, then exactly one `{ type: "end", end: RunEnd, memoryBytes?: number, peakProgramBytes?: number }`

`RunHandle.peakProgramBytes` adds the program's static section size to the maximum total size of simultaneously acquired pool segments, reported by `rt_peak_segment_bytes`. This includes unused space inside acquired segments. It excludes free segments, the runtime's own static data, and the engine stack.

`Compiler.memoryBytes` and `RunHandle.memoryBytes` report allocated linear memory at completion, including any pages retained by the compiler from previous calls. They exclude browser and engine overhead. A hard stop or failure before allocation has no measurement.

`RunHandle.stop()` is the hard stop: it terminates the worker and resolves `done` with `stopped`. Output is posted as it is written, so a program in a long pure computation still shows its output.

### 8.4 Build and packaging

- `compiler/web/scripts/build-wasm.sh` runs `cargo build --profile web --target wasm32-unknown-unknown -p tero_web -p tero_rt` and copies the results to `compiler/web/dist/tero_compiler.wasm` and `dist/tero_rt.wasm`. The `web` profile is `release` with `opt-level = "z"`, LTO, one codegen unit and `panic = "abort"`.
- The package exports its TypeScript sources (`"exports": { ".": "./src/index.ts" }`). Vite compiles them, bundles the workers from `new Worker(new URL("./x.ts", import.meta.url), { type: "module" })`, and emits the two wasm files from `new URL("../dist/....wasm", import.meta.url)`. No `wasm-bindgen` and no npm dependencies.
- The sources use only erasable TypeScript, so Node 22.6+ and Bun run them directly; the toolchain test does.
- Skeleton sizes (web profile, front end mostly empty): `tero_compiler.wasm` 203 KB (56 KB gzip), `tero_rt.wasm` 1.2 KB.

## 9. Open and Draft rules the backend meets

| Rule | Status | What the backend does |
|---|---|---|
| [memory.scope.extent] | Provisional | Releases at the end of an activation, a task and a machine step only (4.3). |
| [memory.scope.captured] | Open | A stored function value's captures move with it through `copy` and `relocate` (3.4). |
| [memory.copy.cost] | Open | Copies happen only at the places listed in 4.4 to 4.7. No limit, no report yet. |
| [memory.machine.free] | Provisional | The final state and context stay until the machine's scope ends (section 7); decided by the owner with [machines.done.already_ended]. |
| [memory.defect.report] | Open | Playground: rule ID and `path:line:column`, no exit status (2.10). Native: undecided. Owner. |
| [memory.defect.proven] | Provisional | No compile-time diagnostic in the backend; the defect happens when the program evaluates the operation. The front end reports an overflow in a constant ([bindings.constant.compile_time]). |
| Every rule in `Program.undecided` | Open | `Expr::Undecided` compiles to a stop that reports its Open rule and span through `tero_host.undecided` (`CONTRACT.md` 6.9). A program that never reaches it runs normally. |
| [failures.defect.list] | Open | Only the rules in the Reference are defects; anything else that stops the program is an internal error (2.10). |
| [functions.tail.handlers] | Open | The front end makes no `TailCall` under a `With`; the backend makes an ordinary call. |
| [functions.tail.function_values] | Provisional | Tail calls through closures use `return_call_indirect` with the group base. |
| [functions.tail.else] | Provisional | A tail call with a mapper chain (4.6). Owner: question 5. |
| [capabilities.cleanup.defect] | Open | No cleanup runs after a defect: the host stops the run at once. Owner. |
| [host.cancel.signal] | Open | The Stop button is a hard stop with no cleanups (2.8). Owner. |
| [host.wasm] | Provisional | `Console`, `Clock` and `Tasks`; `read_line` gives `Option.None` (end of input, [host.console.read_line]). Every other `native_*` handler is rejected. |
| [host.clock.not_positive] | Provisional | A zero or negative wait yields once and reads no clock. |
| [host.clock.exact_duration] | Draft | A duration with calendar units given to `wait`, a timer or `Tasks.within` is that defect. |
| [host.console.no_fail] | Provisional | Writes to the page cannot fail; the playground never reports this defect. |
| [types.map.duplicate] | Open | At run time a duplicate key in a map value keeps the first position and the last value; a set keeps the first item. Owner. |
| [tasks.first.error_order] | Provisional | Each run that fails writes its error into the slot of its item, so the errors are in item order. |
| [tasks.first.empty] | Provisional | An empty input gives `Result.Err` with an empty array at once; no group, task or timer is created. |
| [tasks.within.late_value] | Provisional | A value returned after the limit and before a capability call stopped the work is returned; the pending cancellation of that scope is dropped. |
| [tasks.within.stop_point] | Draft | Followed by construction (5.8). |
| [tasks.limit.below_one] | Provisional | Defect, raised by the runtime with the call's site. |
| [machines.after.same_moment] | Provisional | Timers of one state fire in the order of their `after` lines (equal deadlines keep the order they were scheduled in); the first outcome changes the state and the later ones are stale. |
| [machines.after.not_positive] | Provisional | A zero or negative duration completes the job while the state is entered: its node goes to the back of the machine's queue, so it follows the events already queued, and no timer is set. |
| [machines.done.already_ended] | Provisional | The final state and context stay in the machine's region until the `run()` region ends (about 570 bytes for each ended machine), so a `done` on a final machine answers at once with a fresh snapshot. [memory.machine.free] stays Open: the region is kept at least that long. |
| [machines.capability.other_region] | Provisional | A bitset of open region epochs (`regions.rs`, one bit for each epoch, epochs never reused) tells an address of an ended region from a live one before any machine memory is read; an ended region gives `MachineEnded`, and `done` is a defect. |
| [machines.wait_event.never] | Draft | Followed. |
| [machines.capability.region_end] | Draft | Followed (section 7). |
| [memory.eval.statements] | Draft | Statements run top to bottom, each to its end. |
| [expressions.arithmetic.negate_overflow] | Draft | Defect on unary `-` of the smallest Int. |
| [capabilities.with.statement_cleanup], [capabilities.with.setup] | Draft | Followed (5.3). |
| [lexical.interpolation.text] | Provisional | Followed. A Float is written as the shortest digits that `Float.parse` reads back as the same value, in plain decimal notation with `.0` kept, and an exponent from 10^21 or below 10^-6. NaN and the infinities stop the program with this rule at the interpolation or the `Float.to_string` call, as the compile-time evaluator does (CONTRACT §8). |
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
| B9 Frames and tail calls | M2 | `frame.rs`; `copy_T` with delta and sharing in `typefns/copy.rs` (from B4); the failure-exit release in `failures.rs` (from B5); `tero_rt/src/mappers.rs`; one `feat(abi)` commit (`MapperFrame`, the mapper-stack fields of `TaskControlBlock`, `rt_mapper_*`); `tests/frame*.rs` | sections 4.4 to 4.6 (tier 1 of 4.10): release of results and failures that hold addresses, group entries with owned parameters, all five argument modes, `$copy<T>` through `copy_T`, the mapper stack with identity collapse | the tests of 4.11 pass; `stages` and every `reduce`-based library function run from source | `tero_core`, `tero_lower` and every other front-end crate; storage growth in `tero_rt` (B8) | last track of M2; B9b (tier 2.3, backend half) follows R14 in M3 |
| B10 Suspension | M3 | `suspend.rs` | section 5.6, 5.8 | A hand-built state machine resumes from three depths; cancellation runs cleanups in order | runtime scheduler | B11 |
| B11 Scheduler and Clock | M3 | `tero_rt/src/{scheduler,timers,ops}.rs`, the M3 host imports in `web/` | section 7 (tasks, timers, host operations), `Idle` in the host | `Clock.wait` works in a browser and under a fake clock with exact settle order | `suspend.rs` | B10 |
| B12 Tasks | M3 | `tero_rt/src/tasks.rs`, `native_tasks` operations in `handlers.rs` | `Tasks.all`, `first`, `within` | Chapter 14 examples, including cancellation and `TimedOut` | other files | after B10 and B11 |
| B13 Machines | M3 | `machines.rs`, `tero_rt/src/machines.rs` | section 7 machines, 4.7 regions | Chapter 13 examples | other files | after B10 and B11 |

**M1 subset: B1, B2 and B3**, in parallel. The integration order is B1, B2, B3. M1 is done when `programs/hello` and a variant with `"{count} items for {name}"` (an Int and a String) compile in the browser, run in a Web Worker, print, and exit with status 0, with the final ABI of this file.

## 11. Questions for the language owner

The owner confirmed choices 1, 2, 3, 4, 5, 7, 9, 13, 16 and 17 as written; they are marked *Settled by the owner*. Choices 8, 10, 14 and 15 are decided by Reference rules that are now Provisional ([host.wasm], Float text, [tasks.first.error_order], [tasks.first.empty], [host.clock.not_positive] and [machines.after.not_positive]). Choices 6, 11 and 12 stay open.

Each has the choice this backend made until the owner decides.

1. *Settled by the owner.* **Is a segment pool a heap allocator** in the sense of [memory.alloc.model]? Choice: no. It hands whole segments to stacks and regions, never memory to one value.
2. *Settled by the owner.* **[memory.scope.extent]**: which forms free memory? Choice: activations, tasks and machine steps (4.3). The Reference states it as [memory.scope.extent] (Provisional).
3. *Settled by the owner.* **[memory.scope.return]**: does "build directly in the caller's memory" allow building in the callee's part of that memory and then moving the result once? Choice: yes (4.4).
4. *Settled by the owner.* **Does "stack space" in [functions.tail.guaranteed] include the data stack?** Choice: yes; the discipline of 4.5 keeps it flat for every argument that the front end marks correctly.
5. *Settled by the owner.* **A tail call with a pending `else` mapper** keeps one frame per pending mapper on the task's mapper stack (4.6). Does that meet [functions.tail.guaranteed]? Choice: yes for the wasm stack; the records are data.
6. **[memory.defect.report]**: the playground reports the rule ID and position and no exit status. What should a native host print, and with which status?
7. *Settled by the owner.* **Cleanups during cancellation**: may a cleanup that runs because of cancellation wait and call capabilities? Choice: yes, and the task is not cancelled again inside it ([tasks.cancel.stop] against [capabilities.cleanup.runs]).
8. **[host.wasm]**: decided (Provisional): `Console`, `Clock` and `Tasks`.
9. *Settled by the owner.* **[tasks.memory.separate]** says captures are copied into a task. The backend lets child tasks borrow them, because the parent waits and values are immutable, so no program can tell. Confirm that the rule describes what a program sees, not the mechanism.
10. **Float text**: settled by [lexical.interpolation.text] and [prelude.float.text]. Only NaN and the infinities have no text that `Float.parse` accepts; they stop the program.
11. **Stack overflow position**: the engine reports a wasm call-stack overflow without a position. Is a defect without a position acceptable?
12. *Settled by the owner.* **A program that waits forever** (no ready task, no host operation, no timer, `main` not ended): a defect citing [host.run.stalled]. The `Stalled` status stays in the ABI; the host reports it as that defect.
13. *Settled by the owner.* **Duplicate map keys at run time** ([types.map.duplicate]): first position, last value?
14. **[tasks.first.error_order]**: decided (Provisional), item order. **[tasks.first.empty]**: decided (Provisional), `Result.Err([])`.
15. **A zero or negative wait**: both [host.clock.not_positive] (yield once) and [machines.after.not_positive] (fire at once, behind the queued events) are decided (Provisional).
16. *Settled by the owner.* **Fuel**: the backend has no step limit and runs pure code until it ends or the user stops it. Confirm that the playground needs no step limit.
17. *Settled by the owner.* **Stop**: is a hard stop with no cleanups the right meaning of the Stop button ([host.cancel.signal], [capabilities.cleanup.defect])?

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
| R8 | Done in `CONTRACT.md` 6.9: `Expr::Undecided` stops the program and reports its rule as undecided; `Program.undecided` lets the playground show the uses before a run. | — | 34 | M1 |
| R9 | Keep `TypeDef.name` the name a program writes in a literal, without type arguments, and `VariantDef.name` the variant's name. | `literal_T` prints `Option.Some { value: 3i }` for the main failure report ([host.test.report]). | — | M2 |
| R10 | Give `Stmt::Do` and `Expr::Grow`, `RecordUpdate` and `Closure` a span, or state that the enclosing statement's span is the defect site for an allocation. | Every allocation can break [memory.defect.memory]; the backend uses the nearest span (2.10). | 31 | M2 |

Parts of this contract that assume these requests: 4.5 (R4), 4.6 (R2, R3), 5.2 (R1, 12.1 item 7), 5.6 and 5.7 (R6), 2.7 and 7 (R5), 7 machines (R7), 2.9 and 3.7 (R9).

### 12.3 Requests for the recovery of reuse (section 4.10)

| # | Request | Why | Needed by |
|---|---|---|---|
| R11 | At a tail call, a non-`Owned` parameter passed on unchanged is `Borrowed` and is never wrapped in `$copy` (tier 2.0). | `reduce` copies its callback and the callback's captures at every step. | M2 (pull-in) |
| R12 | The owner of `tero_library` writes `map`, `map_indexed`, `filter`, `flat_map`, `flatten` and the merge of `sort` as their own tail loops with a consuming local accumulator, not through `reduce` (tier 2.1). | An accumulator that a closure returns has unknown origin and is copied at every step. | M2 (pull-in) |
| R13 | An `Interpolate` whose first part is a last-use read of an `Owned` `String` lowers to a consuming `Grow` `Concat`, and the validator accepts it as a consuming grow (tier 2.2). | String building in a loop is quadratic today (9.7 s at 4·10^4 pieces). | M2 (pull-in) |
| R14 | Ownership transfer into containers, a `$copy<T>` per element of unknown origin, and a validator check of unique reachability and of which slots a `Reuses` value wrote (tier 2.3). | Incremental compaction (B9b) is sound only with these facts. | Done: tier 2.3 |
| R14a | Mark constructor slots transferred from last-use owned roots, prove disjointness at validation and make the constructor itself Fresh. Copy uncertain slots individually. | Avoid rebuilding the whole tree for non-scalar heads and multiple roots without backend pattern matching. | Done: transfer and element copy |
| R14b | Identify the slots a consuming update wrote and validate that older slots cannot acquire new descendants. | Scan the changed frontier only; fall back to full compaction on reallocation or doubling. | Done: `TailCall.frontiers` |
| R15 | `returns_owned` summaries per function instance, ownership bits in `InstanceKey` for function values, and the validator checks of both (tier 2.4). | `reduce` with non-scalar accumulators, and recursion that builds on the way back. | M3 |
| R16 | Find why a flat 100 000-step pipe takes about 50 s in lowering or validation in a debug build, and make it linear. | A playground program of that shape would time out before it reaches the backend. | M2 |
| R17 | Done with `fix/fa2`: 4.4 to 4.6 cite the obligations as O1 to O7. | — | — |
| R18 | Make the evaluator's `Stack::copy` and `independent` keep sharing, and add generator cases where one value reaches a part twice (`Pair { a: p, b: p }` in a tail loop). | Today the evaluator copies a shared graph as a tree, as a backend `copy_T` without a forwarding table would (4.12). | M2 |
