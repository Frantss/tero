const { test, expect } = require("bun:test");
const runtime = require("./load.js");

test("then wraps a state and an action", () => {
  const action = () => undefined;
  const result = runtime.then(7, action);
  expect(result).toBeInstanceOf(runtime.Then);
  expect(result.state).toBe(7);
  expect(result.action).toBe(action);
});

test("library variants use their declared tags", () => {
  expect(runtime.some(1)).toEqual({ $tag: 0, value: 1 });
  expect(runtime.none).toEqual({ $tag: 1 });
  expect(runtime.ok("value")).toEqual({ $tag: 0, value: "value" });
  expect(runtime.err("bad")).toEqual({ $tag: 1, value: "bad" });
});

test("isWaiting tells plain functions from generator functions", () => {
  expect(runtime.isWaiting(function* () {})).toBe(true);
  expect(runtime.isWaiting(() => undefined)).toBe(false);
});

test("marker returns a fresh object every time", () => {
  expect(runtime.marker()).not.toBe(runtime.marker());
});

test("abort throws an Abort carrying its marker and value", () => {
  const marker = runtime.marker();
  let thrown;
  try {
    runtime.abort(marker, "payload");
  } catch (error) {
    thrown = error;
  }
  expect(thrown).toBeInstanceOf(runtime.Abort);
  expect(thrown.marker).toBe(marker);
  expect(thrown.value).toBe("payload");
});

test("caught returns the value of its own abort and rethrows anything else", () => {
  const marker = runtime.marker();
  let aborted;
  try {
    runtime.abort(marker, 42);
  } catch (error) {
    aborted = error;
  }
  expect(runtime.caught(aborted, marker)).toBe(42);
  expect(() => runtime.caught(aborted, runtime.marker())).toThrow();
  expect(() => runtime.caught(new Error("other"), marker)).toThrow("other");
});

test("extend adds a handler and keeps the outer evidence", () => {
  const outer = { "Log#1": { id: "log" } };
  const handler = { id: "fail" };
  const inner = runtime.extend(outer, "Fail<E#2>", handler);
  expect(inner["Log#1"]).toBe(outer["Log#1"]);
  expect(inner["Fail<E#2>"]).toBe(handler);
  expect(outer["Fail<E#2>"]).toBeUndefined();
});

test("close runs $finally with the completed flag", () => {
  const seen = [];
  const handler = { *$finally(completed) { seen.push(completed); } };
  expect(runtime.complete(runtime.close(handler, true))).toBeUndefined();
  expect(runtime.complete(runtime.close(handler, false))).toBeUndefined();
  expect(seen).toEqual([true, false]);
});

test("close skips a handler without $finally", () => {
  expect(runtime.complete(runtime.close({}, true))).toBeUndefined();
});

test("invoke passes the evidence to a waiting callable", () => {
  const callable = function* (evidence, value) { return evidence.base + value; };
  expect(runtime.complete(runtime.invoke(callable, { base: 10 }, 5))).toBe(15);
});

test("invoke calls a plain callable without evidence", () => {
  expect(runtime.complete(runtime.invoke((value) => value * 2, { base: 10 }, 5))).toBe(10);
});

test("callPlain calls a plain callable and completes a waiting one", () => {
  expect(runtime.callPlain((value) => value + 1, 1)).toBe(2);
  expect(runtime.callPlain(function* (evidence, value) { return value * 2; }, 4)).toBe(8);
});

test("complete returns the value of a call that does not wait", () => {
  const callable = function* () { return "done"; };
  expect(runtime.complete(callable())).toBe("done");
});

test("complete drives a wait that resolves at once", () => {
  const callable = function* () {
    const value = yield new runtime.Wait((resolve) => resolve(9));
    return value + 1;
  };
  expect(runtime.complete(callable())).toBe(10);
});

test("complete drives several waits that resolve at once", () => {
  const callable = function* () {
    const first = yield new runtime.Wait((resolve) => resolve(1));
    const second = yield new runtime.Wait((resolve) => resolve(first + 1));
    return second + 1;
  };
  expect(runtime.complete(callable())).toBe(3);
});

test("complete drives fibers that the call starts", () => {
  const results = [];
  const callable = function* () {
    const fibers = [1, 2, 3].map((number) => runtime.startFiber((function* () {
      results.push(number);
    })()));
    yield runtime.joinFibers(fibers);
    return results;
  };
  expect(runtime.complete(callable())).toEqual([1, 2, 3]);
});

test("complete panics when the wait needs the host", () => {
  const realPanic = runtime.panic;
  const messages = [];
  runtime.panic = (message) => {
    messages.push(message);
    throw new Error(message);
  };
  try {
    const callable = function* () {
      yield runtime.waitFor(Promise.resolve(1));
    };
    expect(() => runtime.complete(callable())).toThrow("plain code tried to wait for the host");
  } finally {
    runtime.panic = realPanic;
  }
  expect(messages).toEqual(["plain code tried to wait for the host"]);
});
