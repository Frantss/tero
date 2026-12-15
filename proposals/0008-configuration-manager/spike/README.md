# Configuration manager spike

[0008](../README.md) · [Schema parser](config/schema.tero) · [Resolution](config/resolve.tero) · [Commands](main.tero) · [Tests](test.mjs)

**15 December 2026.** The Tero implementation matched the [five pinned Varlock 1.26.0 cases](../experiment.md) on exit status, failing keys and public values for successful loads. It deliberately omits sensitive values entirely. This is a small subset of the syntax and behavior.

## Try it

From this directory, use Node with TypeScript stripping (tested on 26.13.1) and the compiler worktree’s existing Wasm builds (tested at `26b3f88`). The [0007 harness](../../0007-cli-builder/spike/run.mjs) defaults to the sibling `tero-compiler/compiler` directory. Set `COMPILER` to an absolute path to another `compiler/` directory if needed.

**Use synthetic inputs only.** The harness compiles the supplied values into virtual Tero source. Redacting output does not isolate that source or the Wasm memory from the host.

```sh
node run.mjs --describe
node run.mjs describe -f json
node run.mjs check -v
SPIKE_ENV='{"DATABASE_URL":"https://example.test/db","PORT":"8080"}' node run.mjs load -f json
node --test test.mjs
```

`--describe` inspects the command tree. `describe` reads the schema alone. `check` validates every declared key and reports status without values. `load` adds only successfully decoded public values. The first `check` exits 1 because `DATABASE_URL` is missing from the [sample](../fixtures/.env.schema). The `load` example exits 0 and returns a numeric port, a string environment, a boolean registration flag and a status-only database URL.

Select a different fixture with `--schema path`. `check` and `load` accept `--file path` for one values file. A declared override in `SPIKE_ENV` takes precedence over the file, then the schema default. This JSON object is a test stand-in for the process environment. Values must be strings. The runner never takes `DATABASE_URL` or other application credentials from the surrounding shell automatically.

## Where the work runs

- [0007](../../0007-cli-builder/spike/README.md) supplies the same CLI and terminal modules used by its original two examples. `Command<Request>` parses options, selects the operation and renders help, completion, invocation errors and CLI metadata.
- [Tero](main.tero) requests the schema only after parsing a valid command. The parser checks decorators and declarations before requesting override data. Only `check` and `load` install a supplied `Env` handler. `Env.get` reads declared keys.
- [Resolution](config/resolve.tero) selects sources, follows references, checks sensitivity and converts values. The renderer receives a `Report` per key with no raw candidate. `check` suppresses even public values. Errors include stable codes instead of the rejected text.
- [Output](output.tero) builds tables and JSON-compatible key/value rows. [Node](run.mjs) converts those rows to JSON objects because the compiler cannot express a literal closing brace under `[lexical.string.close_brace]`. The CLI description retains the 0007 array format.

The compiler rejects `native_args`, `native_fs` and `native_env` under `[host.wasm]`. The harness uses private exit codes 70 and 71 to request the schema and overrides respectively. It reruns the virtual program with the requested data. Help needs one pass, schema inspection two, and resolution three. These internal passes are pure apart from console output and supplied reads. Do not add provider calls or process execution to this replay mechanism.

The external exit codes are 0 for success, 1 for a configuration or fixture failure and 2 for invalid CLI usage. Schema and file errors report the first syntax issue with a one-based line number. Value validation accumulates issues across keys. Fixture input and compiler errors use a generic diagnostic at the command line.

## Accepted subset

- LF or CRLF, simple assignments, full-line comments and space-separated decorator tokens. Root `@defaultRequired` and `@defaultSensitive` directives end at `# ---`. Per-key `@required` and `@sensitive` support bare true or explicit `=true` and `=false`. Without a header the spike chooses optional and sensitive. An `@` in a comment starts decorator validation.
- `@type=string`, decimal `port` (one to five digits, 0–65535), lowercase `boolean`, simple `url` and literal `enum(a,b)`. The URL check covers HTTP, HTTPS, Postgres and PostgreSQL schemes with a simple hostname, optional numeric port and optional path. It does not support user information, IPv6 or full URL semantics.
- Unquoted file values use the small character set in `literal_value`. No provider expressions, inline comments, quoting, multiline values or embedded expansion. An entire `$KEY` in a schema or file follows the selected target. Environment values are literal. A cycle, unknown target, invalid target or public reference to a sensitive key fails validation. The resolver walks chains independently and reports affected keys without their values.
- The host normalizes CRLF before compiling. The 0007 literal bridge cannot represent `}`, so braced interpolation is outside this experiment. File reading, parsing and reference traversal are intended for small, trusted fixtures.

## Evidence and next question

The tests cover the five reference cases, read boundaries, file precedence, empty overrides, simultaneous failures, redaction in both output modes, malformed declarations, file policy enforcement and reference chains. The normal suite uses recorded expectations and requires no Varlock installation. The direct comparison used the `load --agent` setup in [the experiment](../experiment.md).

The next useful change is to feed the same parser real runtime input without source generation. Keep `describe` usable without resolving values. Code generation, `diff`, real providers and launching child processes remain separate experiments.
