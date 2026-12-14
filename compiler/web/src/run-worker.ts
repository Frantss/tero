import { runProgram } from "./host.ts";
import type { RunMessage, RunRequest } from "./protocol.ts";

interface WorkerScope {
  onmessage: ((event: MessageEvent<RunRequest>) => void) | null;
  postMessage(message: RunMessage): void;
}

const scope = globalThis as unknown as WorkerScope;
let stopRequested = false;

scope.onmessage = (event) => {
  const request = event.data;
  if (request.type === "stop") {
    stopRequested = true;
    return;
  }
  void runProgram({
    program: new WebAssembly.Module(request.program as Uint8Array<ArrayBuffer>),
    runtime: request.runtime,
    fuel: request.fuel,
    output: (stream, text) => scope.postMessage({ type: "output", stream, text }),
    shouldStop: () => stopRequested,
    pause: () => new Promise((resolve) => setTimeout(resolve, 0)),
  }).then((end) => scope.postMessage({ type: "end", end }));
};
