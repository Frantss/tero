const { test, expect } = require("bun:test");
const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const runtime = require("./load.js");

const loader = JSON.stringify(path.join(__dirname, "load.js"));

function childSource(lines) {
  return ["const runtime = require(" + loader + ");"].concat(lines).join("\n");
}

function runChild(line) {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), "tero-runtime-"));
  const file = path.join(directory, "program.js");
  fs.writeFileSync(file, childSource(line.split("\n")));
  const result = spawnSync(process.execPath, [file], { encoding: "utf8", timeout: 20000 });
  fs.rmSync(directory, { recursive: true, force: true });
  return result;
}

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

test("a plain main runs once", () => {
  const seen = [];
  runtime.run(() => seen.push("main"), false);
  expect(seen).toEqual(["main"]);
});

test("a waiting main resumes after a host promise", async () => {
  const outcome = await withProgram(function* () {
    const value = yield runtime.waitFor(Promise.resolve(3));
    return value + 4;
  });
  expect(outcome.error).toBeNull();
  expect(outcome.value).toBe(7);
});

test("fibers run in the order they were queued", async () => {
  const order = [];
  await withProgram(function* () {
    const fibers = [1, 2, 3].map((number) => runtime.startFiber((function* () {
      order.push(number);
    })()));
    yield runtime.joinFibers(fibers);
  });
  expect(order).toEqual([1, 2, 3]);
});

test("joinFibers waits until every fiber is done", async () => {
  const order = [];
  await withProgram(function* () {
    const slow = runtime.startFiber((function* () {
      yield runtime.waitForTimer(5);
      order.push("slow");
    })());
    const fast = runtime.startFiber((function* () {
      order.push("fast");
    })());
    yield runtime.joinFibers([slow, fast]);
    order.push("joined");
  });
  expect(order).toEqual(["fast", "slow", "joined"]);
});

test("a finished fiber reports its value", async () => {
  await withProgram(function* () {
    const fiber = runtime.startFiber((function* () { return 11; })());
    yield runtime.joinFibers([fiber]);
    expect(fiber.value).toBe(11);
    expect(fiber.failed).toBe(false);
    expect(fiber.done).toBe(true);
  });
});

test("cancelling a waiting fiber runs its finally blocks inside out", async () => {
  const order = [];
  await withProgram(function* () {
    const fiber = runtime.startFiber((function* () {
      try {
        try {
          yield runtime.waitForTimer(60000);
        } finally {
          order.push("inner");
        }
      } finally {
        order.push("outer");
      }
    })());
    yield runtime.waitFor(Promise.resolve());
    runtime.cancelFiber(fiber);
    yield runtime.joinFibers([fiber]);
  });
  expect(order).toEqual(["inner", "outer"]);
});

test("a finally that waits keeps the cancelling fiber alive until it ends", async () => {
  const order = [];
  await withProgram(function* () {
    const fiber = runtime.startFiber((function* () {
      try {
        yield runtime.waitForTimer(60000);
      } finally {
        yield runtime.waitForTimer(5);
        order.push("finally");
      }
    })());
    yield runtime.waitFor(Promise.resolve());
    runtime.cancelFiber(fiber);
    yield runtime.joinFibers([fiber]);
    order.push("joined");
  });
  expect(order).toEqual(["finally", "joined"]);
});

test("cancelling a ready fiber skips its body", async () => {
  const order = [];
  await withProgram(function* () {
    const fiber = runtime.startFiber((function* () { order.push("body"); })());
    runtime.cancelFiber(fiber);
    yield runtime.joinFibers([fiber]);
    order.push("joined");
  });
  expect(order).toEqual(["joined"]);
});

test("an abort runs finally blocks inside out", async () => {
  const order = [];
  const marker = runtime.marker();
  const outcome = await withProgram(function* () {
    try {
      try {
        runtime.abort(marker, "stop");
      } finally {
        order.push("inner");
      }
    } finally {
      order.push("outer");
    }
  });
  expect(order).toEqual(["inner", "outer"]);
  expect(runtime.caught(outcome.error, marker)).toBe("stop");
});

test("a fiber that throws reports the error to its listener", async () => {
  await withProgram(function* () {
    const fiber = runtime.startFiber((function* () { throw new Error("broken"); })());
    fiber.handlesError = true;
    yield runtime.joinFibers([fiber]);
    expect(fiber.failed).toBe(true);
    expect(fiber.error.message).toBe("broken");
  });
});

test("a program whose main returns ends with exit code 0", () => {
  const result = runChild("runtime.run(function* () { yield runtime.waitForTimer(1); }, true);");
  expect(result.status).toBe(0);
  expect(result.stderr).toBe("");
});

test("a panic writes to stderr and exits with code 1", () => {
  const result = runChild('runtime.run(function* () { throw new Error("boom"); }, true);');
  expect(result.status).toBe(1);
  expect(result.stderr).toBe("tero: panic: boom\n");
});

test("a panic in a plain main exits with code 1", () => {
  const result = runChild('runtime.run(() => { throw new Error("plain"); }, false);');
  expect(result.status).toBe(1);
  expect(result.stderr).toBe("tero: panic: plain\n");
});

test("a cancelled timer does not keep the process alive", () => {
  const result = runChild([
    "runtime.run(function* () {",
    "  const fiber = runtime.startFiber((function* () { yield runtime.waitForTimer(60000); })());",
    "  yield runtime.waitFor(Promise.resolve());",
    "  runtime.cancelFiber(fiber);",
    "  yield runtime.joinFibers([fiber]);",
    "}, true);",
  ].join("\n"));
  expect(result.status).toBe(0);
});

test("startFiber returns a fiber that has not run yet", () => {
  let ran = false;
  const fiber = runtime.startFiber((function* () { ran = true; })());
  expect(fiber).toBeInstanceOf(runtime.Fiber);
  expect(fiber.done).toBe(false);
  expect(ran).toBe(false);
});

test("every fiber gets a higher id than the one before", () => {
  const before = runtime.fiberSequence();
  runtime.startFiber((function* () { return 1; })());
  runtime.startFiber((function* () { return 2; })());
  expect(runtime.fiberSequence()).toBe(before + 2);
});

test("complete leaves fibers started before it to the scheduler", () => {
  const seen = [];
  runtime.startFiber((function* () { seen.push("earlier"); })());
  const callable = function* () {
    const value = yield new runtime.Wait((resolve) => resolve(2));
    return value + 1;
  };
  expect(runtime.complete(callable())).toBe(3);
  expect(seen).toEqual([]);
});

test("complete works while many fibers are live", () => {
  const fibers = [];
  for (let index = 0; index < 5000; index += 1) {
    fibers.push(runtime.startFiber((function* () { return index; })()));
  }
  const callable = function* () {
    const value = yield new runtime.Wait((resolve) => resolve(4));
    return value + 1;
  };
  expect(runtime.complete(callable())).toBe(5);
});
