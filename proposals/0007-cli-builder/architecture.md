# Command model and delivery

[0007 · CLI builder](README.md) · [Experiment](experiment.md)

## Separate three kinds of work

1. **Define and validate.** Collect command names, aliases, descriptions, positionals, options, choices, defaults and forwarding policy. Reject duplicate siblings, colliding aliases, invalid defaults and ambiguous positional layouts before accepting user input. Shared options must be included explicitly.
2. **Parse and inspect.** Take an array of argument strings. Return a typed invocation, a request for help, version or description, or a structured usage error. This stage never reads configuration files, contacts providers, prints or exits. A renderer can also consume the metadata directly.
3. **Execute.** Match the invocation and call the selected Tero function. Only the entry point reads host arguments, installs handlers, renders the outcome and returns an exit code. A help request does not execute a command.

A command tree can have leaves with different input types. For the first consumer, try an application sum with one variant per leaf. Each typed parser produces its variant. An exhaustive match selects the command implementation under `[matching.coverage.complete]`. This checks the implemented cases, not whether a dynamic list contains all the leaves. Test the list independently.

Do not store callbacks that capture `Env`, `Fs` or other capabilities. A stored pure update can be written at its storage site. A helper cannot accept a bare callback and simply retain it in a returned record. See `[capabilities.lambda.escape]` and `[capabilities.lambda.escape_check]`. Use `Result` for fallible conversion inside a function value under `[failures.lambda.no_fail]`.

## Proposed parsing contract

| Input | Behavior |
|---|---|
| `check -v -f json` | Resolve aliases to canonical options before checking duplicates. |
| `check --format=json` | Same value as two separate tokens. Split only the first `=`. |
| `check --format` | Missing value. Report the option and token index. |
| `check -f xml` | Invalid choice. Show allowed labels without echoing the rejected value. |
| `check -v --verbose` | Duplicate single-use option. A repeatable option instead preserves order. |
| `check --unknown` | Unknown option. Do not silently treat it as a positional. |
| `run -- tool --help "a b" ""` | Forward `tool`, `--help`, one argument containing a space and one empty argument. No joining, re-tokenizing or shell evaluation. |
| `check -- --help` | End option parsing. Reject the extra positional because `check` has none. |

Start with explicit aliases, no short-option clusters or implicit negation. Define required, optional, defaulted and repeated input separately. A required option must not need a fabricated initial value. Try parsing into a draft with `Option` fields followed by an explicit conversion into the final record. Compare that design with typed field parsers combined by a record constructor. Include the number of repeated names and the quality of compiler errors in the comparison.

## Diagnostics and streams

Keep definition errors, usage errors and application failures distinct. A usage error carries a stable code, command path, zero-based token index when present, and the declared option name when known. Never include an entire argument vector in diagnostics. Help and successful machine output use stdout. Diagnostics use stderr. Reserve 0 for success, 2 for incorrect invocation and 1 for command failure in the pilot. A future launcher needs its own policy for child exit and signals.

Treat `--describe` as a versioned contract. Include names, aliases, choices, cardinality, public defaults, positionals, nested commands and forwarding behavior. Omit runtime values. Completion reads the same metadata. An agent must be able to form a valid invocation without scraping human help.

## Delivery checks

| Step | Exit check |
|---|---|
| 1. Typed leaf | [Prototype](experiment.md): parse a flag and an enumerated option into a named record. Change a field to the wrong type and confirm the compiler rejects it. |
| 2. Inspectable definitions | Add a required positional, a repeated option and a custom value parser. Change a default once and observe identical behavior in parsing, help and `--describe`. Reject colliding aliases. |
| 3. Command tree | Test `check`, `run` and a nested command with distinct input types. Assert identical token boundaries after `--` and zero application calls for help and invalid input. |
| 4. Host integration | Run a compiled executable with OS arguments. Capture both streams and exit codes. Verify the same cases with fake arguments and console handlers. |
| 5. Second consumer | Write a small unrelated CLI. Remove configuration-specific assumptions before stabilizing the package. Add completion after the description format is useful. |

## Reference boundary

- [Host interface](../../spec/reference/16-host-interface.md): `[host.entry.main]` and provisional `[host.entry.exit_code]` put process exit at the application boundary.
- [Standard modules](../../spec/reference/19-standard-modules.md): provisional `[host.args.operations]` explicitly assigns flag parsing to a package. `[host.args.fake]`, `[host.console.operations]` and `[host.console.fake]` describe the intended host tests. Host support must be verified independently of a successful in-memory parse.
- [Capabilities](../../spec/reference/11-capabilities-and-handlers.md), [failures](../../spec/reference/12-failures.md) and [matching](../../spec/reference/09-matching.md) constrain the callback and dispatch model above.
