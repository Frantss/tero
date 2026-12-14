import { afterAll, describe, expect, test } from "bun:test";
import { createCompiler, runModule } from "../src/index.ts";
import type { CompileResult } from "../src/index.ts";
import { errors, expected, forever, programFiles, variant, withMain } from "./programs.ts";

const compiler = createCompiler();
afterAll(() => compiler.dispose());

async function compiled(files: Record<string, string>): Promise<Uint8Array> {
  const result: CompileResult = await compiler.compile(files);
  if (!result.ok) throw new Error(JSON.stringify(result.diagnostics));
  return result.module;
}

async function run(module: Uint8Array): Promise<{ stdout: string; stderr: string; end: unknown }> {
  let stdout = "";
  let stderr = "";
  const end = await runModule(module, (stream, text) => {
    if (stream === "stdout") stdout += text;
    else stderr += text;
  }).done;
  return { stdout, stderr, end };
}

describe("real Tero source through the browser path", () => {
  test("[host.entry.exit_code] programs/hello compiles from its files and prints its expected stdout", async () => {
    const started = performance.now();
    const module = await compiled(programFiles("hello"));
    console.log(`hello compiled in ${(performance.now() - started).toFixed(1)} ms to ${module.byteLength} bytes`);
    const { stdout, exit } = expected("hello");
    expect(await run(module)).toEqual({ stdout, stderr: "", end: { kind: "exit", code: exit } });
  });

  test("[lexical.interpolation.printable] an Int then a String interpolated print", async () => {
    expect(await run(await compiled(withMain(variant)))).toEqual({
      stdout: "42 items for Ada\n", stderr: "", end: { kind: "exit", code: 0 },
    });
  });

  for (const error of errors) {
    test(`[${error.rule}] the diagnostic has its rule, message, path, line and column`, async () => {
      const result = await compiler.compile(withMain(error.main));
      if (result.ok) throw new Error("expected diagnostics");
      expect(result.diagnostics).toHaveLength(1);
      const [diagnostic] = result.diagnostics;
      expect(diagnostic).toMatchObject({
        kind: "rule", rule: error.rule, path: "app/main.tero",
        start: { line: error.line, column: error.column },
      });
      expect(diagnostic.message.length).toBeGreaterThan(0);
    });
  }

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
});