# 0001 · Runtime observability

**Status: Proposed · 14 December 2026**

Reference baseline: `tero` at `c9c8ee5`. Implementation baseline: `tero-compiler` on `feat/compiler` at `970d855`. All new interfaces, defaults and milestones below are proposals.

[Architecture](architecture.md) · [Implementation plan](implementation.md) · [Verification](verification.md) · [Proposal index](../README.md)

## Decision requested

Build a read-only observer into the compiler and runtime. Start with the Wasm run worker. Use one versioned protocol for the playground, command-line tools and agents. Keep the program’s syntax and capability requirements as they are.

**The first release should explain why a running program is waiting, down to a Tero source location, without application logging.** It should also explain a machine’s last transition after the program exits. Make those two demonstrations the release test.

Borrow the live process view and selective tracing from Elixir’s Observer and Erlang tracing. In Tero, show tasks, scopes, machines and operations. Show ownership separately from waiting: a request can wait for a shared machine it did not create.

## A case the inspector must explain

Chapter 13’s `OrderWorkflow` enters `Paying` and starts `Payments.charge`. A cancellation event arrives. The charge completes before the machine processes the cancellation, but its completion is queued behind that event. Why did the machine never enter `Paid`?

An illustrative trace, with payloads omitted:

```text
Machine M7 · OrderWorkflow                         Source: Paying
  41  Entered Paying, generation 2
  42  Started Payments.charge O9 for generation 2
  43  Queued OrderEvent.Cancel E5
  44  O9 returned successfully; queued completion E6 for generation 2
  45  Handled E5: Paying → Cancelled, final
  46  Discarded E6 when the machine ended
```

The inspector can say the operation succeeded and the machine discarded its result. It cannot say the external payment was reversed. Link the operation, the `Cancel` arm and the final state to their declarations. If history was overwritten, say which evidence is missing.

Test a second case where the target is non-final. A completion from a previous state generation can reach dispatch and be ignored there. Distinguish that from draining a final queue, and both from cancelling unfinished work. The runtime should report the actual path taken. The ordering and final-queue rules are provisional.

## Boundaries

| Responsibility | Contract |
|---|---|
| Reference | Define what external observation may reveal and what it cannot change. Keep scheduler policy, buffer sizes and UI out of the language. |
| Compiler | Describe source entities and emit hooks where the runtime alone cannot recover meaning. |
| Runtime | Own identities, live state, counters and bounded recent history. Publish consistent observations at execution boundaries. |
| Host | Authorize access, copy and validate records, resolve symbols, retain the last batch, serve clients and export telemetry. |
| Clients | Explain the data, including gaps and uncertainty. No client needs access to Wasm memory. |

A program cannot query its observer, obtain a task handle, call another machine through an observer ID, inspect copies or change scheduling through this interface. Collection never invokes Tero code, handlers, `Clock`, `Console` or the program’s machine `snapshot` operation. That operation queues behind earlier events and would perturb the very queue under inspection.

Observation costs time. Races and real deadlines can resolve differently under load. Preserve language rules, handler selection, cancellation points and cleanup. Compare exact outcomes only on deterministic fixtures. Never promise identical timing or race winners.

Exclude mutation, arbitrary process attachment, interactive evaluation, unrestricted locals, distributed tracing infrastructure and deterministic replay from the first release.

## Reference implications

Proposed principle for review:

> An implementation can let an external tool inspect a running program. Inspection gives the program no additional operations. It cannot invoke program code, change program values or extend their lifetimes.

Keep the proposed permission distinct from a requirement that every implementation ship an inspector. Put the supported observation profile and its tests in the backend contract. If portability later requires a minimum profile, decide it with evidence from a second backend.

| Reference rules | Design consequence |
|---|---|
| `[capabilities.needs.complete]`, `[capabilities.call.waits]` | Observation stays outside `needs`. Show the handler actually used. |
| `[tasks.scope.own]`, `[tasks.scope.no_handles]`, `[tasks.within.caller]`, `[tasks.cancel.stop]`, `[tasks.cancel.cleanup]` | IDs are diagnostic only. Preserve scope, deadline and cleanup semantics. |
| `[machines.send]`, `[machines.wait_event]`, `[machines.snapshot.call]`, `[machines.leave.cancel]`, `[machines.leave.reenter]` | Separate enqueue, processing, state lifetime and completion. |
| `[failures.try.marked]`, `[failures.try.passes_on]`, `[memory.defect.unhandled]`, `[host.defect.request]` | A diagnostic record cannot catch a defect or create a new containment boundary. |
| `[memory.value.semantics]`, `[memory.copy.invisible]`, `[memory.alloc.model]`, `[memory.machine.transition]` | Copy data stays external. Do not retain program storage or add a general allocator. |
| `[host.test.report]` | Existing test `--trace` has a different meaning. Keep its output contract intact. |

Leave provisional `[machines.work.ordering]` and `[machines.ops.final_queued]` provisional. Do not decide Open `[tasks.within.late_value]`, `[memory.machine.free]`, `[memory.copy.cost]`, `[capabilities.cleanup.defect]` or `[memory.defect.report]` through the inspector. Report what occurred and what the backend supports.
