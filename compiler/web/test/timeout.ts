import { createCompiler, type CompilerWorker } from "../src/index.ts";

export const recoveryTimeout = 3000;

export function unresponsiveFirstWorker() {
  let first = true;
  return createCompiler({
    timeoutMs: recoveryTimeout,
    spawn() {
      const worker = new Worker(new URL("../src/compile-worker.ts", import.meta.url), { type: "module" });
      if (first) {
        first = false;
        worker.addEventListener("message", (event) => event.stopImmediatePropagation());
      }
      return worker as unknown as CompilerWorker;
    },
  });
}