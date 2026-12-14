import { readFileSync } from "node:fs";
import {
  Export,
  FIRST_STATIC_ADDRESS,
  LINK_SECTION,
  ModuleName,
  Name,
  RUNTIME_TABLE_RESERVE,
  RunStatus,
} from "../../../../web/src/abi.ts";

const [programPath, runtimePath, maximumPagesText] = process.argv.slice(2);
const maximumPages = Number(maximumPagesText);
const PAGE = 65_536;

class Stop extends Error {
  end: unknown;
  constructor(end: unknown) {
    super("stop");
    this.end = end;
  }
}

const program = new WebAssembly.Module(readFileSync(programPath));
const runtime = new WebAssembly.Module(readFileSync(runtimePath));
const link = JSON.parse(
  new TextDecoder().decode(WebAssembly.Module.customSections(program, LINK_SECTION)[0]),
);

const memory = new WebAssembly.Memory({ initial: 32, maximum: maximumPages });
const table = new WebAssembly.Table({ initial: RUNTIME_TABLE_RESERVE, element: "anyfunc" });
const decoder = new TextDecoder();
let now = 0n;
const host = {
  wall_now: () => now,
  steady_now: () => now,
  op_cancel: () => {},
  write(_stream: number, address: number, len: number) {
    const text = decoder.decode(new Uint8Array(memory.buffer, address, len));
    console.log(JSON.stringify({ event: "output", stream: "stdout", text }));
  },
  undecided(rule: number, site: number) {
    throw new Stop({ kind: "undecided", undecided: { rule: link.rules[rule], site: link.sites[site] ?? null } });
  },
  defect(rule: number, site: number) {
    throw new Stop({
      kind: "defect",
      defect: { rule: link.rules[rule], site: link.sites[site] ?? null },
    });
  },
  internal_error(code: number) {
    throw new Stop({ kind: "error", message: `internal error ${code}` });
  },
};

const env = { [Name.Memory]: memory, [Name.Table]: table };
try {
  const runtimeInstance = await WebAssembly.instantiate(runtime, {
    [ModuleName.Memory]: env,
    [ModuleName.Host]: host,
  });
  const heapBase = Number((runtimeInstance.exports[Name.RuntimeHeapBase] as WebAssembly.Global).value);
  const staticBase = Math.ceil(Math.max(heapBase, FIRST_STATIC_ADDRESS) / 16) * 16;
  const missing = staticBase + link.static_size - memory.buffer.byteLength;
  if (missing > 0) memory.grow(Math.ceil(missing / PAGE));
  const tableBase = table.length;
  table.grow(link.table_size);
  const instance = await WebAssembly.instantiate(program, {
    [ModuleName.Memory]: env,
    [ModuleName.Link]: {
      [Name.StaticBase]: new WebAssembly.Global({ value: "i32", mutable: false }, staticBase),
      [Name.TableBase]: new WebAssembly.Global({ value: "i32", mutable: false }, tableBase),
    },
    [ModuleName.Host]: host,
    [ModuleName.Runtime]: runtimeInstance.exports,
  });
  const exports = instance.exports as Record<string, (...args: number[]) => number>;
  if (exports[Export.Init]() !== 0) throw new Stop({ kind: "error", message: "init refused" });
  const timers = runtimeInstance.exports.debug_timer_count as () => number;
  let steadyBytes = 0;
  let peakTimers = 0;
  for (;;) {
    const status = exports[Export.Run](100_000);
    if (status === RunStatus.Idle) {
      const next = (instance.exports[Export.NextDeadline] as () => bigint)();
      if (next !== now + 1n || timers() !== 2) throw new Error("unexpected wait or stale timer");
      now = next;
      peakTimers = Math.max(peakTimers, timers());
      if (now === 10n) steadyBytes = memory.buffer.byteLength;
      if (steadyBytes && memory.buffer.byteLength !== steadyBytes) throw new Error("memory grew after warmup");
      continue;
    }
    if (status === RunStatus.Done) {
      if (now) console.log(JSON.stringify({ cycles: Number(now), peakTimers, remaining: timers() }));
      console.log(JSON.stringify({ event: "exit", code: exports[Export.ExitCode]() }));
      break;
    }
    if (status !== RunStatus.Yield) throw new Stop({ kind: "error", message: `status ${status}` });
  }
} catch (error) {
  if (error instanceof Stop) {
    const end = error.end as { kind: string };
    console.log(JSON.stringify({ event: end.kind, end }));
  } else {
    throw error;
  }
}
