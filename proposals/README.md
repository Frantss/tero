# Tero design proposals

Use a proposal for a change that spans several Reference chapters, compiler subsystems or delivery stages. Small language decisions can go directly into the [Reference](../spec/README.md).

## Index

| ID | Proposal | Status |
|---|---|---|
| 0001 | [Runtime observability](0001-runtime-observability/README.md) | Proposed |
| 0002 | [Project-aware extensions](0002-checked-literals/README.md) | Proposed |
| 0003 | [Typed SQL from project queries](0003-typed-sql/README.md) | Draft |
| 0004 | [Declarative components and typed events](0004-declarative-components/README.md) | Draft |
| 0005 | [One Tero API for RPC and REST](0005-web-api/README.md) | Draft |
| 0006 | [Web servers as Tero’s first real-world workload](0006-web-servers/README.md) | Draft |
| 0007 | [A typed CLI builder in Tero](0007-cli-builder/README.md) | Draft |
| 0008 | [A schema-driven configuration manager in Tero](0008-configuration-manager/README.md) | Draft |
| 0009 | [Self-hosting Tero](0009-self-hosting/README.md) | Draft |
| 0010 | [Live diagnostics and type hints in the Playground](0010-playground-analysis/README.md) | Draft |
| 0011 | [Refinement types](0011-refinement-types/README.md) | Accepted |
| 0012 | [Incremental compiler checks and validation](0012-incremental-checks/README.md) | Draft |

## Writing a proposal

Take the next unused four-digit number and add a directory named `NNNN-short-name`. Add one row to the index. Keep the number and path stable so links survive changes in status.

Start with `README.md`. State the status, the decision requested, a concrete example, the limits of the change and the relevant Reference rules. Link to `architecture.md`, `implementation.md` and `verification.md` when the design, stages and checks need their own pages.

## Decisions and delivery

| Status | Meaning |
|---|---|
| Draft | The design is being written. |
| Proposed | The author is asking for review. |
| Accepted | The design has been approved. |
| Implementing | Work has started. |
| Implemented | The delivery checks have passed. |
| Rejected | The proposal was declined. |
| Superseded | Another proposal replaces this one. |

Update the index and the proposal together. Record the date and reason for each decision in the proposal. Keep rejected and superseded proposals, and link replacements in both directions.

The Reference decides language behaviour. Acceptance records design intent. Commit any language changes to the Reference separately before implementing them. Keep backend details in the compiler’s contracts once implemented.
