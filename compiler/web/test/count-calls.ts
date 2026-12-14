import { readFileSync } from "node:fs";
import { runProgram } from "../src/host.ts";

const [modulePath, runtimePath, ...watched] = process.argv.slice(2);
const program = new WebAssembly.Module(readFileSync(modulePath));
const runtime = new WebAssembly.Module(readFileSync(runtimePath));
const counts: Record<string, number> = Object.fromEntries(watched.map((name) => [name, 0]));

const instantiate = WebAssembly.instantiate.bind(WebAssembly);
WebAssembly.instantiate = ((source: WebAssembly.Module, imports: WebAssembly.Imports) => {
  const counted: WebAssembly.Imports = { ...imports };
  for (const module of ["tero_rt", "tero_host"]) {
    const original = imports?.[module] as Record<string, unknown> | undefined;
    if (!original) continue;
    const wrapped: Record<string, unknown> = {};
    for (const [name, value] of Object.entries(original)) {
      wrapped[name] =
        watched.includes(name) && typeof value === "function"
          ? (...args: unknown[]) => {
              counts[name] += 1;
              return (value as (...inner: unknown[]) => unknown)(...args);
            }
          : value;
    }
    counted[module] = wrapped as WebAssembly.ModuleImports;
  }
  return instantiate(source, counted);
}) as typeof WebAssembly.instantiate;

const end = await runProgram({
  program,
  runtime,
  fuel: 100_000,
  output: (stream, text) => console.log(JSON.stringify({ event: "output", stream, text })),
  stop: new AbortController().signal,
  pause: () => new Promise((resolve) => setTimeout(resolve, 0)),
});

console.log(JSON.stringify({ event: "calls", counts, end: end.kind }));
