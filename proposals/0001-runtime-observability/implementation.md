# Implementation plan

[0001 · Runtime observability](README.md)

## Implementation map

Paths are relative to `tero-compiler/compiler/`. These are integration points, not existing observer APIs.

| Area | Starting points | Change |
|---|---|---|
| Metadata | `crates/tero_core/src/lib.rs`, `crates/tero_wasm/src/link.rs` | Carry symbol and site IDs. Reuse existing spans and defect sites. |
| Generated code | `tero_wasm` modules `handlers`, `suspend/calls`, `machines`, `failures`, `typefns` | Emit selected hooks, preserve IDs through suspension and tail transfers. |
| Runtime | `tero_rt` modules `runtime`, `scheduler`, `run`, `task`, `tasks`, `ops`, `timers`, `machines` | Centralize record writes and lifecycle accounting. Capture before recycling slots. |
| Memory | `tero_rt` modules `pool`, `stack`, `frames`, `storage` | Measure ownership and high-water marks. Add copy attribution only after validating units. |
| ABI | `crates/tero_abi`, `crates/tero_rt/src/wasm.rs`, `crates/tero_web`, `web/src/abi.ts` | Specify optional discovery and bounded reads. Follow the frozen ABI procedure in `BACKEND.md`, including regeneration and versioning when required. |
| Host | `web/src/host.ts`, `run-worker.ts`, `protocol.ts`, `index.ts` | Add request routing, snapshot copying, final flush, decoder and subscriptions. Keep program output separate. |
| Consumers | `@tero/web`, Tero site playground, local JSON reader | Share a decoder and fixtures. Prove a second client needs no runtime internals. |

## Delivery plan

The stages below are ordered by dependency. Each ends in a demonstration and a decision to proceed. Effort is relative; establish estimates after the first end-to-end measurement.

### 0. Approve the boundary and establish a baseline · small

Write the proposed Reference wording separately from the backend protocol. Inventory current safe points, lifecycle exits, symbol coverage and supported host operations. Record baseline output, artifact size, speed and peak pages on the same build and machine. Agree on measurement budgets before enabling anything by default.

**Exit:** reviewed boundary, fixture list, baseline report and an ABI compatibility plan. No unresolved language rule has been silently settled.

### 1. Prove one wait end to end · medium

Add an opt-in build, one operation symbol, one task-to-wait edge and a bounded snapshot. Run a small program parked on a controlled clock wait. Ask for a snapshot while idle, release the wait and collect the final message. Render it as JSON before building UI.

**Exit:** a client names the waiting task, `Clock.wait` and the correct source line. The wait disappears on completion. The observer never calls the clock handler. Disabled and observed deterministic runs produce the same output. An older host can still run an ordinary build.

### 2. Explain structured concurrency · medium

Add scope ownership, group limits, timers, host operations, joins and cancellation. Add ready and waiting gauges, loss reporting, source links and the first playground tree with a separate wait panel.

**Exit:** demonstrate a `Tasks.first` winner while a loser finishes cleanup, a `Tasks.within` deadline on the caller, and inspection while idle. Reusing a slot cannot connect a reply to a new task.

### 3. Explain machines and retain history · medium to large

Add the bounded ring, machine symbols, queue depth, events, state generations, timers, work and outcomes. Build a machine timeline with links to the relevant arms. Retain a final batch after exit. Draw a state diagram only once the timeline is trustworthy.

**Exit:** reproduce the opening example and a stale non-final completion. Show `stay` versus re-entry, rejection versus failed delivery, and the difference between an incomplete history and an empty queue.

**First release ends here.** A fresh user can answer both release questions from the playground and the same recording in a second client.

### 4. Trace effects and failures · large

Instrument user-defined and host handlers, tagged capabilities, `try`, `catch` and failure origins. Correlate logical calls across resumes. Add filters and operation timing. Offer exported spans only when the relevant fields are present.

**Exit:** one logical operation survives multiple resumes, a synchronous replacement handler is visible, propagation does not inflate failure counts, and a timeout, rejection, cancellation and defect remain distinct.

### 5. Explain memory costs · large

Start with pool and stack gauges. Add region attribution, then selected task, event, snapshot and generated copy sites. Separate physical bytes moved from semantic value size. Record what the implementation actually did, including reuse. Keep deep profiling optional.

**Exit:** a fixture with a known copy volume reconciles with the measured sites. Tail recursion and repeated machine transitions retain their space bounds. Observer storage is reported separately.

### 6. Harden and extend · separate release decisions

Validate a production counters profile, bounded metric cardinality and an optional OpenTelemetry adapter. Use operation names as dimensions and keep per-run IDs out of metric labels. Add another backend only against the same protocol fixtures. Evaluate live attach, value inspection and replay independently.

Replay needs a different recording: actual handler inputs and outcomes, nondeterministic ordering, time, cancellation and build compatibility. Start with replacement handlers in a deterministic test. Ordinary observer history omits values and may lose events; it cannot serve as a replay log.

## First implementation brief

After approval, take stages 0 and 1 together as the first planning unit. Deliver a baseline report, an ABI proposal, one controlled wait fixture, the opt-in runtime snapshot, a worker client and an off/on comparison. Keep Reference changes in their own commit before implementing any new language rule.

The review question is concrete: **Can a second client identify a parked operation and its source line from a bounded snapshot alone, while the program remains idle?** If the answer is no, fix the capture boundary or metadata before adding more events.
