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
  const waiting = new Map<number, { resolve: (result: CompileResult) => void; reject: (error: Error) => void }>();
  let next = 0;
  let failure: Error | null = null;
  const close = (error: Error) => {
    failure ??= error;
    worker.terminate();
    for (const pending of waiting.values()) pending.reject(failure);
    waiting.clear();
  };
  worker.onmessage = (event: MessageEvent<CompileReply>) => {
    const pending = waiting.get(event.data.id);
    waiting.delete(event.data.id);
    pending?.resolve(event.data.result);
  };
  worker.onerror = (event) => {
    event.preventDefault();
    close(new Error(event.message || "the compiler worker failed"));
  };
  worker.onmessageerror = () => close(new Error("the compiler worker sent an unreadable message"));
  return {
    compile(files) {
      if (failure) return Promise.reject(failure);
      const id = next++;
      return new Promise((resolve, reject) => {
        waiting.set(id, { resolve, reject });
        try {
          worker.postMessage({ type: "compile", id, files });
        } catch (error) {
          waiting.delete(id);
          reject(error);
        }
      });
    },
    dispose() {
      close(new Error("the compiler was disposed"));
    },
  };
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
  if (!Number.isInteger(fuel) || fuel < 1 || fuel > 2_147_483_647) {
    throw new RangeError("fuel must be a positive signed 32-bit integer");
  }
  const worker = new Worker(new URL("./run-worker.ts", import.meta.url), { type: "module" });
  let settled = false;
  let resolveDone: (end: RunEnd) => void = () => {};
  const done = new Promise<RunEnd>((resolve) => { resolveDone = resolve; });
  const finish = (end: RunEnd) => {
    if (settled) return;
    settled = true;
    worker.terminate();
    resolveDone(end);
  };
  worker.onmessage = (event: MessageEvent<RunMessage>) => {
    if (settled) return;
    const message = event.data;
    if (message.type === "end") {
      finish(message.end);
    } else {
      try {
        output(message.stream, message.text);
      } catch (error) {
        finish({ kind: "error", message: error instanceof Error ? error.message : String(error) });
      }
    }
  };
  worker.onerror = (event) => {
    event.preventDefault();
    finish({ kind: "error", message: event.message || "the run worker failed" });
  };
  worker.onmessageerror = () => finish({ kind: "error", message: "the run worker sent an unreadable message" });
  try {
    const request: RunRequest = { type: "run", program, runtime: null, fuel };
    worker.postMessage(request);
  } catch (error) {
    finish({ kind: "error", message: error instanceof Error ? error.message : String(error) });
  }
  return { stop: () => finish({ kind: "stopped" }), done };
}
