import { compileWith } from "./wire.ts";
import type { CompilerExports } from "./abi.ts";
import type { CompileReply, CompileRequest } from "./protocol.ts";
import { loadWasm } from "./load-wasm.ts";
import { requireWasmFeatures } from "./features.ts";
import { internalFailure, messageOf } from "./failure.ts";

interface WorkerScope {
  onmessage: ((event: MessageEvent<CompileRequest>) => void) | null;
  postMessage(message: CompileReply): void;
}

const scope = globalThis as unknown as WorkerScope;
let compiler: Promise<CompilerExports> | undefined;

async function loadCompiler(): Promise<CompilerExports> {
  requireWasmFeatures();
  const module = await loadWasm(new URL("../dist/tero_compiler.wasm", import.meta.url));
  if (WebAssembly.Module.imports(module).length !== 0) {
    throw new Error("the compiler module must have no imports");
  }
  const instance = await WebAssembly.instantiate(module);
  return instance.exports as unknown as CompilerExports;
}

scope.onmessage = (event) => {
  const request = event.data;
  compiler ??= loadCompiler();
  void compiler.then(
    (exports) => {
      try {
        const result = compileWith(exports, request.files);
        scope.postMessage({ type: "compiled", id: request.id, result, memoryBytes: exports.memory.buffer.byteLength });
      } catch (error) {
        scope.postMessage({
          type: "compiled", id: request.id, result: internalFailure(messageOf(error)), discard: true,
        });
      }
    },
    (error: unknown) => scope.postMessage({
      type: "compiled", id: request.id, result: internalFailure(messageOf(error)), discard: true,
    }),
  );
};
