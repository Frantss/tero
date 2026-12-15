# @tero/web

A dependency-free runtime package. The dev dependencies are TypeScript, Vite,
Bun's types, and Playwright Core. Browser tests use an installed browser; they
never download one.

From `compiler/web/`, the three commands are:

1. Build the compiler and runtime:
   ```sh
   bun install && bun install --cwd example && CARGO_BUILD_JOBS=4 bun run build:wasm
   ```
2. Type-check and test, including the production Vite bundle and browser fixture:
   ```sh
   cargo run -q -p tero_wasm --example clock_fixture
   bun run check && bun run test && bun run build:example && bun run test:browser
   ```
3. Consume the local package in the example site:
   ```sh
   bun run example
   ```

The example's dependency is `"@tero/web": "file:.."`. In the Solid/Vite site's
package.json, use a `file:` path to this directory instead. Vite consumes the
exported TypeScript sources, discovers both module workers, and emits the
`dist/tero_compiler.wasm` and `dist/tero_rt.wasm` assets. If the package is linked
outside the site's root, allow its directory in Vite's `server.fs.allow`, as in
`example/vite.config.ts`. No framework or Vite wasm plugin is needed.

Importing `@tero/web` on a server creates no workers, fetches no assets, and
instantiates no wasm. Call the API only on the client (for Solid, in an event
handler or `onMount`; dispose the compiler and stop any run in `onCleanup`).

```ts
import { createCompiler, runModule } from "@tero/web";

const compiler = createCompiler();
const result = await compiler.compile(files);
if (result.ok) {
  const run = runModule(result.module, (stream, text) => appendOutput(stream, text));
  const end = await run.done;
}
compiler.dispose();
```

## API

```ts
function createCompiler(options?: { timeoutMs?: number }): Compiler;
interface Compiler {
  compile(files: Record<string, string>): Promise<CompileResult>;
  dispose(): void;
}
type CompileResult =
  | { ok: true; module: Uint8Array }
  | { ok: false; diagnostics: Diagnostic[] };

function runModule(
  program: Uint8Array,
  output: (stream: "stdout" | "stderr", text: string) => void,
  fuel?: number,
): RunHandle;
interface RunHandle {
  stop(): void;
  done: Promise<RunEnd>;
}
type RunEnd =
  | { kind: "exit"; code: number }
  | { kind: "defect"; defect: { rule: string; site: Site | null; reason?: string } }
  | { kind: "stopped" }
  | { kind: "error"; message: string };
interface Site { path: string; line: number; column: number }
```

`DEFAULT_FUEL` is 100,000. Fuel must be a positive signed 32-bit integer.
It controls scheduling slices, not a time or execution limit. Pure code never
yields. `stop()` terminates its fresh worker immediately, with no cleanup
([host.cancel.signal], [capabilities.cleanup.defect], BACKEND.md §9).
Calling it again, or after completion, has no effect. Output is delivered before
the final result and is not buffered until execution finishes.

`Never.unreachable` reports `memory.defect.explicit` with the call site and the exact
String argument in `reason`, including an empty string. Other defects omit `reason`.

An uncaught failure of main is the emitter's literal-form stderr output and exit
1 ([host.entry.signature]); it is not a separate protocol event. An invalid
`ExitCode.Failure` is a positioned [host.entry.exit_code] defect. Engine stack
overflow maps to [functions.recursion.stack] without a position. Other traps,
invalid modules, loading errors, and runtime internal errors are `error`, not
language defects. M3 host waiting is not implemented; an Idle status reports an
error. A stalled program is the defect [host.run.stalled], with no position.

Each compiler owns one worker and runs one compilation at a time; later
requests wait in order. A trap or panic inside the compiler, a failed compiler
load, and a compilation that does not answer within `timeoutMs` (30 s by
default) each give an internal diagnostic for that request and end the worker;
the next request starts a fresh one. Disposal rejects pending and subsequent
requests. Other worker failures reject the running compilation and the next
request starts a fresh worker. Run errors always settle `done`; a throwing output callback ends
the run with an error. Transport failures do not acquire a language rule ID.

## Boundary and build

The raw compiler C ABI and little-endian project format are BACKEND.md §8.1.
`src/abi.ts` is checked-in generated source; its compiler export signatures,
output kinds, diagnostic types, and ABI constants come from `tero_web`.
Regenerate it with `TERO_REGENERATE=1 cargo test -p tero_web` in `compiler/`.
No dependency was added to that crate or to `tero_abi`.

The compiler loads inside its worker on the first request, after checking the
required wasm features. A run request with `runtime: null` selects the bundled
runtime inside the run worker; an explicit module selects that runtime. This
keeps wasm loading off the page while preserving the §8.3 message shape.
The lower-level `host.ts` runner still accepts null for runtime-free modules.
The worker's soft-stop message stops between slices; the public stop is hard.

The build uses the workspace's size-optimised `web` profile. Wasm, bundles,
and node_modules are ignored. The loader reads file URLs through Bun when
testing and uses fetch in browsers, without depending on a wasm MIME type.

`test/programs.test.ts` and the browser test compile the real
`programs/hello` files, a variant, three source errors and a program that never
returns, and run them with the real runtime. Hand-emitted fixtures cover what
the emitter cannot produce from source yet. These fixtures include the init
record, imported memory/table, relocated static data, and runtime scheduler used
by the existing Rust toolchain tests.
Browser tests check dev and production assets, positioned defects, output before
exit, immediate Stop during infinite tail recursion, and keyboard/mobile use.
Set `TERO_BROWSER` to an installed Chromium executable to override discovery.

The example is deliberately an unstyled integration fixture, not the playground.
Its native controls, small textarea, and wrapping output keep it usable by
keyboard and at narrow widths. It introduces no design system.
