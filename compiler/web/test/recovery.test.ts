import { describe, expect, test } from "bun:test";
import { createCompiler } from "../src/index.ts";
import type { CompilerWorker } from "../src/index.ts";
import type { CompileReply, CompileRequest } from "../src/protocol.ts";
import { internalFailure } from "../src/failure.ts";

class FakeWorker implements CompilerWorker {
  onmessage: ((event: { data: CompileReply }) => void) | null = null;
  onerror: ((event: { message?: string; preventDefault(): void }) => void) | null = null;
  onmessageerror: (() => void) | null = null;
  received: CompileRequest[] = [];
  terminated = false;

  postMessage(message: CompileRequest): void {
    this.received.push(message);
  }

  terminate(): void {
    this.terminated = true;
  }

  answer(reply: Omit<CompileReply, "type">): void {
    this.onmessage?.({ data: { type: "compiled", ...reply } });
  }
}

function fakes(timeoutMs?: number) {
  const workers: FakeWorker[] = [];
  const compiler = createCompiler({
    timeoutMs,
    spawn: () => {
      const worker = new FakeWorker();
      workers.push(worker);
      return worker;
    },
  });
  return { workers, compiler };
}

const OK = { ok: true, module: new Uint8Array([0, 97, 115, 109]) } as const;

describe("compile worker recovery", () => {
  test("a worker that answers normally is reused", async () => {
    const { workers, compiler } = fakes();
    const first = compiler.compile({});
    workers[0].answer({ id: 0, result: OK });
    expect(await first).toEqual(OK);
    const second = compiler.compile({});
    workers[0].answer({ id: 1, result: OK });
    expect(await second).toEqual(OK);
    expect(workers).toHaveLength(1);
    expect(workers[0].terminated).toBe(false);
    compiler.dispose();
  });

  test("a trap or panic ends the worker and the next compile starts a fresh one", async () => {
    const { workers, compiler } = fakes();
    const trapped = compiler.compile({ "project.tero": "bad" });
    const queued = compiler.compile({ "project.tero": "good" });
    expect(workers[0].received).toHaveLength(1);
    workers[0].answer({ id: 0, result: internalFailure("unreachable"), discard: true });
    const result = await trapped;
    expect(result.ok).toBe(false);
    if (result.ok) throw new Error("expected a failure");
    expect(result.diagnostics[0].kind).toBe("internal");
    expect(workers[0].terminated).toBe(true);
    expect(workers).toHaveLength(2);
    expect(workers[1].received).toEqual([{ type: "compile", id: 1, files: { "project.tero": "good" } }]);
    workers[1].answer({ id: 1, result: OK });
    expect(await queued).toEqual(OK);
    compiler.dispose();
  });

  test("a message from a retired worker is ignored", async () => {
    const { workers, compiler } = fakes();
    const first = compiler.compile({});
    workers[0].answer({ id: 0, result: internalFailure("unreachable"), discard: true });
    await first;
    const second = compiler.compile({});
    workers[0].answer({ id: 1, result: OK });
    workers[1].answer({ id: 1, result: internalFailure("from the fresh worker") });
    const result = await second;
    expect(result.ok).toBe(false);
    compiler.dispose();
  });

  test("a compile that does not answer in time is ended and reported, and later compiles run", async () => {
    const { workers, compiler } = fakes(20);
    const hung = await compiler.compile({ "project.tero": "loop" });
    expect(hung.ok).toBe(false);
    if (hung.ok) throw new Error("expected a failure");
    expect(hung.diagnostics[0].kind).toBe("internal");
    expect(hung.diagnostics[0].message).toContain("did not answer within 20 ms");
    expect(workers[0].terminated).toBe(true);
    const later = compiler.compile({ "project.tero": "good" });
    expect(workers).toHaveLength(2);
    workers[1].answer({ id: 1, result: OK });
    expect(await later).toEqual(OK);
    compiler.dispose();
  });

  test("a worker that fails to start rejects that compile only", async () => {
    const { workers, compiler } = fakes();
    const failed = compiler.compile({});
    workers[0].onerror?.({ message: "load failed", preventDefault() {} });
    await expect(failed).rejects.toThrow("load failed");
    expect(workers[0].terminated).toBe(true);
    const later = compiler.compile({});
    expect(workers).toHaveLength(2);
    workers[1].answer({ id: 1, result: OK });
    expect(await later).toEqual(OK);
    compiler.dispose();
  });

  test("dispose rejects the running and the queued compiles and ends the worker", async () => {
    const { workers, compiler } = fakes();
    const running = compiler.compile({});
    const queued = compiler.compile({});
    compiler.dispose();
    await expect(running).rejects.toThrow("disposed");
    await expect(queued).rejects.toThrow("disposed");
    await expect(compiler.compile({})).rejects.toThrow("disposed");
    expect(workers[0].terminated).toBe(true);
  });
});
