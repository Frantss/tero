import {readFileSync, readSync} from "node:fs";
import {runProgram} from "./src/host.ts";

const runtime = new WebAssembly.Module(readFileSync(process.argv[1]));
WebAssembly.Memory = class extends WebAssembly.Memory {
  constructor(options) { super({...options, maximum:256}); }
};
function read(size) {
  const bytes = Buffer.alloc(size);
  for (let offset = 0; offset < size;) {
    const n = readSync(0, bytes, offset, size-offset);
    if (!n) process.exit(0);
    offset += n;
  }
  return bytes;
}

for (;;) {
  const program = new WebAssembly.Module(read(read(4).readUInt32LE()));
  let output = "";
  const end = await runProgram({
    program, runtime, fuel:1000,
    output(stream, text) { output += text; },
    shouldStop: () => false,
    pause: async () => {},
  });
  console.log(end.kind === "exit" && end.code === 0 ? output.trim().replaceAll("\n", "|") : JSON.stringify({end,output}));
}
