import { readFileSync } from "node:fs";
import { runProgram } from "../src/host.ts";

const [modulePath, runtimePath, mode] = process.argv.slice(2);
const program = new WebAssembly.Module(readFileSync(modulePath));
const runtime = runtimePath ? new WebAssembly.Module(readFileSync(runtimePath)) : null;

let now = 0n;
const clock = mode === "--fake-clock" ? {
  steadyNow: () => now,
  wallNow: () => now,
  async waitUntil(deadline: bigint) {
    if (deadline <= now) throw new Error("Idle with a due timer");
    now = deadline;
    console.log(JSON.stringify({ event: "wake", nanos: String(now) }));
  },
} : undefined;

const end = await runProgram({
  clock,
  program,
  runtime,
  fuel: 100_000,
  output: (stream, text) => console.log(JSON.stringify({ event: "output", stream, text })),
  stop: new AbortController().signal,
  pause: () => new Promise((resolve) => setTimeout(resolve, 0)),
});

if (end.kind === "exit") {
  console.log(JSON.stringify({ event: "exit", code: end.code }));
} else {
  console.log(JSON.stringify({ event: end.kind, end }));
}
