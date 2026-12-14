import { compileWith } from "./wire.ts";
import type { CompilerExports } from "./wire.ts";
import type { CompileReply, CompileRequest } from "./protocol.ts";

interface WorkerScope {
  onmessage: ((event: MessageEvent<CompileRequest>) => void) | null;
  postMessage(message: CompileReply): void;
}

const scope = globalThis as unknown as WorkerScope;
const compiler: Promise<CompilerExports> = WebAssembly.instantiateStreaming(
  fetch(new URL("../dist/tero_compiler.wasm", import.meta.url)),
).then((source) => source.instance.exports as unknown as CompilerExports);

scope.onmessage = (event) => {
  const request = event.data;
  void compiler.then((exports) => {
    scope.postMessage({ type: "compiled", id: request.id, result: compileWith(exports, request.files) });
  });
};
