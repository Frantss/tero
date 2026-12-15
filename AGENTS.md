# Agents

## The Reference decides

- `spec/` is the source of truth. Code follows the Reference; when they disagree, the code is wrong or the Reference needs a change.
- Change the language in the Reference first, in its own commit, then change the code.
- Never decide an Open or Draft rule in code. Ask, or follow the Draft and say so.
- Cite rule IDs: every compile error, every defect and every conformance test names the rule it checks, such as `[failures.try.marked]`.

## Design proposals

- Follow [the proposal process](proposals/README.md) for changes spanning several chapters, compiler subsystems or delivery stages.
- Keep the index and proposal status in sync. Record acceptance only after explicit approval. An accepted proposal does not override the Reference.

## Writing the Reference

- Follow `spec/reference/02-notation.md`: rule IDs, statuses, "A program must" / "It's a compile error" / "An implementation must" / "is a defect", never "should".
- Every example must obey every rule. Mark examples `// Valid` or `// Invalid: [rule.id]`.
- After a change, keep the annexes, status lines and counts in `spec/README.md` in step.
- Use clear English guided by ASD-STE100.

## Coding standards

1. **YAGNI**: don't build it until it's needed.
2. **KISS**: build the obvious solution first. Optimize when measurements show a need.
3. **Delete aggressively**: remove code you can verify is unused.
4. **Semantic naming**: self-documenting, unambiguous names.
5. **No comments**: let names and structure explain the code.

## Git

- Conventional commits (`feat:`, `fix:`, `docs:`, `test:`, `chore:`), subject on one line.
- One purpose per commit, with its tests and spec changes.
- Linear history: rebase, then merge with `--ff-only`. Never create merge commits.
