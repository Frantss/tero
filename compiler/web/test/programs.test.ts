import { recoveryTimeout, unresponsiveFirstWorker } from "./timeout.ts";
import { clockFixture } from "./fixtures.ts";
import { runProgram } from "../src/host.ts";
import { afterAll, describe, expect, test } from "bun:test";
import { createCompiler, runModule } from "../src/index.ts";
import type { CompileResult, RunEnd } from "../src/index.ts";
import {
  deep, errors, expectedRun, forever, hoard, largeSource, manyArms, programFiles, programNames, variant, withMain,
} from "./programs.ts";

const compiler = createCompiler();
afterAll(() => compiler.dispose());

async function compiled(files: Record<string, string>): Promise<Uint8Array> {
  const result: CompileResult = await compiler.compile(files);
  if (!result.ok) throw new Error(JSON.stringify(result.diagnostics));
  return result.module;
}

async function run(module: Uint8Array): Promise<{ stdout: string; stderr: string; end: RunEnd }> {
  let stdout = "";
  let stderr = "";
  const end = await runModule(module, (stream, text) => {
    if (stream === "stdout") stdout += text;
    else stderr += text;
  }).done;
  return { stdout, stderr, end };
}

describe("every program under compiler/programs through the browser path", () => {
  for (const name of programNames()) {
    test(`[host.entry.exit_code] ${name} prints and ends as its expected files say`, async () => {
      const started = performance.now();
      const module = await compiled(programFiles(name));
      console.log(`${name} compiled in ${(performance.now() - started).toFixed(1)} ms to ${module.byteLength} bytes`);
      expect(await run(module)).toEqual(expectedRun(name));
    }, 60_000);
  }
});

describe("real Tero source through the browser path", () => {
  test("[memory.alloc.model] program peaks differ within the same linear memory capacity", async () => {
    const hello = runModule(await compiled(programFiles("hello")), () => {});
    expect(await hello.done).toEqual({ kind: "exit", code: 0 });
    const failures = runModule(await compiled(programFiles("tour_failures")), () => {});
    expect(await failures.done).toEqual({ kind: "exit", code: 0 });
    expect(hello.memoryBytes).toBe(failures.memoryBytes);
    expect(hello.peakProgramBytes).toBeGreaterThan(0);
    expect(failures.peakProgramBytes).toBeGreaterThan(hello.peakProgramBytes!);
    expect(failures.peakProgramBytes).toBeLessThan(failures.memoryBytes!);
  });

  test("[lexical.interpolation.printable] an Int then a String interpolated print", async () => {
    expect(await run(await compiled(withMain(variant)))).toEqual({
      stdout: "42 items for Ada\n", stderr: "", end: { kind: "exit", code: 0 },
    });
  });

  for (const error of errors) {
    test(`[${error.rule}] a ${error.phase} error is one diagnostic with its rule, message, path, line and column`, async () => {
      const result = await compiler.compile(withMain(error.main));
      if (result.ok) throw new Error("expected diagnostics");
      expect(result.diagnostics).toHaveLength(1);
      const [diagnostic] = result.diagnostics;
      expect(diagnostic).toMatchObject({
        kind: error.kind, rule: error.rule, path: "app/main.tero",
        start: { line: error.line, column: error.column },
      });
      expect(diagnostic.message.length).toBeGreaterThan(0);
    });
  }
});

describe("hostile programs end cleanly", () => {
  test("[functions.tail.guaranteed] [host.cancel.signal] Stop ends a program from source that never returns", async () => {
    const module = await compiled(withMain(forever));
    let printed: () => void = () => {};
    const output = new Promise<void>((resolve) => { printed = resolve; });
    const handle = runModule(module, () => printed());
    await output;
    const settled = await Promise.race([
      handle.done.then(() => "ended"),
      new Promise((resolve) => setTimeout(() => resolve("running"), 300)),
    ]);
    expect(settled).toBe("running");
    const before = performance.now();
    handle.stop();
    expect(await handle.done).toEqual({ kind: "stopped" });
    expect(performance.now() - before).toBeLessThan(500);
  });

  test("[functions.recursion.stack] endless non-tail recursion ends in the stack defect", async () => {
    expect(await run(await compiled(withMain(deep)))).toEqual({
      stdout: "diving\n", stderr: "",
      end: { kind: "defect", defect: { rule: "functions.recursion.stack", site: null } },
    });
  }, 60_000);

  test("[memory.defect.memory] allocation up to the memory maximum ends in the memory defect", async () => {
    const result = await run(await compiled(withMain(hoard)));
    expect(result.stdout).toBe("hoarding\n");
    expect(result.end).toMatchObject({ kind: "defect", defect: { rule: "memory.defect.memory", site: { path: "app/main.tero" } } });
  }, 120_000);

  test("a 2 MB source file compiles and runs", async () => {
    const main = largeSource(2 * 1024 * 1024);
    expect(main.length).toBeGreaterThanOrEqual(2 * 1024 * 1024);
    const started = performance.now();
    const module = await compiled(withMain(main));
    console.log(`a ${(main.length / 1048576).toFixed(1)} MB source compiled in ${(performance.now() - started).toFixed(0)} ms`);
    expect(await run(module)).toEqual({ stdout: "11\n", stderr: "", end: { kind: "exit", code: 0 } });
  }, 60_000);

  test("a compile that runs past its time limit is a diagnostic, and a fresh worker compiles next", async () => {
    const impatient = unresponsiveFirstWorker();
    try {
      const slow = await impatient.compile(withMain(largeSource(2 * 1024 * 1024)));
      expect(slow.ok).toBe(false);
      if (slow.ok) throw new Error("expected a diagnostic");
      expect(slow.diagnostics).toHaveLength(1);
      expect(slow.diagnostics[0]).toMatchObject({ kind: "internal" });
      expect(slow.diagnostics[0].message).toContain(`did not answer within ${recoveryTimeout} ms`);
      const next = await impatient.compile(programFiles("hello"));
      expect(next.ok).toBe(true);
    } finally {
      impatient.dispose();
    }
  }, 60_000);

  test("a match with thousands of arms gives a module or a diagnostic, never a dead worker", async () => {
    const result = await compiler.compile(withMain(manyArms(3000)));
    console.log(`3000 arms: ${result.ok ? "module" : JSON.stringify(result.diagnostics[0]).slice(0, 300)}`);
    const next = await compiler.compile(programFiles("hello"));
    expect(next.ok).toBe(true);
  }, 120_000);
});
test("[host.test.fake_clock_form] settle on steady deadlines despite early wakes and wall changes", async () => {
  const bytes = clockFixture("fake");
  const runtime = new WebAssembly.Module(await Bun.file(new URL("../dist/tero_rt.wasm", import.meta.url)).arrayBuffer());
  let steady = 3n;
  let wall = 100n;
  const deadlines: bigint[] = [];
  let output = "";
  const end = await runProgram({
    program: new WebAssembly.Module(bytes as Uint8Array<ArrayBuffer>), runtime, fuel: 1,
    output: (_, text) => { output += text; },
    stop: new AbortController().signal, pause: async () => {},
    clock: {
      steadyNow: () => steady,
      wallNow: () => wall,
      waitUntil: async (deadline) => {
        deadlines.push(deadline);
        expect(deadlines.length).toBeLessThanOrEqual(3);
        steady = deadlines.length === 1 ? deadline - 1n : deadline;
        wall = deadlines.length === 3 ? -1n : 0n;
      },
    },
  });
  expect(end).toEqual({ kind: "exit", code: 0 });
  expect(deadlines).toEqual([12n, 12n, 2012n]);
  expect(output).toBe("1970-01-01T00:00:00.0000001Z 1970-01-01 01:30:00 1970-01-01T01:30:00 1970-01-01T01:30:00+01:30[+01:30]\n1969-12-31T23:59:59.999999999Z\n");
});
test("[host.clock.wait] abort interrupts an idle host even when the clock never settles", async () => {
  const runtime = new WebAssembly.Module(await Bun.file(new URL("../dist/tero_rt.wasm", import.meta.url)).arrayBuffer());
  const stop = new AbortController();
  let cancelled = false;
  const end = await runProgram({
    program: new WebAssembly.Module(clockFixture("fake") as Uint8Array<ArrayBuffer>),
    runtime, fuel: 100, stop: stop.signal, output: () => {}, pause: async () => {},
    clock: {
      steadyNow: () => 0n,
      wallNow: () => 0n,
      waitUntil: async (_, signal) => {
        signal.addEventListener("abort", () => { cancelled = true; });
        stop.abort();
        await new Promise<void>(() => {});
      },
    },
  });
  expect(end).toEqual({ kind: "stopped" });
  expect(cancelled).toBe(true);
});
