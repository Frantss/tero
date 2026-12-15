import { describe, expect, test } from "bun:test";
import { createCompiler, runModule } from "../src/index.ts";
import { loadWasm } from "../src/load-wasm.ts";
import { requireWasmFeatures } from "../src/features.ts";
import { compileWith, encodeProject } from "../src/wire.ts";
import { OutputKind } from "../src/abi.ts";
import type { CompilerExports } from "../src/abi.ts";
import { fixture, pendingOperation, site } from "./fixtures.ts";
import { runProgram } from "../src/host.ts";

test("the package imports on a server without Worker or wasm loading", async () => {
  const path = new URL("../src/index.ts", import.meta.url).pathname;
  const process = Bun.spawn(["node", "--input-type=module", "-e",
    `globalThis.Worker = undefined; globalThis.fetch = () => { throw Error("server fetched wasm"); }; WebAssembly.compile = () => { throw Error("server compiled wasm"); }; await import(${JSON.stringify(path)}); console.log("SSR import safe");`,
  ], { stdout: "pipe", stderr: "pipe" });
  expect(await new Response(process.stdout).text()).toBe("SSR import safe\n");
  expect(await process.exited).toBe(0);
});

test("the browser feature probe includes the required wasm features", () => {
  expect(requireWasmFeatures).not.toThrow();
});

describe("compiler worker", () => {
  test("[lexical.name.letters] [lexical.token.list] returns rules and code-point/byte spans", async () => {
    const compiler = createCompiler();
    try {
      const results = await Promise.all([
        compiler.compile({ "project.tero": "é §" }),
        compiler.compile({ "project.tero": "§" }),
      ]);
      for (const result of results) {
        expect(result.ok).toBe(false);
        if (result.ok) throw new Error("expected diagnostics");
        const diagnostic = result.diagnostics[0];
        expect(diagnostic.rule).toBeString();
        expect(diagnostic.path).toBe("project.tero");
        expect(diagnostic.start?.line).toBe(1);
        expect(diagnostic.start?.column).toBeGreaterThanOrEqual(1);
        expect(diagnostic.end?.offset).toBeGreaterThan(diagnostic.start?.offset ?? -1);
        expect(diagnostic.message.length).toBeGreaterThan(0);
        expect(diagnostic.labels).toBeArray();
      }
      const first = results[0];
      expect(compiler.memoryBytes).toBeGreaterThan(0);
      if (first.ok) throw new Error("expected diagnostics");
      expect(first.diagnostics[0].rule).toBe("lexical.name.letters");
      expect(first.diagnostics[0].kind).toBe("rule");
      expect(first.diagnostics[1]).toMatchObject({
        rule: "lexical.token.list", kind: "rule",
        start: { line: 1, column: 3, offset: 3 }, end: { line: 1, column: 4, offset: 5 },
      });
    } finally {
      compiler.dispose();
    }
  });

  test("dispose rejects pending and future work", async () => {
    const compiler = createCompiler();
    const pending = compiler.compile({});
    const rejected = pending.then(() => "resolved", (error: Error) => error.message);
    compiler.dispose();
    expect(await rejected).toContain("disposed");
    await expect(compiler.compile({})).rejects.toThrow("disposed");
    compiler.dispose();
  });
});

test("the raw compiler has no imports and reports unreadable input", async () => {
  const module = await loadWasm(new URL("../dist/tero_compiler.wasm", import.meta.url));
  expect(WebAssembly.Module.imports(module)).toEqual([]);
  const instance = await WebAssembly.instantiate(module);
  const compiler = instance.exports as unknown as CompilerExports;
  const address = compiler.tero_alloc(2);
  let record = 0;
  try {
    new Uint8Array(compiler.memory.buffer, address, 2).set([1, 0]);
    record = compiler.tero_compile(address, 2);
    const view = new DataView(compiler.memory.buffer, record, 16);
    expect(view.getUint32(0, true)).toBe(OutputKind.BadInput);
  } finally {
    compiler.tero_free(address, 2);
    if (record) compiler.tero_output_free(record);
  }
  for (let iteration = 0; iteration < 30; iteration++) {
    expect(compileWith(compiler, { "project.tero": "§" }).ok).toBe(false);
  }
  expect([...encodeProject({})]).toEqual([0, 0, 0, 0]);
});

test("compiler results survive memory growth and free both ABI allocations", () => {
  const memory = new WebAssembly.Memory({ initial: 1 });
  let inputFreed = 0;
  let outputFreed = 0;
  let kind: number = OutputKind.Module;
  const bytes = new Uint8Array([0, 97, 115, 109]);
  const compiler: CompilerExports = {
    memory,
    tero_alloc: () => 32,
    tero_free: () => { inputFreed++; },
    tero_compile: () => {
      memory.grow(1);
      const view = new DataView(memory.buffer, 64, 16);
      view.setUint32(0, kind, true);
      view.setUint32(4, 80, true);
      view.setUint32(8, bytes.length, true);
      view.setUint32(12, bytes.length, true);
      new Uint8Array(memory.buffer, 80, bytes.length).set(bytes);
      return 64;
    },
    tero_output_free: () => {
      new Uint8Array(memory.buffer, 80, bytes.length).fill(255);
      outputFreed++;
    },
  };
  expect(compileWith(compiler, {})).toEqual({ ok: true, module: bytes });
  kind = 99;
  expect(() => compileWith(compiler, {})).toThrow("unknown compiler output kind");
  expect(inputFreed).toBe(2);
  expect(outputFreed).toBe(2);
});

describe("run workers and the shared runtime", () => {
  test("[host.entry.exit_code] writes stdout before exit", async () => {
    const output: [string, string][] = [];
    const bytes = fixture();
    const handle = runModule(bytes, (stream, text) => output.push([stream, text]));
    expect(handle.memoryBytes).toBeUndefined();
    expect(await handle.done).toEqual({ kind: "exit", code: 0 });
    expect(handle.memoryBytes).toBe(64 * 65536);
    expect(output).toEqual([["stdout", "Hello, Tero\n"]]);
    expect(bytes.byteLength).toBeGreaterThan(0);
    handle.stop();
    expect(await handle.done).toEqual({ kind: "exit", code: 0 });
  });

  test("[host.entry.signature] uncaught main failure is stderr and exit 1", async () => {
    const output: [string, string][] = [];
    const handle = runModule(fixture("failure"), (stream, text) => output.push([stream, text]));
    expect(await handle.done).toEqual({ kind: "exit", code: 1 });
    expect(output).toEqual([["stderr", "StartFailure.MissingConfig\n"]]);
  });

  test("[host.entry.exit_code] a defect includes its rule and source position", async () => {
    expect(await runModule(fixture("defect"), () => {}).done).toEqual({
      kind: "defect", defect: { rule: "host.entry.exit_code", site },
    });
  });

  test("[functions.recursion.stack] stack overflow has its rule and no site", async () => {
    expect(await runModule(fixture("overflow"), () => {}).done).toEqual({
      kind: "defect", defect: { rule: "functions.recursion.stack", site: null },
    });
  });

  test("[host.cancel.signal] hard stop ends infinite tail recursion after streamed output", async () => {
    let printed: () => void = () => {};
    const firstOutput = new Promise<void>((resolve) => { printed = resolve; });
    const handle = runModule(fixture("forever"), () => printed());
    await firstOutput;
    const before = performance.now();
    handle.stop();
    expect(await handle.done).toEqual({ kind: "stopped" });
    expect(performance.now() - before).toBeLessThan(500);
    handle.stop();
  });

  test("[host.cancel.signal] stopping before loading finishes is final", async () => {
    let writes = 0;
    const handle = runModule(fixture(), () => writes++);
    handle.stop();
    expect(await handle.done).toEqual({ kind: "stopped" });
    expect(writes).toBe(0);
  });

  test("bad bytes and ABI mismatches finish with errors, not defects", async () => {
    expect((await runModule(new Uint8Array([1]), () => {}).done).kind).toBe("error");
    expect((await runModule(fixture("exit", 999), () => {}).done).kind).toBe("error");
  });

  test("traps and runtime internal errors remain bugs", async () => {
    expect((await runModule(fixture("trap"), () => {}).done).kind).toBe("error");
    expect(await runModule(fixture("internal"), () => {}).done).toEqual({
      kind: "error", message: "internal error Corrupt",
    });
  });

  test("Idle wakes for an asynchronous reply on the parked task's stack", async () => {
    const runtime = await loadWasm(new URL("../dist/tero_rt.wasm", import.meta.url));
    const program = new WebAssembly.Module(pendingOperation());
    let output = "";
    const end = await runProgram({
      runtime, program, fuel: 1, stop: new AbortController().signal,
      pause: async () => { throw new Error("polled an idle task"); },
      output: (_, text) => { output += text; },
      operations: {
        async start(kind, ticket, args) {
          expect(kind).toBe(7);
          expect(ticket).toBeGreaterThan(0);
          expect(args.byteLength).toBe(4);
          return { bytes: new TextEncoder().encode("reply"), status: 0 };
        },
        cancel() { throw new Error("unexpected cancellation"); },
      },
    });
    expect(end).toEqual({ kind: "exit", code: 0 });
    expect(output).toBe("reply");
  });
  test("a stalled program is a defect and a malformed Idle without a deadline export is an error", async () => {
    expect(await runModule(fixture("stalled"), () => {}).done).toEqual({
      kind: "defect",
      defect: { rule: "host.run.stalled", site: null },
    });
    expect((await runModule(fixture("idle"), () => {}).done).kind).toBe("error");
  });

  test("fuel yields do not impose a step limit; soft stop runs between slices", async () => {
    const runtime = await loadWasm(new URL("../dist/tero_rt.wasm", import.meta.url));
    const stop = new AbortController();
    let slices = 0;
    expect(await runProgram({
      program: new WebAssembly.Module(fixture("yield")), runtime, fuel: 1,
      output: () => {}, stop: stop.signal,
      pause: async () => { if (++slices === 3) stop.abort(); },
    })).toEqual({ kind: "stopped" });
    expect(slices).toBe(3);
  });

  test("[host.cancel.signal] worker protocol accepts soft stop and sends one end", async () => {
    const worker = new Worker(new URL("../src/run-worker.ts", import.meta.url), { type: "module" });
    const messages: import("../src/protocol.ts").RunMessage[] = [];
    const ended = new Promise<import("../src/protocol.ts").RunEnd>((resolve, reject) => {
      worker.onmessage = (event) => {
        messages.push(event.data);
        if (event.data.type === "end") resolve(event.data.end);
      };
      worker.onerror = (event) => reject(new Error(event.message));
    });
    try {
      worker.postMessage({ type: "run", program: fixture("yield"), runtime: null, fuel: 1 });
      worker.postMessage({ type: "stop" });
      expect(await ended).toEqual({ kind: "stopped" });
      expect(messages.filter((message) => message.type === "end")).toHaveLength(1);
    } finally {
      worker.terminate();
    }
  });

  test("output callback errors settle the handle", async () => {
    expect(await runModule(fixture(), () => { throw new Error("output failed"); }).done).toEqual({
      kind: "error", message: "output failed",
    });
  });

  test("fuel must fit a positive i32", () => {
    for (const fuel of [0, -1, 0.5, NaN, Infinity, 2 ** 31]) {
      expect(() => runModule(fixture(), () => {}, fuel)).toThrow("fuel");
    }
  });
});
