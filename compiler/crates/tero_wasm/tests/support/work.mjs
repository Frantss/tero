import { readFileSync } from "node:fs";
import { runProgram } from "./src/host.ts";

const runtime = new WebAssembly.Module(readFileSync(process.argv[1]));
const program = new WebAssembly.Module(readFileSync(0));
let counting = false, steps = 0, result = "";
const instantiate = WebAssembly.instantiate;
WebAssembly.instantiate = (module, imports) => {
  if (module === program) {
    const key = WebAssembly.Module.imports(module).find(i => i.name === "rt_walk_top")?.module;
    if (key) {
      const rt = imports[key];
      imports[key] = {
        ...rt,
        rt_walk_top() {
          if (counting) steps++;
          return rt.rt_walk_top();
        },
      };
    }
  }
  return instantiate(module, imports);
};
const end = await runProgram({
  program, runtime, fuel: 1000,
  output(_, text) {
    const line = text.trim();
    if (line === "start") counting = true;
    else if (line === "stop") counting = false;
    else if (line) result = line;
  },
  stop: new AbortController().signal, pause: async () => {},
});
if (end.kind !== "exit" || end.code !== 0) throw Error(JSON.stringify(end));
console.log(result + " " + steps);
