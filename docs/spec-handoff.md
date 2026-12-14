# Handoff: write the Tero language reference and conformance suite

Status: proposal accepted as the direction. Three points still need the user's answer; see [Open points](#open-points). Until the user answers, use the defaults given there.

## Goal

Turn Tero's decision record into a **reference**: numbered rules, precise enough that any implementation (the JS backend today, C and wasm later) can be tested against them. Each rule must have tests that run on every backend.

## Background

- Tero is a typed, functional, effects-based language with pattern matching and a small surface. People read it, and agents mostly write it.
- The spec is `~/.local/share/opencode/files/docs/tero/syntax.md`, about 1,700 lines. It is a **decision record**: rules mixed with reasons and with the options that were rejected. Its §16 lists open and on-hold items.
- `~/.local/share/opencode/files/docs/tero/implementation/gaps.md` holds about 100 decisions that the implementation took where the spec was silent. Many of them are rules the reference must state.
- The implementation is the worktree `~/development/tero-spec`, on branch `feat/full-spec` (Rust compiler, JS output). Nothing is pushed.
- Tests that exist now, run by `tests/examples.rs`:
  - `examples/*.tero` with `.out`: expected output.
  - `examples/errors/*.tero` with `.err`: 381 programs that must fail, compared by **message text**.
  - `examples/projects/*`: multi-file projects.
  - `tests/runtime/*.test.js`: runtime unit tests.

## Prior art the design follows

| Source | Take |
|---|---|
| Rust Reference (`r[...]` rule IDs; tests tagged `//@ reference:`; coverage tooling) | Rule IDs, and coverage linked to tests |
| Ferrocene FLS | One paragraph is the unit a test points to. Keep IDs stable |
| ECMAScript + test262 | A suite that runs on any engine, with metadata on each test |
| ESMeta | Rules for running programs written as steps precise enough to run |
| WebAssembly + SpecTec, `.wast` | A reference interpreter is the authority on what a program does (phase 3) |
| PLT Redex, Csmith | Generated programs, compared across implementations (phase 3) |
| Koka papers (MSR-TR-2016-1) | Operational semantics for handlers, `abort` and `finally` |

## What to build

### 1. Reference document

Default location: `spec/` in `~/development/tero-spec`. `syntax.md` stays as the decision record. Do not delete text from it.

One file per chapter:

1. `lexical.md`: characters, tokens, literals and comments.
2. `grammar.md`: the full grammar in EBNF. A test parses every grammar example in the reference.
3. `modules.md`: modules, layers, imports, namespaces and `project.tero`.
4. `types.md`: names, types, records, sum types, brands, shape constraints, inference.
5. `effects.md`: effects, handlers, `with`, setup and `finally`, handler groups and order, `abort`, errors, effect variables.
6. `patterns.md`: matching, exhaustiveness, destructuring.
7. `evaluation.md`: evaluation order, calls, operators, strings and interpolation, tail calls.
8. `machines.md` and `concurrency.md`.
9. `entry.md`: `main`, host handlers, how a program stops.
10. `library.md`: the standard library, operation by operation.
11. `backend-defined.md`: everything that may differ between backends, for example `Int` range, stack depth, `Float` overflow, and timing. Every item says which behaviour is fixed and which may vary.

Rule format:

```markdown
r[effect.abort.value]
When a handler operation calls `abort(v)`, the nearest `with` that provides that handler
stops, and `v` becomes the value of that `with`.

r[effect.abort.type]
The type of `v` must be the type that the `with` produces. If not, the program is
rejected with error E0412.
```

- **ID:** `chapter.topic.rule`, in lowercase, named after the concept and never after a section number. If an ID is renamed, the old ID stays as an alias.
- **Granularity:** one rule is one testable statement. If a sentence holds two "must"s, it is two rules.
- **Rejections:** every rejection names an **error code** (`E` plus 4 digits). The reference keeps the code list in `errors.md`. The message text is not part of the reference.
- **No reasons:** a rule says what holds, not why. Reasons stay in `syntax.md`. A rule may link to its decision.
- **Examples:** in Tero only, and complete (every function they call is in the example). Examples are not normative.
- **Language:** plain ASD-STE100-style English. "Must" is for a rule about programs. "Is" or "does" is for what an implementation does.
- **On-hold and later items from §16:** leave them out. Do not write rules for features the spec puts on hold.

### 2. Conformance suite

Default location: `conformance/<chapter>/` in the same repo.

Each test is a Tero program plus an expectation file:

`conformance/effect/abort_value.tero`

```tero
from "std/core" import { Int, Unit };
from "host/console" import { Console, terminal };

effect Confirm {
  ask() -> Int;
}

handler answering() -> Confirm {
  ask() { abort(7i); }
}

fn confirmed() -> Int {
  let value = with answering() { return Confirm.ask(); };
  return value;
}

fn main() -> Unit {
  with terminal();
  let value = confirmed();
  Console.print("confirmed {value}");
}
```

`conformance/effect/abort_value.expect`

```
rules: effect.abort.value
stage: run
output:
confirmed 7
```

Fields of `.expect`:

| Field | Values |
|---|---|
| `rules` | One or more rule IDs, separated by commas |
| `stage` | `parse`, `check` or `run` |
| `error` | An error code, for `parse` and `check` tests |
| `output` | The exact output, for `run` tests (the rest of the file) |
| `stop` | For a run that must stop the program: the kind of stop that `entry.md` defines |
| `backend` | Only for tests of rules in `backend-defined.md`: which backend the test is for |

Multi-file tests are directories that contain a `project.tero`.

Every rule needs:

- at least one test that the rule **accepts** or that shows its result, and
- for each rejection in the rule, at least one test that is **rejected** with its code.

### 3. Runner and coverage

- **Runner:** for each test, compile with the `tero` binary, then run on Bun **and** on Node. Compare the stage, the error code and the output. Add it as a Rust integration test (`tests/conformance.rs`) next to `tests/examples.rs`, so that `cargo test` runs it.
- **Coverage report:** read all `r[...]` IDs from `spec/*.md` and all `rules:` lines from `conformance/`. Fail when:
  - a rule has no test,
  - a test names an ID that does not exist, or
  - a rejection has no rejection test.
- **Error codes:** the compiler must report error codes. Today it reports only messages. Add the codes as part of this work. Keep the existing messages, and keep `examples/errors` passing.

### 4. Later: reference interpreter (phase 3, not in this handoff)

A slow tree-walking interpreter that works on the source syntax tree and follows `evaluation.md` step by step. It is used to compare the backends on generated well-typed programs. Do not start it. When the reference is complete, write a separate proposal for it.

## How to work

1. **Pilot one chapter first:** default `effects.md`. Write its rules, its tests, the runner and the coverage report. Then stop and report to the user before you go on to other chapters.
2. **Rules come before tests.** Write the rules of a chapter from `syntax.md` and `gaps.md` only, not from the compiler.
3. **Tests come from the rules, by a different worker.** The agent that writes a chapter's tests reads only that chapter of the reference, not the compiler source. This keeps tests from copying the compiler's bugs.
4. **When a test fails, sort it:**
   - **Compiler bug:** record it. Do not change the test to match the compiler.
   - **Wrong rule:** a gap between the rule and `syntax.md`. Fix the rule.
   - **The spec is silent or contradicts itself:** add an item to a `questions.md` for the user. Do not decide it yourself.
5. **Migrate the existing tests:** move `examples/` and `examples/errors/` into `conformance/` only after their rules exist. Tag each one with its rules and its error code. Delete a migrated example only when a conformance test covers the same thing.

## Known spec problems (do not decide these, list them in `questions.md`)

- An `abort` that escapes a spawned job or a machine's `then` work stops the program, instead of ending its `with`.
- `finally` can still abort through an outer handler.
- `Float` overflow gives `Infinity`.
- Three spec examples break the spec's own rules:
  - §15 interpolates `ApiError`, which has no `to_string`.
  - §11 `invoices_from` shadows `url`.
  - §11 background `main` lists `native_tasks()` first, against the alphabetical tie-break.
- M2 (a lambda can't refer to itself) and M5 (no identity) are relied on by the optimizations but are not in `syntax.md`.
- Shutdown (§16): how long `main` waits for jobs, and what happens when a job crashes.

## Constraints

- **Approval:**
  - Commit only when the user asks.
  - Never push.
  - `syntax.md` may change only when a user decision lands.
  - Docs inside the repo (`spec/` included) are approved by this handoff only once the user answers open point 1.
- **Models:** writing workers run on Sonnet (`claude-agent/sonnet#high`). Reviews of a finished chapter run on Opus (`claude-agent/opus#high`).
- **Machine (10 cores, 16 GB, disk about 88% full):**
  - At most 2 workers at a time.
  - Build with `CARGO_BUILD_JOBS=4`.
  - Run one test process at a time.
  - Delete build output when done.
  - `timeout` does not exist in this zsh. Use `perl -e 'alarm N; exec @ARGV' cmd`.
- **Language principles to respect:** one way to do each thing, a narrow surface, and no rules that prescribe what user code must do with domain cases. Operations come from effects, and meaning comes from handlers.
- **Reports to the user:** plain ASD-STE100-style English, ending with **Goal / Done / Next / Needs you**. Take design questions one at a time.

## Done when (pilot)

- `spec/effects.md` has IDs on all its rules, and every rule in it can be tested.
- `conformance/effect/` covers every rule, with both acceptance and rejection tests.
- `cargo test` runs the suite on Bun and Node, and the coverage report passes, or lists only items in `questions.md`.
- The compiler emits error codes for the effect errors, and `examples/errors` still passes.
- A short report lists: rules written, tests written, compiler bugs found and new questions.

## Open points

1. **Location:** the reference in the repo (`spec/`, `conformance/`), with `syntax.md` kept as the decision record. *Default: yes.*
2. **Pilot chapter:** *Default: effects.*
3. **Error codes:** the compiler gets stable codes (`E0412`), and tests compare codes, not message text. *Default: yes.*