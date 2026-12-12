const { test, expect, afterAll } = require("bun:test");
const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const runtime = require("./load.js");

const loader = JSON.stringify(path.join(__dirname, "load.js"));

function runChild(source) {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), "tero-runtime-"));
  const file = path.join(directory, "program.js");
  fs.writeFileSync(file, source);
  const result = spawnSync(process.execPath, [file], { encoding: "utf8", timeout: 20000 });
  fs.rmSync(directory, { recursive: true, force: true });
  return result;
}

const realEquals = runtime.equals;
runtime.equals = structuralEquals;
afterAll(() => {
  runtime.equals = realEquals;
});

function structuralEquals(left, right) {
  if (left === right) return true;
  if (typeof left !== "object" || left === null) return false;
  if (typeof right !== "object" || right === null) return false;
  const leftKeys = Object.keys(left);
  if (leftKeys.length !== Object.keys(right).length) return false;
  return leftKeys.every((key) => Object.hasOwn(right, key) && runtime.equals(left[key], right[key]));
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

test("a machine starts from its initial state", async () => {
  function* initial() { return 0; }
  function* transition(evidence, state) { return state; }
  const outcome = await withProgram(function* () {
    const machine = yield* runtime.machine(undefined, initial, transition);
    const current = yield* machine.current();
    yield* machine.$finally(true);
    return current;
  });
  expect(outcome.value).toBe(0);
});

test("sends run one at a time in arrival order", async () => {
  const log = [];
  function* initial() { return 0; }
  function* transition(evidence, state, event) {
    yield runtime.waitForTimer(5);
    log.push(state + "+" + event.amount);
    return state + event.amount;
  }
  const outcome = await withProgram(function* () {
    const machine = yield* runtime.machine(undefined, initial, transition);
    const fibers = [1, 2, 3].map((amount) => runtime.startFiber((function* () {
      yield* machine.send({ amount });
    })()));
    yield runtime.joinFibers(fibers);
    const current = yield* machine.current();
    yield* machine.$finally(true);
    return current;
  });
  expect(outcome.error).toBeNull();
  expect(outcome.value).toBe(6);
  expect(log).toEqual(["0+1", "1+2", "3+3"]);
});

test("then starts work that delivers its result as an event", async () => {
  const log = [];
  function* initial() { return "idle"; }
  function* transition(evidence, state, event) {
    if (event.kind === "start") {
      return runtime.then("loading", function* () {
        log.push("work");
        return { kind: "loaded" };
      });
    }
    if (event.kind === "loaded") return "done";
    return state;
  }
  const outcome = await withProgram(function* () {
    const machine = yield* runtime.machine(undefined, initial, transition);
    const started = yield* machine.send({ kind: "start" });
    log.push("started " + started);
    yield runtime.waitForTimer(20);
    const current = yield* machine.current();
    yield* machine.$finally(true);
    return current;
  });
  expect(outcome.error).toBeNull();
  expect(log).toEqual(["started loading", "work"]);
  expect(outcome.value).toBe("done");
});

test("a state change cancels stale work and drops its event", async () => {
  const log = [];
  function* initial() { return 0; }
  function* transition(evidence, state, event) {
    if (event.kind === "start") {
      return runtime.then(1, function* () {
        try {
          yield runtime.waitForTimer(20);
          log.push("work returned");
          return { kind: "done" };
        } finally {
          log.push("work finally");
        }
      });
    }
    if (event.kind === "done") return 2;
    if (event.kind === "reset") return 0;
    return state;
  }
  const outcome = await withProgram(function* () {
    const machine = yield* runtime.machine(undefined, initial, transition);
    yield* machine.send({ kind: "start" });
    yield runtime.waitForTimer(5);
    yield* machine.send({ kind: "reset" });
    yield runtime.waitForTimer(40);
    const current = yield* machine.current();
    yield* machine.$finally(true);
    return current;
  });
  expect(outcome.value).toBe(0);
  expect(log).toEqual(["work finally"]);
});

test("a transition that keeps its state cancels nothing", async () => {
  const log = [];
  function* initial() { return 0; }
  function* transition(evidence, state, event) {
    if (event.kind === "first") {
      return runtime.then(1, function* () {
        try {
          yield runtime.waitForTimer(50);
        } finally {
          log.push("first finally");
        }
      });
    }
    if (event.kind === "second") {
      return runtime.then(1, function* () {
        try {
          yield runtime.waitForTimer(100);
        } finally {
          log.push("second finally");
        }
      });
    }
    return state;
  }
  await withProgram(function* () {
    const machine = yield* runtime.machine(undefined, initial, transition);
    yield* machine.send({ kind: "first" });
    yield runtime.waitForTimer(2);
    yield* machine.send({ kind: "second" });
    yield runtime.waitForTimer(2);
    log.push("alive:" + (yield* machine.current()));
    yield* machine.$finally(true);
  });
  expect(log).toEqual(["alive:1", "first finally", "second finally"]);
});

test("a cancellation during a transition waits for the transition to end", async () => {
  const log = [];
  function* initial() { return "idle"; }
  function* transition(evidence, state, event) {
    if (event.kind === "slow") {
      log.push("transition start");
      yield runtime.waitForTimer(20);
      log.push("transition end");
      return "done";
    }
    return state;
  }
  const outcome = await withProgram(function* () {
    const machine = yield* runtime.machine(undefined, initial, transition);
    const sender = runtime.startFiber((function* () {
      try {
        yield* machine.send({ kind: "slow" });
        log.push("after send");
        yield runtime.waitForTimer(1000);
        log.push("sender woke");
      } finally {
        log.push("sender finally");
      }
    })());
    const canceller = runtime.startFiber((function* () {
      yield runtime.waitForTimer(5);
      runtime.cancelFiber(sender);
    })());
    yield runtime.joinFibers([sender, canceller]);
    yield* machine.$finally(true);
  });
  expect(outcome.error).toBeNull();
  expect(log).toEqual(["transition start", "transition end", "after send", "sender finally"]);
});

test("an abort that leaves then work panics with a clear message", () => {
  const source = [
    "const runtime = require(" + loader + ");",
    "runtime.run(function* () {",
    "  function* initial() { return 0; }",
    "  function* transition(evidence, state, event) {",
    '    if (event.kind === "start") {',
    '      return runtime.then(1, function* () { runtime.abort(runtime.marker(), "stopped"); });',
    "    }",
    "    return state;",
    "  }",
    "  const machine = yield* runtime.machine(undefined, initial, transition);",
    '  yield* machine.send({ kind: "start" });',
    "  yield runtime.waitForTimer(10);",
    "  yield* machine.$finally(true);",
    "}, true);",
  ].join("\n");
  const result = runChild(source);
  expect(result.status).toBe(1);
  expect(result.stderr).toBe("tero: panic: an abort left a machine's then work\n");
});

test("closing a machine cancels and waits for its work", async () => {
  const log = [];
  function* initial() { return 0; }
  function* transition(evidence, state, event) {
    if (event.kind === "start") {
      return runtime.then(1, function* () {
        try {
          yield runtime.waitForTimer(60000);
        } finally {
          yield runtime.waitForTimer(2);
          log.push("work finally");
        }
      });
    }
    return state;
  }
  await withProgram(function* () {
    const machine = yield* runtime.machine(undefined, initial, transition);
    yield* machine.send({ kind: "start" });
    yield runtime.waitForTimer(2);
    yield* machine.$finally(true);
    log.push("closed");
  });
  expect(log).toEqual(["work finally", "closed"]);
});
