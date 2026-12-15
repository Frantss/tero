# CLI builder spike

[0007](../README.md) · [Command definitions](project/app/main.tero) · [Second consumer](repeat.tero) · [Tests](test.mjs)

**15 December 2026.** Tested with Node 26.13.1 and the compiler worktree at `26b3f88`. A single `Command<T>` can return either a record or an application sum. The command tree stores pure decoders. The terminal adapter receives the effectful callback for one invocation and never stores it.

## Run it

From this directory, use a compiler checkout with `web/dist/tero_compiler.wasm` and `web/dist/tero_rt.wasm` already built. The runner defaults to the sibling `tero-compiler/compiler` directory. Set `COMPILER` to another absolute `compiler/` path to override it. No npm install is needed.

```sh
node run.mjs --help
node run.mjs check -v --format=json -p first --file=second
node run.mjs check --describe
node run.mjs check --complete --format=j
node run.mjs schema show PORT
node run.mjs run -- tool --help "two words" "" --
node --test test.mjs
```

The example prints the parsed action for inspection. `check` does not load configuration or select a real output renderer. `run` echoes the argument vector without launching a child. Use synthetic arguments only. The harness embeds them in a virtual Tero source file and recompiles for each invocation.

## What worked

- [Command definitions](project/cli/command.tero) store the default choice as the first typed label. The parser, help, description and completion read the same choices. Swap two labels in the test and the default changes everywhere.
- [Definition validation](project/cli/validate.tero) visits every branch before routing. Duplicate names, aliases or choice labels, invalid default choices, reserved options, empty groups and multiple forwarding fields are definition errors.
- [Parsing](project/cli/parse.tero) resolves a nested path before reading leaf arguments. It supports flags, short aliases, `--key=value`, required, optional, defaulted and repeated options, ordered required positionals and a required forwarding tail. A named value starting with `-` must use `=`. A bare `-` is data. There is no short-flag clustering or implicit negation.
- `--` switches to literal positionals unless a forwarding field is declared. In that case the entire remaining vector goes to that field. No join or split occurs. Help, version, description and completion stop parsing when encountered as options.
- [Terminal execution](project/terminal/run.tero) uses `Args` and `Console`. The application returns its own exit code. Usage errors return 2 with a zero-based index when available. Definition errors return 1. Errors omit rejected token contents. Callers can also use `parse` directly and match the `Problem` variants.
- The [configuration sample](project/app/main.tero) returns `Action.Check`, `Action.Run` or `Action.Show`. The [second application](repeat.tero) substitutes only `app/main.tero` in memory. It uses a required option, an optional suffix and a custom integer check to build a `Repeat` record. Both programs use the same library and terminal code.

The tests run the compiled Tero programs and check stdout, stderr and exit codes. Two negative compiler tests cover `[capabilities.lambda.escape]` and `[matching.coverage.complete]`. Editing the stored decoder to print fails compilation. Adding a new `Action` without a dispatch arm also fails compilation.

## What the compiler permits

`native_args()` is rejected by this Wasm compiler under `[host.wasm]`. The runner supplies a literal argument array to an [ordinary Args handler](project/app/input.tero). JavaScript supplies the tokens and relays output. All option parsing, validation, rendering and dispatch run in Tero. The checked-in [arguments fixture](project/app/arguments.tero) also lets the project compile independently of the runner. This experiment does not test native startup, OS argument decoding or process creation.

The compiler rejects a literal closing brace under `[lexical.string.close_brace]` and the bundled `String` module lacks `from_code_point_value`. The [renderer](project/cli/render.tero) therefore uses JSON arrays for this experiment instead of the object format in 0007. The runner rejects tokens containing a closing brace, unsupported control characters or malformed UTF-16 before generating source. This is a fixture limitation. The parser itself receives ordinary strings.

## Description format for this spike

`--describe` emits `["cli", 1, node]`. A node is `[kind, pathSegments, summary, childrenOrFields]`. A group contains child nodes. A command contains fields in declaration order. Each field is `[kind, names, cardinality, default, choices, summary]`. The canonical name precedes any alias.

```json
["cli",1,["command",["config","schema","show"],"Look up a key",[["positional",["key"],"required",null,[],"Configuration key"]]]]
```

This is a private test format. The small quoting function escapes quotes, backslashes, newline and tab and substitutes `?` for other low control characters in metadata. `--complete PREFIX` prints static matching tokens for the current command, including `--name=choice` forms. It is not a shell integration or a contextual completion engine.

## Remaining design costs

The compiler checks the final result type. It cannot prove that every field referenced by a decoder was registered in its leaf. The parser uses a name-keyed map internally, and a custom decoder returning `Option.None` loses the failing field and reason. Compare a typed conversion error with the existing generic `invalid_input` result before expanding the API. The recursive parser and repeated scans are intended for short command lines. No throughput or stack-depth claims follow from these tests.
