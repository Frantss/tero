# Runtime architecture and observer protocol

[0001 · Runtime observability](README.md)

## Architecture

```mermaid
flowchart LR
  C[Checked Core] --> E[Wasm emitter]
  E --> S[Build-specific symbols]
  E --> P[Program with selected hooks]
  P --> R[Runtime]
  R --> L[Live index and counters]
  R --> B[Bounded event ring]
  L --> H[Run worker at a safe boundary]
  B --> H
  S --> H
  H --> D[Versioned observer messages]
  D --> I[Playground]
  D --> J[JSON client and agent tools]
  D --> X[Optional exporter]
```

### 1. Compile once, resolve names outside the hot path

Extend the emitter’s existing site table with an optional observer symbol section or matching sidecar. Key it by build ID. Give functions, capability operations, handler implementations, machines, state declarations, event variants and transition arms compact build-local IDs. Map a call site to its use location separately from the declaration. Preserve the source origin through specialization. Mark synthesized sites and missing locations explicitly.

Use project-relative paths in local debug symbols. Permit stripped builds with opaque IDs. Refuse mismatched symbols. A host with no symbols can still show counts, timing and relationships. Static transition diagrams show possible edges; highlight observed edges separately. Never infer an impossible transition from a lack of samples.

Instrument semantic boundaries in generated code: operation dispatch and return, failure routes, selected machine arms and selected copy sites. Runtime hooks alone miss synchronous user handlers. A suspend/resume cycle continues the same logical call. Avoid a second root span when a handler delegates to a host operation.

### 2. Collect three independent kinds of evidence

| Kind | Where it lives | What it answers |
|---|---|---|
| Counters and gauges | Fixed runtime cells | How much work is ready, waiting, completed or cancelled? How much storage is reserved? |
| Live index | Bounded observer-owned records updated at lifecycle changes | Who owns this work, what is it waiting on, and where did it start? |
| Event history | Fixed-size records in an overwrite-oldest ring | Which events, operations and state changes led here? |

The live view must remain useful when history wraps. Start with a fixed-capacity side table keyed internally by runtime slot and incarnation. Assign fresh run-local IDs before publishing. Retire mappings before slot reuse. Never expose raw addresses, operation tickets or machine addresses as stable identities. When capacity is exhausted, continue the program and report untracked entities. Keep aggregate counters independent of index capacity and trace filters.

Reserve observer storage separately at build or host initialization, before execution. Never retain pointers into a task stack, queue node or old machine arena. Copy scalar facts while valid. No allocation, string formatting, network calls or subscriber callbacks on an event path. If storage is unavailable, disable the affected feature and report why. Measure the effect of reserved Wasm pages on application headroom.

### 3. Publish at a consistent boundary

For the current Wasm worker, publish after `Run` returns and before the next entry into Wasm. Copy the selected records synchronously before awaiting or processing a host reply. A snapshot describes one cut through the runtime, with a run ID, sequence watermark, capture time and coverage flags. Drain history up to that watermark. Paginate the immutable host copy, never a changing runtime table.

| Boundary | Host action |
|---|---|
| `Yield` | Serve queued requests or a due subscription, then resume normally. |
| `Idle` | Publish pending waits and the next known deadline. Serve inspector messages while parked without advancing the program clock or waking a task. |
| `Stalled` | Preserve the final wait graph. Report a stall, not a proven deadlock. |
| `Done` | Copy final counters and history before posting the worker’s end message. |
| Defect, trap, forced stop | Preserve the last known good batch. Attach an available rule and site. Mark the trace incomplete if no safe final drain exists. |

There is no guaranteed inspection latency inside an uninterrupted Wasm call. Show the age of the last sample. Test long pure loops, tail transfers and long runtime operations before promising responsiveness. Adding yield points is a separate scheduling change. Fuel measures implementation work, not elapsed time or CPU utilization.

A future parallel runtime can publish per-worker batches with causal links. Require an explicit consistency label for multi-worker snapshots. Do not turn the current single-worker ordering into a language guarantee.

### 4. Keep three modes

- **Off:** default until measured. Omit observer hooks and storage from a normal build. An ordinary program still runs with its existing host.
- **Inspect:** counters and bounded live records. Enable at launch in development. An attached client can request a snapshot without enabling detailed tracing.
- **Trace:** add bounded history for selected machines, operations or scopes. Change filters at a publication boundary. Report when capture started and which filters applied. No retroactive history.

An instrumented build advertises which modes it supports. A client can detach without stopping the run. Detaching the last client stops optional streaming and releases host copies according to the session policy.

## What to record

| Entity | Live facts and events | Important distinction |
|---|---|---|
| Run and scope | Root, owning scope, kind, limit, outstanding items, cancellation cause, join | `Tasks.within` adds a deadline scope in the caller’s task. No invented child task. |
| Task | Birth, parent scope, ready, resume, park, wake, cancel requested, stopped, ended | A cancellation request and the point work stops are different events. |
| Machine | Type, owner region, state, generation, queue depth, active jobs and timers | `stay` preserves work. Re-entering the same state cancels and restarts it. |
| Event | Sender, receiving machine, enqueue, dispatch, outcome, linked job or timer | A successful `send` means queued. A later rejection is visible to a waiter, not the sender. |
| Operation | Capability including tag, chosen handler, call site, caller, start, suspension, completion | A host ticket is an implementation detail. A synchronous handler may have none. |
| Failure | Origin, declared variant, propagation, catch, cancellation, timeout or defect | Count an origin once. A returned `Result.Err` is data. Catching a failure does not prove business recovery. |
| Storage | Pool capacity, active segment bytes, stack high-water marks, region owner, bytes copied by category | Reserved pages, live payload, peak usage and cumulative traffic answer different questions. |

Model three edges independently: **owns**, **waits for**, and **caused by**. A task can wait for a group of children. A machine event can be caused by a task in another scope. Multiple tasks may wait for one machine. Link the waiter to the specific event, job or deadline when known. Show an unknown target when evidence is missing. Never invent a parent from timestamp proximity.

For `Tasks.first`, show the winner, cancellation requests, cleanup and the final join. For `Tasks.all`, distinguish queued items from active children. For a replacement `Tasks` handler, display actual execution rather than synthesizing a parallel group from the signature.

Use run-local sequence numbers for event order. Use a host monotonic clock for elapsed time where available. Do not call a program clock to instrument it. Label simulated deadlines separately. If only batch timestamps exist, omit per-call duration. Track queue delay separately from execution and end-to-end latency.

## Observer protocol

The runtime ABI describes bytes inside a particular build. The host protocol describes facts for clients. Version them independently. Start with worker messages and a JSON recording readable by a command-line client. Keep binary records internal until the implementation stabilizes.

| Request | Response |
|---|---|
| `describe` | Protocol version, build and run IDs, available modes, supported fields, time source and limits |
| `snapshot` | Immutable snapshot ID, watermark, capture time, counters, entities, edges and coverage |
| `events` | Records after a cursor, next cursor, oldest available sequence and loss information |
| `configure` | Accepted filters and effective sequence, or a typed reason the mode is unavailable |
| `detach` | Subscription closed; application continues |

Illustrative host message, with IDs encoded as strings to avoid JavaScript integer precision loss:

```json
{
  "version": 1,
  "run": "r1",
  "build": "b1",
  "seq": "45",
  "kind": "machine.transition",
  "machine": "m7",
  "cause": "e5",
  "from": "Paying",
  "to": "Cancelled",
  "outcome": "enter",
  "site": "s18"
}
```

The host resolves names from the matching symbol table. Reject stale run cursors and unsupported major versions. Ignore unknown optional fields. Report absent features as unavailable, never as zero. A late reader gets an explicit gap and can request a fresh snapshot. Distinguish filtered events, overwritten records, truncated live indexes and an interrupted run. Do not infer a duration or outcome across a missing boundary.

Use a bounded host queue with one outstanding delivery per subscriber. Coalesce snapshots and let slow readers resume by cursor. A detached, slow or broken client must never block execution. Validate record lengths, bounds, discriminants and build IDs before decoding. Treat program-supplied names as text.

### Data access

Start with the local host that launched the run. No listening socket or automatic upload. Default records contain structural metadata only. Exclude arguments, return values, context fields, failure payloads, strings from user data, environment values and absolute paths. Treat symbol names and state names as potentially sensitive on export. Require an explicit export policy.

A later local value inspector needs a separate decision: explicit field selection, bounded depth and bytes, redaction before copying, lifetime rules and tests for nested secrets. A future remote transport needs its own authorization and isolation design. Never expose raw linear memory to clients.
