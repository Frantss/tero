import { compileWith } from "./wire.ts";
import type { CompilerExports } from "./abi.ts";
import type { CompileReply, CompileRequest } from "./protocol.ts";
import { loadWasm } from "./load-wasm.ts";
import { requireWasmFeatures } from "./features.ts";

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
      let result;
      try {
        result = compileWith(exports, request.files);
      } catch (error) {
        result = failed(error);
      }
      scope.postMessage({ type: "compiled", id: request.id, result });
    },
    (error: unknown) => scope.postMessage({ type: "compiled", id: request.id, result: failed(error) }),
  );
};

function failed(error: unknown): import("./protocol.ts").CompileResult {
  return {
    ok: false,
    diagnostics: [{
      kind: "internal", rule: null, path: null, start: null, end: null,
      message: error instanceof Error ? error.message : String(error), labels: [],
    }],
  };
}
