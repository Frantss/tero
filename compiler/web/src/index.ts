import { internalFailure } from "./failure.ts";
import type {
  CompileReply, CompileRequest, CompileResult, OutputStream, RunEnd, RunMessage, RunRequest,
} from "./protocol.ts";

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
  readonly memoryBytes?: number;
  compile(files: Record<string, string>): Promise<CompileResult>;
  dispose(): void;
}

export const DEFAULT_COMPILE_TIMEOUT_MS = 30_000;

export interface CompilerWorker {
  onmessage: ((event: { data: CompileReply }) => void) | null;
  onerror: ((event: { message?: string; preventDefault(): void }) => void) | null;
  onmessageerror: (() => void) | null;
  postMessage(message: CompileRequest): void;
  terminate(): void;
}

export interface CompilerOptions {
  timeoutMs?: number;
  spawn?: () => CompilerWorker;
}

interface Job {
  id: number;
  files: Record<string, string>;
  resolve: (result: CompileResult) => void;
  reject: (error: Error) => void;
}

function spawnCompileWorker(): CompilerWorker {
  return new Worker(new URL("./compile-worker.ts", import.meta.url), { type: "module" }) as unknown as CompilerWorker;
}

export function createCompiler(options: CompilerOptions = {}): Compiler {
  const timeoutMs = options.timeoutMs ?? DEFAULT_COMPILE_TIMEOUT_MS;
  const spawn = options.spawn ?? spawnCompileWorker;
  const queue: Job[] = [];
  let worker: CompilerWorker | null = null;
  let current: Job | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let disposed: Error | null = null;
  let next = 0;
  let memoryBytes: number | undefined;

  const retire = () => {
    clearTimeout(timer);
    worker?.terminate();
    worker = null;
    current = null;
  };
  const start = (): CompilerWorker => {
    const created = spawn();
    created.onmessage = (event) => {
      const job = current;
      if (created !== worker || !job || event.data.id !== job.id) return;
      memoryBytes = event.data.memoryBytes;
      if (event.data.discard) {
        retire();
      } else {
        clearTimeout(timer);
        current = null;
      }
      job.resolve(event.data.result);
      dispatch();
    };
    created.onerror = (event) => {
      event.preventDefault();
      if (created !== worker) return;
      const job = current;
      retire();
      job?.reject(new Error(event.message || "the compiler worker failed"));
      dispatch();
    };
    created.onmessageerror = () => {
      if (created !== worker) return;
      const job = current;
      retire();
      job?.reject(new Error("the compiler worker sent an unreadable message"));
      dispatch();
    };
    return created;
  };
  const dispatch = () => {
    if (disposed || current || queue.length === 0) return;
    const job = queue.shift() as Job;
    try {
      worker ??= start();
      current = job;
      memoryBytes = undefined;
      timer = setTimeout(() => {
        if (current !== job) return;
        retire();
        job.resolve(internalFailure(`the compiler did not answer within ${timeoutMs} ms and was stopped`));
        dispatch();
      }, timeoutMs);
      worker.postMessage({ type: "compile", id: job.id, files: job.files });
    } catch (error) {
      retire();
      job.reject(error instanceof Error ? error : new Error(String(error)));
      dispatch();
    }
  };
  return {
    get memoryBytes() { return memoryBytes; },
    compile(files) {
      if (disposed) return Promise.reject(disposed);
      return new Promise((resolve, reject) => {
        queue.push({ id: next++, files, resolve, reject });
        dispatch();
      });
    },
    dispose() {
      disposed ??= new Error("the compiler was disposed");
      const pending = [...(current ? [current] : []), ...queue.splice(0)];
      retire();
      for (const job of pending) job.reject(disposed);
    },
  };
}

export interface RunHandle {
  readonly peakProgramBytes?: number;
  readonly memoryBytes?: number;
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
  let peakProgramBytes: number | undefined;
  let memoryBytes: number | undefined;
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
      memoryBytes = message.memoryBytes;
      peakProgramBytes = message.peakProgramBytes;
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
  return {
    get memoryBytes() { return memoryBytes; },
    get peakProgramBytes() { return peakProgramBytes; },
    stop: () => finish({ kind: "stopped" }),
    done,
  };
}
