import {
  ABI_VERSION,
  Export,
  FIRST_STATIC_ADDRESS,
  InternalError,
  LINK_SECTION,
  ModuleName,
  Name,
  RUNTIME_RULES,
  RUNTIME_TABLE_RESERVE,
  RunStatus,
  Stream,
} from "./abi.ts";
import type { DefectReport, OutputStream, RunEnd, Site } from "./protocol.ts";

export interface LinkInfo {
  abi: number;
  static_size: number;
  table_size: number;
  rules: string[];
  sites: Site[];
}

interface Clock {
  steadyNow(): bigint;
  wallNow(): bigint;
  waitUntil(deadline: bigint, signal: AbortSignal): Promise<void>;
}

const systemClock: Clock = {
  steadyNow: () => BigInt(Math.round(performance.now() * 1_000_000)),
  wallNow: () => BigInt(Date.now()) * 1_000_000n,
  waitUntil(deadline, signal) {
    const remaining = deadline - this.steadyNow();
    if (remaining <= 0n) return Promise.resolve();
    const ms = Math.min(2_147_483_647, Number((remaining + 999_999n) / 1_000_000n));
    return new Promise((resolve) => {
      const timer = setTimeout(resolve, ms);
      signal.addEventListener("abort", () => clearTimeout(timer), { once: true });
    });
  },
};

interface HostOperations {
  start(kind: number, ticket: number, args: Uint8Array): Promise<{ bytes: Uint8Array; status: number }>;
  cancel(ticket: number): void;
}

class Wake {
  private notify?: () => void;
  private error?: Error;

  signal(error?: unknown): void {
    if (error !== undefined) this.error = error instanceof Error ? error : new Error(String(error));
    this.notify?.();
  }

  check(): void {
    if (this.error) throw this.error;
  }

  async idle(clock: Clock, deadline: bigint, stop: AbortSignal): Promise<void> {
    if (stop.aborted) return;
    const controller = new AbortController();
    const completion = new Promise<void>((resolve) => { this.notify = resolve; });
    const wake = () => this.signal();
    stop.addEventListener("abort", wake);
    try {
      if (deadline === -1n) await completion;
      else await Promise.race([completion, clock.waitUntil(deadline, controller.signal)]);
    } finally {
      this.notify = undefined;
      stop.removeEventListener("abort", wake);
      controller.abort();
    }
  }
}

export interface RunOptions {
  onMemory?: (bytes: number, peakProgramBytes?: number) => void;
  clock?: Clock;
  operations?: HostOperations;
  stop: AbortSignal;
  program: WebAssembly.Module;
  runtime: WebAssembly.Module | null;
  fuel: number;
  output: (stream: OutputStream, text: string) => void;
  pause: () => Promise<void>;
}

const PAGE = 65_536;
const INITIAL_PAGES = 64;
const MAXIMUM_PAGES = 65_536;

class RuleSignal extends Error {
  kind: "defect" | "undecided";
  report: DefectReport;

  constructor(kind: "defect" | "undecided", report: DefectReport) {
    super(`${kind} [${report.rule}]`);
    this.kind = kind;
    this.report = report;
  }
}

class InternalSignal extends Error {
  code: number;

  constructor(code: number) {
    super(`internal error ${internalName(code)}`);
    this.code = code;
  }
}

function internalName(code: number): string {
  const entry = Object.entries(InternalError).find(([, value]) => value === code);
  return entry ? entry[0] : String(code);
}

export function readLink(program: WebAssembly.Module): LinkInfo {
  const sections = WebAssembly.Module.customSections(program, LINK_SECTION);
  if (sections.length !== 1) {
    throw new Error(`the module has ${sections.length} "${LINK_SECTION}" sections, expected 1`);
  }
  const link = JSON.parse(new TextDecoder().decode(sections[0])) as LinkInfo;
  if (link.abi !== ABI_VERSION) {
    throw new Error(`the module uses ABI ${link.abi}, this host speaks ABI ${ABI_VERSION}`);
  }
  if (!Number.isSafeInteger(link.static_size) || link.static_size < 0 || link.static_size > PAGE * MAXIMUM_PAGES ||
      !Number.isSafeInteger(link.table_size) || link.table_size < 0 ||
      !Array.isArray(link.rules) || !link.rules.every((rule) => typeof rule === "string") ||
      !Object.values(RUNTIME_RULES).every((rule, index) => link.rules[index] === rule) ||
      !Array.isArray(link.sites) || !link.sites.every((site) =>
        site && typeof site.path === "string" && Number.isInteger(site.line) && site.line > 0 &&
        Number.isInteger(site.column) && site.column > 0)) {
    throw new Error("the module has an invalid link section");
  }
  return link;
}

function alignUp(value: number, align: number): number {
  return Math.ceil(value / align) * align;
}

function ensureBytes(memory: WebAssembly.Memory, end: number): void {
  const missing = end - memory.buffer.byteLength;
  if (missing > 0) {
    memory.grow(Math.ceil(missing / PAGE));
  }
}

function hostImports(
  memory: WebAssembly.Memory, link: LinkInfo, options: RunOptions,
  clock: Clock, wake: Wake, program: () => Record<string, (...args: number[]) => number>,
) {
  const decoder = new TextDecoder();
  function stop(kind: "defect" | "undecided", rule: number, site: number, reason?: string): never {
    if (link.rules[rule] === undefined || (site !== -1 && link.sites[site] === undefined)) {
      throw new InternalSignal(InternalError.Corrupt);
    }
    throw new RuleSignal(kind, {
      rule: link.rules[rule],
      site: link.sites[site] ?? null,
      ...(reason === undefined ? {} : { reason }),
    });
  }
  return {
    write(stream: number, address: number, len: number): void {
      if ((stream !== Stream.Stdout && stream !== Stream.Stderr) ||
          address < 0 || len < 0 || address + len > memory.buffer.byteLength) {
        throw new InternalSignal(InternalError.Corrupt);
      }
      const text = decoder.decode(new Uint8Array(memory.buffer, address, len));
      options.output(stream === Stream.Stderr ? "stderr" : "stdout", text);
    },
    defect: (rule: number, site: number) => stop("defect", rule, site),
    explicit_defect(rule: number, site: number, address: number, len: number): never {
      if (address < 0 || len < 0 || address + len > memory.buffer.byteLength) {
        throw new InternalSignal(InternalError.Corrupt);
      }
      const bytes = new Uint8Array(memory.buffer, address, len);
      return stop("defect", rule, site, new TextDecoder("utf-8", { ignoreBOM: true }).decode(bytes));
    },
    undecided: (rule: number, site: number) => stop("undecided", rule, site),
    internal_error(code: number): void {
      if (code === InternalError.ZoneRules) throw new Error("unsupported [prelude.time_zone.rules]: named zone data is unavailable");
      throw new InternalSignal(code);
    },
    steady_now: () => clock.steadyNow(),
    wall_now: () => clock.wallNow(),
    op_start(kind: number, ticket: number, address: number, length: number): void {
      if (!options.operations) throw new InternalSignal(InternalError.NotImplemented);
      const args = new Uint8Array(memory.buffer, address >>> 0, length >>> 0).slice();
      void options.operations.start(kind, ticket, args).then(({ bytes, status }) => {
        const dest = program()[Export.OpBuffer](ticket, bytes.length) >>> 0;
        if (dest === 0) return;
        new Uint8Array(memory.buffer, dest, bytes.length).set(bytes);
        program()[Export.OpComplete](ticket, status);
        wake.signal();
      }).catch((error: unknown) => wake.signal(error ?? new Error("host operation failed")));
    },
    op_cancel(ticket: number): void {
      options.operations?.cancel(ticket);
    },
  };
}

function isStackOverflow(error: unknown): boolean {
  if (typeof error !== "object" || error === null) return false;
  const { name, message } = error as { name?: unknown; message?: unknown };
  if (typeof name !== "string" || typeof message !== "string") return false;
  if (name === "RangeError") return /stack|recursion/i.test(message);
  return name === "InternalError" && /too much recursion/i.test(message);
}

export function endOf(error: unknown): RunEnd {
  if (error instanceof RuleSignal) {
    if (error.kind === "undecided") return { kind: "undecided", undecided: error.report };
    return { kind: "defect", defect: error.report };
  }
  if (isStackOverflow(error)) {
    return { kind: "defect", defect: { rule: RUNTIME_RULES.RecursionStack, site: null } };
  }
  if (error instanceof Error) {
    return { kind: "error", message: error.message };
  }
  return { kind: "error", message: String(error) };
}

export async function runProgram(options: RunOptions): Promise<RunEnd> {
  let memory: WebAssembly.Memory | undefined;
  let programPeak: (() => number) | undefined;
  try {
    if (!Number.isInteger(options.fuel) || options.fuel < 1 || options.fuel > 2_147_483_647) {
      return { kind: "error", message: "fuel must be a positive signed 32-bit integer" };
    }
    const link = readLink(options.program);
    memory = new WebAssembly.Memory({ initial: INITIAL_PAGES, maximum: MAXIMUM_PAGES });
    const table = new WebAssembly.Table({
      initial: options.runtime ? RUNTIME_TABLE_RESERVE : 0,
      element: "anyfunc",
    });
    const env = { [Name.Memory]: memory, [Name.Table]: table };
    const wake = new Wake();
    const clock = options.clock ?? systemClock;
    const host = hostImports(memory, link, options, clock, wake, () => exports);

    let staticBase = FIRST_STATIC_ADDRESS;
    let runtimeExports: WebAssembly.Exports = {};
    if (options.runtime) {
      const runtime = await WebAssembly.instantiate(options.runtime, {
        [ModuleName.Memory]: env,
        [ModuleName.Host]: host,
      });
      runtimeExports = runtime.exports;
      const heapBase = runtime.exports[Name.RuntimeHeapBase] as WebAssembly.Global;
      staticBase = Math.max(staticBase, Number(heapBase.value));
    }
    staticBase = alignUp(staticBase, 16);
    ensureBytes(memory, staticBase + link.static_size);
    const tableBase = table.length;
    table.grow(link.table_size);

    const program = await WebAssembly.instantiate(options.program, {
      [ModuleName.Memory]: env,
      [ModuleName.Link]: {
        [Name.StaticBase]: new WebAssembly.Global({ value: "i32", mutable: false }, staticBase),
        [Name.TableBase]: new WebAssembly.Global({ value: "i32", mutable: false }, tableBase),
      },
      [ModuleName.Host]: host,
      [ModuleName.Runtime]: runtimeExports,
    });
    for (const name of [Export.Init, Export.Run, Export.ExitCode]) {
      if (typeof program.exports[name] !== "function") throw new Error(`missing program export ${name}`);
    }
    const exports = program.exports as Record<string, (...args: number[]) => number>;
    const peak = runtimeExports.rt_peak_segment_bytes;
    if (typeof peak === "function") programPeak = () => link.static_size + (peak() >>> 0);
    if (exports[Export.Init]() !== 0) {
      return { kind: "error", message: "the program refused to start" };
    }
    for (;;) {
      wake.check();
      if (options.stop.aborted) {
        return { kind: "stopped" };
      }
      const status = exports[Export.Run](options.fuel);
      switch (status) {
        case RunStatus.Done:
          {
            const code = exports[Export.ExitCode]();
            if (!Number.isInteger(code) || code < 0 || code > 255) {
              return { kind: "error", message: "the program returned an invalid exit status" };
            }
            return { kind: "exit", code };
          }
        case RunStatus.Yield:
          await options.pause();
          break;
        case RunStatus.Stalled:
          return { kind: "defect", defect: { rule: RUNTIME_RULES.Stalled, site: null } };
        case RunStatus.Idle: {
          const next = program.exports[Export.NextDeadline] as (() => bigint) | undefined;
          if (!next) throw new Error("Idle without a deadline export");
          await wake.idle(clock, next(), options.stop);
          break;
        }
        default:
          return { kind: "error", message: `unknown run status ${status}` };
      }
    }
  } catch (error) {
    return endOf(error);
  } finally {
    if (memory) options.onMemory?.(memory.buffer.byteLength, programPeak?.());
  }
}
