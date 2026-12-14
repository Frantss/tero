import {readFileSync} from "node:fs";
import {runProgram} from "./src/host.ts";

const [program,runtime] = process.argv.slice(1).map(path => new WebAssembly.Module(readFileSync(path)));
let start, elapsed, result;
const end = await runProgram({
  program, runtime, fuel: 1000,
  output(stream,text) {
    switch(text.trim()) {
      case "": break;
      case "start": start = performance.now(); break;
      case "stop": elapsed = performance.now() - start; break;
      default: result = text.trim();
    }
  },
  shouldStop: () => false, pause: async () => {},
});
if (end.kind !== "exit" || end.code !== 0 || !Number.isFinite(elapsed)) throw Error(JSON.stringify(end));
console.log(result, elapsed);
