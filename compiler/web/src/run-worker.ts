import { runProgram } from "./host.ts";
import { loadWasm } from "./load-wasm.ts";
import { requireWasmFeatures } from "./features.ts";
import type { RunEnd, RunMessage, RunRequest } from "./protocol.ts";

interface WorkerScope {
  onmessage: ((event: MessageEvent<RunRequest>) => void) | null;
  postMessage(message: RunMessage): void;
}

const scope = globalThis as unknown as WorkerScope;
const stop = new AbortController();
let started = false;
let memoryBytes: number | undefined;
let peakProgramBytes: number | undefined;

async function run(request: Extract<RunRequest, { type: "run" }>): Promise<RunEnd> {
  try {
    requireWasmFeatures();
    const program = new WebAssembly.Module(request.program as Uint8Array<ArrayBuffer>);
    const runtime = request.runtime ?? await loadWasm(new URL("../dist/tero_rt.wasm", import.meta.url));
    return await runProgram({
      program, runtime, fuel: request.fuel,
      onMemory: (bytes, peak) => {
        memoryBytes = bytes;
        peakProgramBytes = peak;
      },
      output: (stream, text) => scope.postMessage({ type: "output", stream, text }),
      stop: stop.signal,
      pause: () => new Promise((resolve) => setTimeout(resolve, 0)),
    });
  } catch (error) {
    return { kind: "error", message: error instanceof Error ? error.message : String(error) };
  }
}

scope.onmessage = (event) => {
  const request = event.data;
  if (request.type === "stop") {
    stop.abort();
  } else if (!started) {
    started = true;
    void run(request).then((end) => scope.postMessage({ type: "end", end, memoryBytes, peakProgramBytes }));
  }
};
