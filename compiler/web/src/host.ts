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

export interface RunOptions {
  program: WebAssembly.Module;
  runtime: WebAssembly.Module | null;
  fuel: number;
  output: (stream: OutputStream, text: string) => void;
  shouldStop: () => boolean;
  pause: () => Promise<void>;
}

const PAGE = 65_536;
const INITIAL_PAGES = 64;
const MAXIMUM_PAGES = 65_536;

class DefectSignal extends Error {
  report: DefectReport;

  constructor(report: DefectReport) {
    super(`defect [${report.rule}]`);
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

function hostImports(memory: WebAssembly.Memory, link: LinkInfo, options: RunOptions) {
  const decoder = new TextDecoder();
  return {
    write(stream: number, address: number, len: number): void {
      if ((stream !== Stream.Stdout && stream !== Stream.Stderr) ||
          address < 0 || len < 0 || address + len > memory.buffer.byteLength) {
        throw new InternalSignal(InternalError.Corrupt);
      }
      const text = decoder.decode(new Uint8Array(memory.buffer, address, len));
      options.output(stream === Stream.Stderr ? "stderr" : "stdout", text);
    },
    defect(rule: number, site: number): void {
      if (link.rules[rule] === undefined || (site !== -1 && link.sites[site] === undefined)) {
        throw new InternalSignal(InternalError.Corrupt);
      }
      throw new DefectSignal({
        rule: link.rules[rule],
        site: link.sites[site] ?? null,
      });
    },
    internal_error(code: number): void {
      if (code === InternalError.ZoneRules) throw new Error("unsupported [prelude.time_zone.rules]: named zone data is unavailable");
      throw new InternalSignal(code);
    },
    steady_now(): bigint {
      return BigInt(Math.round(performance.now() * 1_000_000));
    },
    wall_now(): bigint {
      return BigInt(Math.round((performance.timeOrigin + performance.now()) * 1_000_000));
    },
    op_start(): void {
      throw new InternalSignal(InternalError.NotImplemented);
    },
    op_cancel(): void {
      throw new InternalSignal(InternalError.NotImplemented);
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
  if (error instanceof DefectSignal) {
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
  try {
    if (!Number.isInteger(options.fuel) || options.fuel < 1 || options.fuel > 2_147_483_647) {
      return { kind: "error", message: "fuel must be a positive signed 32-bit integer" };
    }
    const link = readLink(options.program);
    const memory = new WebAssembly.Memory({ initial: INITIAL_PAGES, maximum: MAXIMUM_PAGES });
    const table = new WebAssembly.Table({
      initial: options.runtime ? RUNTIME_TABLE_RESERVE : 0,
      element: "anyfunc",
    });
    const env = { [Name.Memory]: memory, [Name.Table]: table };
    const host = hostImports(memory, link, options);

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
    if (exports[Export.Init]() !== 0) {
      return { kind: "error", message: "the program refused to start" };
    }
    for (;;) {
      if (options.shouldStop()) {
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
          return { kind: "stalled" };
        case RunStatus.Idle:
          return { kind: "error", message: "waiting on the host is not implemented yet" };
        default:
          return { kind: "error", message: `unknown run status ${status}` };
      }
    }
  } catch (error) {
    return endOf(error);
  }
}
