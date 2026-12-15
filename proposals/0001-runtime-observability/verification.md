# Verification

[0001 · Runtime observability](README.md)

## Verification and release criteria

Use the existing `tero_wasm/tests/machines.rs` fixtures for ordering, cancellation, stale completions and final replies. Reuse `tero_web/tests/machines.rs` for replacement clocks and copied snapshots. Extend runtime operation tests for late replies and slot reuse. Keep language conformance cases separate from observer protocol tests.

| Risk | Required evidence |
|---|---|
| Observer changes execution | Compare output, exit, effect sequence and cleanup with collection off and on for deterministic fixtures. For races, check allowed outcomes and joining invariants. |
| Observer becomes the bottleneck | Run without a reader, with a stalled reader and with a deliberately tiny ring. Application progresses, memory plateaus, losses are visible and a fresh snapshot works. |
| Incorrect attribution | Exercise nested scopes, simultaneous waiters, slot reuse, synchronous handlers, specialized functions and missing symbols. No phantom entities or stale source links. |
| Incorrect timing | Compare fake-clock and real-clock runs. Verify no additional program clock calls. Check idle inspection, long pure computation and capture age. |
| Data exposure | Put recognizable sentinel strings in arguments, context, failures and host replies. Check raw observer bytes, messages, recordings and exports. |
| Interrupted execution | Exercise normal exit, defect, stall, worker stop and malformed batches. Keep program diagnostics distinct from observer errors. |
| Compatibility | Test ordinary builds on existing hosts, unsupported modes, wrong symbol builds, unknown fields, stale cursors and incompatible protocol versions. |

For each mode, measure compile time, program and runtime Wasm bytes, peak pages, observer bytes, throughput, latency distribution, snapshot pause, event rate and dropped records. Use a pure tail loop, task fan-out, machine queue churn, synchronous effects, suspended effects and large array copies. Run one benchmark at a time. Report raw runs and variation against the baseline. No overhead targets have been approved. If a mode misses its agreed budget, keep it opt-in or remove the expensive hook.

Run focused crate and browser tests at each step. Run `compiler/scripts/gate.sh` on the integrated tip, preserve conformance floors, and follow the project’s one-purpose-per-commit and ABI rules. Roll back by disabling the observer build profile and host subscription. No Tero source migration is required.
