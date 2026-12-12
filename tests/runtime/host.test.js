const { test, expect } = require("bun:test");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const runtime = require("./load.js");

function withProgram(program) {
  return new Promise((resolve) => {
    const outcome = { value: undefined, error: null };
    runtime.run(function* () {
      try {
        outcome.value = yield* program();
      } catch (error) {
        outcome.error = error;
      }
      resolve(outcome);
    }, true);
  });
}

test("terminal prints a line and an error line", () => {
  const handler = runtime.complete(runtime.handlers.terminal(undefined));
  const lines = [];
  const realLog = console.log;
  const realError = console.error;
  console.log = (line) => lines.push(["out", line]);
  console.error = (line) => lines.push(["err", line]);
  try {
    runtime.complete(handler.print("hello"));
    runtime.complete(handler.print_error("broken"));
  } finally {
    console.log = realLog;
    console.error = realError;
  }
  expect(lines).toEqual([["out", "hello"], ["err", "broken"]]);
});

test("native_clock gives the current time in milliseconds", () => {
  const handler = runtime.complete(runtime.handlers.native_clock(undefined));
  const before = Date.now();
  const now = runtime.complete(handler.now());
  expect(typeof now).toBe("number");
  expect(now).toBeGreaterThanOrEqual(before);
  expect(now).toBeLessThanOrEqual(Date.now());
});

test("native_clock sleeps for the requested duration", async () => {
  const handler = runtime.complete(runtime.handlers.native_clock(undefined));
  const started = Date.now();
  const outcome = await withProgram(function* () {
    yield* handler.sleep({ milliseconds: 5 });
  });
  expect(outcome.error).toBeNull();
  expect(Date.now() - started).toBeGreaterThanOrEqual(4);
});

test("native_fs writes and reads text", () => {
  const handler = runtime.complete(runtime.handlers.native_fs(undefined));
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), "tero-fs-"));
  const file = path.join(directory, "note.txt");
  try {
    expect(runtime.complete(handler.write_text(file, "hello"))).toEqual({ $tag: 0, value: undefined });
    expect(runtime.complete(handler.read_text(file))).toEqual({ $tag: 0, value: "hello" });
  } finally {
    fs.rmSync(directory, { recursive: true, force: true });
  }
});

test("native_fs reports a missing file as Missing", () => {
  const handler = runtime.complete(runtime.handlers.native_fs(undefined));
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), "tero-fs-"));
  const file = path.join(directory, "missing.txt");
  try {
    expect(runtime.complete(handler.read_text(file))).toEqual({
      $tag: 1,
      value: { $tag: 0, path: file },
    });
  } finally {
    fs.rmSync(directory, { recursive: true, force: true });
  }
});

test("native_fs reports other failures as Failed", () => {
  const handler = runtime.complete(runtime.handlers.native_fs(undefined));
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), "tero-fs-"));
  try {
    const result = runtime.complete(handler.read_text(directory));
    expect(result.$tag).toBe(1);
    expect(result.value.$tag).toBe(1);
    expect(result.value.path).toBe(directory);
    expect(typeof result.value.reason).toBe("string");
  } finally {
    fs.rmSync(directory, { recursive: true, force: true });
  }
});

test("native_http gets and posts text", async () => {
  if (typeof Bun === "undefined") return;
  const server = Bun.serve({
    port: 0,
    async fetch(request) {
      const body = await request.text();
      return new Response(request.method + ":" + body, { status: 201 });
    },
  });
  try {
    const handler = runtime.complete(runtime.handlers.native_http(undefined));
    const url = "http://127.0.0.1:" + server.port + "/invoices";
    const outcome = await withProgram(function* () {
      const get = yield* handler.get(url);
      const post = yield* handler.post(url, "payload");
      return [get, post];
    });
    expect(outcome.error).toBeNull();
    expect(outcome.value).toEqual([
      { status: 201, body: "GET:" },
      { status: 201, body: "POST:payload" },
    ]);
  } finally {
    server.stop(true);
  }
});

test("native_http reports a network failure with status 0", async () => {
  const handler = runtime.complete(runtime.handlers.native_http(undefined));
  const outcome = await withProgram(function* () {
    return yield* handler.get("http://127.0.0.1:1/unreachable");
  });
  expect(outcome.error).toBeNull();
  expect(outcome.value.status).toBe(0);
  expect(typeof outcome.value.body).toBe("string");
  expect(outcome.value.body.length).toBeGreaterThan(0);
});
