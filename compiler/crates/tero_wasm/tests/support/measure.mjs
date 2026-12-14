import { readFileSync } from "node:fs";
import { runProgram } from "./src/host.ts";

const [program, runtime] = process.argv.slice(1, 3).map(
  path => new WebAssembly.Module(readFileSync(path)),
);

async function run() {
  let start, elapsed, result;
  const end = await runProgram({
    program, runtime, fuel: 1000,
    output(stream, text) {
      const line = text.trim();
      if (line === "start") start = performance.now();
      else if (line === "stop") elapsed = performance.now() - start;
      else if (line) result = line;
    },
    stop: new AbortController().signal,
    pause: async () => {},
  });
  if (end.kind !== "exit" || end.code !== 0 || !Number.isFinite(elapsed)) {
    throw Error(JSON.stringify(end));
  }
  return { result, elapsed };
}

const { result, elapsed } = await run();
if (process.argv[3] === "time") {
  const count = elapsed < 50 ? 11 : elapsed < 500 ? 7 : elapsed < 3000 ? 5 : 3;
  const times = [];
  for (let i = 0; i < count; i++) {
    const trial = await run();
    if (trial.result !== result) throw Error("inconsistent result: " + trial.result);
    times.push(trial.elapsed);
  }
  times.sort((a, b) => a - b);
  console.log(result, times[Math.floor(count / 2)]);
} else {
  console.log(result, elapsed);
}
