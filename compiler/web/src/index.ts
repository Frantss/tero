import type { CompileReply, CompileResult, OutputStream, RunEnd, RunMessage, RunRequest } from "./protocol.ts";

export type {
  CompileResult,
  DefectReport,
  Diagnostic,
  DiagnosticKind,
  Label,
  OutputStream,
  Position,
  RunEnd,
  Site,
} from "./protocol.ts";

export const DEFAULT_FUEL = 100_000;

export interface Compiler {
  compile(files: Record<string, string>): Promise<CompileResult>;
  dispose(): void;
}

export function createCompiler(): Compiler {
  const worker = new Worker(new URL("./compile-worker.ts", import.meta.url), { type: "module" });
  const waiting = new Map<number, (result: CompileResult) => void>();
  let next = 0;
  worker.onmessage = (event: MessageEvent<CompileReply>) => {
    const resolve = waiting.get(event.data.id);
    waiting.delete(event.data.id);
    resolve?.(event.data.result);
  };
  return {
    compile(files) {
      const id = next++;
      return new Promise((resolve) => {
        waiting.set(id, resolve);
        worker.postMessage({ type: "compile", id, files });
      });
    },
    dispose() {
      worker.terminate();
    },
  };
}

let runtimeModule: Promise<WebAssembly.Module> | null = null;

function loadRuntime(): Promise<WebAssembly.Module> {
  runtimeModule ??= WebAssembly.compileStreaming(fetch(new URL("../dist/tero_rt.wasm", import.meta.url)));
  return runtimeModule;
}

export interface RunHandle {
  stop(): void;
  done: Promise<RunEnd>;
}

export function runModule(
  program: Uint8Array,
  output: (stream: OutputStream, text: string) => void,
  fuel: number = DEFAULT_FUEL,
): RunHandle {
  const worker = new Worker(new URL("./run-worker.ts", import.meta.url), { type: "module" });
  let finish: (end: RunEnd) => void = () => {};
  const done = new Promise<RunEnd>((resolve) => {
    finish = (end) => {
      worker.terminate();
      resolve(end);
    };
  });
  worker.onmessage = (event: MessageEvent<RunMessage>) => {
    const message = event.data;
    if (message.type === "output") {
      output(message.stream, message.text);
    } else {
      finish(message.end);
    }
  };
  void loadRuntime().then((runtime) => {
    const request: RunRequest = { type: "run", program, runtime, fuel };
    worker.postMessage(request);
  });
  return {
    stop() {
      finish({ kind: "stopped" });
    },
    done,
  };
}
