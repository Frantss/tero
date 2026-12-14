import { readFileSync } from "node:fs";
import { runProgram } from "./src/host.ts";

const [, file, depth, report, pages] = process.argv;
const runtime = new WebAssembly.Module(readFileSync(file));
const program = new WebAssembly.Module(readFileSync(0));
WebAssembly.Memory = class extends WebAssembly.Memory {
  constructor(options) { super({ ...options, maximum: Number(pages) }); }
};
let out = "";
const end = await runProgram({
  program, runtime, fuel: 1000,
  output(_, text) { out += text; },
  shouldStop: () => false, pause: async () => {},
});
if (pages === "64") {
  if (end.kind !== "defect" || end.defect.rule !== "memory.defect.memory" ||
      !end.defect.site?.path.endsWith("main.tero")) throw Error(JSON.stringify(end));
  console.log("positioned");
  process.exit(0);
}
if (end.kind !== "exit") throw Error(JSON.stringify(end));
if (report === "true") {
  if (end.code !== 1) throw Error(JSON.stringify(end));
  let offset = 0;
  function expect(text) {
    if (!out.startsWith(text, offset)) throw Error("wrong literal at " + offset + ": " + out.slice(offset, offset+80));
    offset += text.length;
  }
  expect("Bad.Deep { list: ");
  for (let i = 1; i <= Number(depth); i++) expect("L.Cons { head: " + i + "i, tail: ");
  expect("L.Nil");
  expect(" }".repeat(Number(depth) + 1) + "\n");
  if (offset !== out.length) throw Error("trailing output");
  console.log("reported");
} else {
  if (end.code !== 0) throw Error(JSON.stringify(end));
  process.stdout.write(out);
}
