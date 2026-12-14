import { readFileSync } from "node:fs";
import { runProgram } from "../src/host.ts";

const [modulePath, runtimePath] = process.argv.slice(2);
const program = new WebAssembly.Module(readFileSync(modulePath));
const runtime = runtimePath ? new WebAssembly.Module(readFileSync(runtimePath)) : null;

const end = await runProgram({
  program,
  runtime,
  fuel: 100_000,
  output: (stream, text) => console.log(JSON.stringify({ event: "output", stream, text })),
  shouldStop: () => false,
  pause: () => new Promise((resolve) => setTimeout(resolve, 0)),
});

if (end.kind === "exit") {
  console.log(JSON.stringify({ event: "exit", code: end.code }));
} else {
  console.log(JSON.stringify({ event: end.kind, end }));
}
