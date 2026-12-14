import { readdir } from "node:fs/promises";
import { join } from "node:path";
import { compile, initSync } from "../src/compiler/tero_playground.js";
import { runInWorker } from "../src/run.js";

const repository = join(import.meta.dir, "../../..");
const wasm = await Bun.file(join(import.meta.dir, "../src/compiler/tero_playground_bg.wasm")).arrayBuffer();
initSync({ module: new WebAssembly.Module(wasm) });

const failures = [];
let checked = 0;

for (const name of await sourceNames("examples")) {
  const source = await Bun.file(join(repository, "examples", `${name}.tero`)).text();
  const expected = await Bun.file(join(repository, "examples", `${name}.out`)).text();
  const compilation = compile(source);
  checked += 1;
  if (compilation.javascript === undefined) {
    failures.push(`${name}: did not compile: ${compilation.problems.map((problem) => problem.text).join("; ")}`);
    continue;
  }
  const outcome = await runInWorker(() => new Worker(join(import.meta.dir, "../src/run-worker.js")), compilation.javascript);
  const output = outcome.lines.map((line) => `${line}\n`).join("");
  if (outcome.status !== "finished" || output !== expected) {
    failures.push(`${name}: ${outcome.status} ${outcome.error ?? ""}\nexpected:\n${expected}actual:\n${output}`);
  }
}

for (const name of await sourceNames("examples/errors")) {
  const source = await Bun.file(join(repository, "examples/errors", `${name}.tero`)).text();
  const expected = (await Bun.file(join(repository, "examples/errors", `${name}.err`)).text()).trim();
  const compilation = compile(source);
  checked += 1;
  const reported = compilation.problems.map((problem) => problem.text).join("\n");
  if (compilation.javascript !== undefined || !reported.includes(expected)) {
    failures.push(`errors/${name}: expected a problem containing "${expected}", got "${reported}"`);
  }
}

if (failures.length > 0) {
  console.error(failures.join("\n\n"));
  process.exit(1);
}
console.log(`playground compiler and runner: ${checked} examples match`);

async function sourceNames(directory) {
  const names = await readdir(join(repository, directory));
  return names.filter((name) => name.endsWith(".tero")).map((name) => name.replace(/\.tero$/, "")).sort();
}