# Can a CLI parser return a named record?

[0007 · CLI builder](README.md) · [Source](prototype/check.tero) · [Delivery checks](architecture.md)

**Yes, for a command with defaulted fields.** `Command<T>` starts with `initial: T`. A choice maps a label to a pure `(T) => T` update. A flag supplies one update. The generic parser applies them to a value of `T` and returns that same type. The labels used for matching live in the definition, so a renderer can enumerate them without calling an update.

The program ran on 15 December 2026 with the Tero compiler worktree at `26b3f88`, using its existing compiler and runtime Wasm artifacts. The seven lines below are observed stdout in fixture order. The program exited with code 0.

```text
check table false
check json true
check table true
missing --format
invalid --format
duplicate --verbose
unknown option
```

Changing `verbose: true` in the flag update to `verbose: Format.Table` produced `[types.subtype.none]` with ``expected `Bool`, found `Format` ``. The rule is Draft in [chapter 6](../../spec/reference/06-types.md). This records the behavior of the tested compiler.

## Reproduce

Set `COMPILER` to the absolute path of the compiler worktree’s `compiler/` directory. Run the following from this proposal directory with Node supporting TypeScript type stripping. It uses the existing `programs/hello` project and module metadata, and substitutes the fixture in memory.

```sh
export FIXTURE="$PWD/prototype/check.tero"
(
  cd "$COMPILER" || exit 1
  node --input-type=module <<'JS'
import { readFileSync } from "node:fs";
import { compileWith } from "./web/src/wire.ts";
import { runProgram } from "./web/src/host.ts";

const wasm = name => new WebAssembly.Module(readFileSync(`web/dist/tero_${name}.wasm`));
const files = Object.fromEntries(["project.tero", "app/mod.tero"].map(
  name => [name, readFileSync(`programs/hello/${name}`, "utf8")],
));
files["app/main.tero"] = readFileSync(process.env.FIXTURE, "utf8");
const build = compileWith(new WebAssembly.Instance(wasm("compiler")).exports, files);
if (!build.ok) throw new Error(JSON.stringify(build.diagnostics));
console.log(await runProgram({
  program: new WebAssembly.Module(build.module),
  runtime: wasm("rt"),
  fuel: 1000000,
  output: (_, text) => process.stdout.write(text),
  stop: new AbortController().signal,
  pause: async () => {},
}));
JS
)
```

## Limits

The caller selects `check` before parsing. The fixture feeds fixed arrays to the parser. It does not exercise OS arguments, subcommands, serialization, generated help, required fields, positionals or execution. A choice consumes the next token even if it looks like a flag. The recursive implementation scans definitions for each token and has not been tested on large argument lists.

A well-typed update can still change the wrong field or do nothing. The type check guarantees the record shape, not the meaning of each option. The next test should compare the declared choices with actual parsed values and descriptions.
