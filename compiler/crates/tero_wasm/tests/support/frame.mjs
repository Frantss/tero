import {readFileSync, readSync} from "node:fs";
import {runProgram} from "./src/host.ts";

const runtime = new WebAssembly.Module(readFileSync(process.argv[1]));
WebAssembly.Memory = class extends WebAssembly.Memory {
  constructor(options) { super({...options, maximum:256}); }
};
const stepping = process.argv.length > 2;
let cancel;
if (stepping) {
  const instantiate = WebAssembly.instantiate;
  WebAssembly.instantiate = async (...args) => {
    const instance = await instantiate(...args);
    cancel = instance.exports.probe_cancel;
    return instance;
  };
}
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
  let yields = 0;
  const end = await runProgram({
    program, runtime, fuel:stepping ? 1 : 1000,
    output(stream, text) { output += text; },
    stop: new AbortController().signal,
    pause: async () => {
      if (++yields === Number(process.argv[2])) cancel();
    },
  });
  if (stepping) process.stdout.write(`${yields}:`);
  console.log(end.kind === "exit" && end.code === 0 ? output.trim().replaceAll("\n", "|") : JSON.stringify({end,output}));
}
