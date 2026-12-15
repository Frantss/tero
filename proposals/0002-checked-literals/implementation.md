# Delivery and review

[0002 · Project-aware extensions](README.md) · [Architecture](architecture.md)

## Stages

| Stage | Deliverable | Exit check |
|---|---|---|
| 0. Establish the baseline | A normal Tero module and an external generator for the same inputs. Record edits, artifacts, diagnostics and compile time. | A reviewer can reproduce a broken caller and trace its cause without a new compiler feature. |
| 1. Prove the mapping | Use [0003’s SQL fixtures](../0003-typed-sql/experiment.md) to derive a virtual module. Compare it with the baseline. | A schema-only edit changes a Tero diagnostic. A correction passes. A query-only edit refreshes execution even without a type change. |
| 2. Prove project ownership | Exercise selection, dependency validation, stale inputs and complete revision replacement in an isolated harness. | Identical project inputs produce identical declarations and diagnostics offline across native and browser front ends. |
| 3. Decide the language boundary | Review the evidence, costs and alternatives. If warranted, propose Reference rules and corresponding conformance cases in a separate commit. | Approval specifies which declarations are allowed, how inputs are selected and where errors point. Stop here if tooling suffices. |
| 4. Integrate one adapter | Implement the approved rules, preview, navigation, watch mode and deterministic CI path. Test against a real handler. | The integrated build agrees with the baseline, including runtime behaviour. No stale results can produce a successful build. |
| 5. Test portability | Try a different source, such as a GraphQL operation with a pinned schema. | Name exactly which pieces generalize. Require another decision before publishing a third-party extension contract. |

The [first SQL result](../0003-typed-sql/experiment.md) proves part of stage 1. It does not establish the rest of stage 1 or a need for compiler integration.

## Checks that can stop the work

- **Equivalent programs:** compare handwritten, externally generated and mapped declarations. A missing `needs`, missing `try`, incompatible nominal type and invalid opaque construction must fail in the same way.
- **Module boundaries:** collide with a handwritten name, map two files to one name, remove a file, attempt a higher-layer import and introduce a cycle through a mapped declaration. No partial names survive.
- **Freshness:** change only the schema, projection, sort order, codec or analyzer version. Delay an old answer until after a newer one. Change the external revision halfway through a batch. Check both type and executable identity.
- **Tooling:** test a Unicode prefix, multiline diagnostic, missing dependency, unsupported descriptor version and disconnected editor. Navigation must point to original source. Derived interface text is read-only.
- **Execution:** run one fixture first with a fake, then with a real handler. Compare parameter order, actual decoded values, failures and cancellation. Verify that an unavailable analyzer does not affect a built application.
- **Cost:** compare cold and incremental build times, analysis latency, artifact size, peak compiler memory and number of affected callers. Report analyzer work separately from compiler work. Measure before setting budgets.

Keep experiments outside the shipping compiler until the Reference changes. After approval, run the affected crate and browser tests and the compiler gate. The fallback is the ordinary source generator using the same pinned inputs.

## Review questions

The immediate decision is whether the project may supply checked declarations to an existing module. The choice of manifest syntax, descriptor encoding and third-party adapter distribution can wait for evidence. SQL driver selection, codecs and transaction semantics belong to [0003](../0003-typed-sql/README.md).
