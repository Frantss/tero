const { test, expect } = require("bun:test");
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

function nativeTasks() {
  return runtime.complete(runtime.handlers.native_tasks(undefined));
}

function seededTasks(seed) {
  return runtime.complete(runtime.handlers.seeded_tasks(undefined, seed));
}

function action(result) {
  return function* () { return result; };
}

function failing(error) {
  return function* (evidence) { return yield* evidence["Fail<E#1>"].fail(error); };
}

function escapeOn(marker, value) {
  return function* () { runtime.abort(marker, value); };
}

function catchFailure() {
  const marker = runtime.marker();
  const seen = [];
  return {
    marker,
    seen,
    handler: {
      *fail(error) {
        seen.push(error);
        runtime.abort(marker, error);
      },
    },
  };
}

function catchArrayFailure() {
  const marker = runtime.marker();
  const seen = [];
  return {
    marker,
    seen,
    handler: {
      *fail(errors) {
        seen.push(errors);
        runtime.abort(marker, errors);
      },
    },
  };
}

test("native_tasks and seeded_tasks are generator factories", () => {
  expect(runtime.isWaiting(runtime.handlers.native_tasks)).toBe(true);
  expect(runtime.isWaiting(runtime.handlers.seeded_tasks)).toBe(true);
  const handler = nativeTasks();
  expect(runtime.isWaiting(handler.all)).toBe(true);
  expect(runtime.isWaiting(handler.first)).toBe(true);
  expect(runtime.isWaiting(handler.within)).toBe(true);
});

test("all returns every result in action order", async () => {
  const tasks = nativeTasks();
  const outcome = await withProgram(function* () {
    return yield* tasks.all({ Task: tasks }, "E#1", [action(1), action(2), action(3)]);
  });
  expect(outcome.error).toBeNull();
  expect(outcome.value).toEqual([1, 2, 3]);
});

test("all with no actions returns an empty array", async () => {
  const tasks = nativeTasks();
  const outcome = await withProgram(function* () {
    return yield* tasks.all({ Task: tasks }, "E#1", []);
  });
  expect(outcome.value).toEqual([]);
});

test("all cancels the other actions when one fails", async () => {
  const tasks = nativeTasks();
  const failure = catchFailure();
  const order = [];
  const slow = function* () {
    try {
      yield runtime.waitForTimer(60000);
    } finally {
      order.push("slow finally");
    }
  };
  const outcome = await withProgram(function* () {
    return yield* tasks.all(
      { Task: tasks, "Fail<E#1>": failure.handler },
      "E#1",
      [slow, failing("first")],
    );
  });
  expect(failure.seen).toEqual(["first"]);
  expect(runtime.caught(outcome.error, failure.marker)).toBe("first");
  expect(order).toEqual(["slow finally"]);
});

test("all reports the first failure in completion order", async () => {
  const tasks = nativeTasks();
  const failure = catchFailure();
  const late = function* (evidence) {
    yield runtime.waitForTimer(5);
    return yield* evidence["Fail<E#1>"].fail("late");
  };
  const outcome = await withProgram(function* () {
    return yield* tasks.all(
      { Task: tasks, "Fail<E#1>": failure.handler },
      "E#1",
      [late, failing("early")],
    );
  });
  expect(runtime.caught(outcome.error, failure.marker)).toBe("early");
});

test("all rethrows an abort aimed at an outer handler", async () => {
  const tasks = nativeTasks();
  const outer = runtime.marker();
  const outcome = await withProgram(function* () {
    return yield* tasks.all({ Task: tasks }, "E#1", [action(1), escapeOn(outer, "outer")]);
  });
  expect(runtime.caught(outcome.error, outer)).toBe("outer");
});

test("first returns the first success and cancels the rest", async () => {
  const tasks = nativeTasks();
  const order = [];
  const slow = function* () {
    try {
      yield runtime.waitForTimer(60000);
    } finally {
      order.push("slow finally");
    }
  };
  const outcome = await withProgram(function* () {
    return yield* tasks.first({ Task: tasks }, "E#1", [slow, action(5)]);
  });
  expect(outcome.value).toBe(5);
  expect(order).toEqual(["slow finally"]);
});

test("first fails with every error in action order when all fail", async () => {
  const tasks = nativeTasks();
  const failure = catchArrayFailure();
  const outcome = await withProgram(function* () {
    return yield* tasks.first(
      { Task: tasks, "Fail<Array<E#1>>": failure.handler },
      "E#1",
      [failing("a"), failing("b"), failing("c")],
    );
  });
  expect(failure.seen).toEqual([["a", "b", "c"]]);
  expect(runtime.caught(outcome.error, failure.marker)).toEqual(["a", "b", "c"]);
});

test("first with no actions fails with an empty array", async () => {
  const tasks = nativeTasks();
  const failure = catchArrayFailure();
  const outcome = await withProgram(function* () {
    return yield* tasks.first(
      { Task: tasks, "Fail<Array<E#1>>": failure.handler },
      "E#1",
      [],
    );
  });
  expect(failure.seen).toEqual([[]]);
  expect(runtime.caught(outcome.error, failure.marker)).toEqual([]);
});

test("within returns the result when the action ends first", async () => {
  const tasks = nativeTasks();
  const outcome = await withProgram(function* () {
    return yield* tasks.within({ Task: tasks }, { milliseconds: 200 }, action(7));
  });
  expect(outcome.value).toBe(7);
});

test("within fails with TimedOut and cancels the action", async () => {
  const tasks = nativeTasks();
  const marker = runtime.marker();
  const seen = [];
  const order = [];
  const slow = function* () {
    try {
      yield runtime.waitForTimer(60000);
    } finally {
      order.push("cancelled");
    }
  };
  const outcome = await withProgram(function* () {
    return yield* tasks.within(
      { Task: tasks, "Fail<TimedOut>": { *fail(value) { seen.push(value); runtime.abort(marker, value); } } },
      { milliseconds: 5 },
      slow,
    );
  });
  expect(seen).toEqual([{ $tag: 0 }]);
  expect(order).toEqual(["cancelled"]);
  expect(runtime.caught(outcome.error, marker)).toEqual({ $tag: 0 });
});

test("within rethrows a failure from the action", async () => {
  const tasks = nativeTasks();
  const failure = catchFailure();
  const outcome = await withProgram(function* () {
    return yield* tasks.within(
      { Task: tasks, "Fail<E#1>": failure.handler },
      { milliseconds: 200 },
      failing("inner"),
    );
  });
  expect(runtime.caught(outcome.error, failure.marker)).toBe("inner");
});

test("seeded_tasks starts actions in a repeatable order", async () => {
  async function startOrder(seed) {
    const tasks = seededTasks(seed);
    return withProgram(function* () {
      const order = [];
      const actions = [0, 1, 2, 3, 4].map((index) => function* () {
        order.push(index);
        return index;
      });
      const results = yield* tasks.all({ Task: tasks }, "E#1", actions);
      return { order, results };
    });
  }
  const first = await startOrder(7);
  const second = await startOrder(7);
  const third = await startOrder(8);
  expect(first.value.order).toEqual(second.value.order);
  expect(first.value.order).not.toEqual([0, 1, 2, 3, 4]);
  expect(first.value.order).not.toEqual(third.value.order);
  expect(first.value.results).toEqual([0, 1, 2, 3, 4]);
  expect(third.value.results).toEqual([0, 1, 2, 3, 4]);
});

test("native_tasks starts actions in action order", async () => {
  const tasks = nativeTasks();
  const order = [];
  const outcome = await withProgram(function* () {
    return yield* tasks.all(
      { Task: tasks },
      "E#1",
      [0, 1, 2].map((index) => function* () {
        order.push(index);
        return index;
      }),
    );
  });
  expect(order).toEqual([0, 1, 2]);
  expect(outcome.value).toEqual([0, 1, 2]);
});

test("spawn_scope waits for its jobs when the block completes", async () => {
  const order = [];
  const outcome = await withProgram(function* () {
    const scope = yield* runtime.handlers.spawn_scope(undefined);
    yield* scope.start(function* () {
      yield runtime.waitForTimer(5);
      order.push("job");
    });
    yield* scope.start(function* () {
      order.push("fast job");
    });
    yield* scope.$finally(true);
    order.push("closed");
  });
  expect(outcome.error).toBeNull();
  expect(order).toEqual(["fast job", "job", "closed"]);
});

test("spawn_scope cancels its jobs when the block aborts", async () => {
  const order = [];
  await withProgram(function* () {
    const scope = yield* runtime.handlers.spawn_scope(undefined);
    yield* scope.start(function* () {
      try {
        yield runtime.waitForTimer(60000);
      } finally {
        order.push("job finally");
      }
    });
    yield runtime.waitFor(Promise.resolve());
    yield* scope.$finally(false);
    order.push("closed");
  });
  expect(order).toEqual(["job finally", "closed"]);
});

test("a crashing job panics", () => {
  const source = [
    "const runtime = require(" + loader + ");",
    "runtime.panic = (message) => { throw new Error(message); };",
    "runtime.run(function* () {",
    "  const scope = yield* runtime.handlers.spawn_scope(undefined);",
    '  yield* scope.start(function* () { throw new Error("boom"); });',
    "  yield* scope.$finally(true);",
    "}, true);",
  ].join("\n");
  const result = runChild(source);
  expect(result.status).toBe(1);
  expect(result.stderr).toBe("tero: panic: a job crashed: boom\n");
});

test("an abort that leaves a spawned job panics with a clear message", () => {
  const source = [
    "const runtime = require(" + loader + ");",
    "runtime.run(function* () {",
    "  const scope = yield* runtime.handlers.spawn_scope(undefined);",
    '  yield* scope.start(function* () { runtime.abort(runtime.marker(), "stopped"); });',
    "  yield* scope.$finally(true);",
    "}, true);",
  ].join("\n");
  const result = runChild(source);
  expect(result.status).toBe(1);
  expect(result.stderr).toBe("tero: panic: an abort left a spawned job\n");
});

test("feed_from gives concurrent consumers different values", async () => {
  const outcome = await withProgram(function* () {
    const producer = function* (evidence) {
      const generator = evidence["Generator<Int>"];
      yield* generator.yield(1);
      yield* generator.yield(2);
    };
    const feed = yield* runtime.handlers.feed_from(undefined, "Int", producer);
    const consumers = [0, 1].map(() => runtime.startFiber((function* () {
      return yield* feed.next();
    })()));
    yield runtime.joinFibers(consumers);
    yield* feed.$finally(true);
    return consumers.map((fiber) => fiber.value);
  });
  expect(outcome.error).toBeNull();
  expect(outcome.value).toEqual([
    { $tag: 0, value: 1 },
    { $tag: 0, value: 2 },
  ]);
});

test("feed_from delivers every value when several fibers yield", async () => {
  const outcome = await withProgram(function* () {
    const producer = function* (evidence) {
      const generator = evidence["Generator<Int>"];
      const fibers = [1, 2, 3].map((value) => runtime.startFiber((function* () {
        yield* generator.yield(value);
      })()));
      yield runtime.joinFibers(fibers);
    };
    const feed = yield* runtime.handlers.feed_from(undefined, "Int", producer);
    const steps = [];
    for (let index = 0; index < 4; index += 1) steps.push(yield* feed.next());
    yield* feed.$finally(true);
    return steps;
  });
  expect(outcome.error).toBeNull();
  expect(outcome.value).toEqual([
    { $tag: 0, value: 1 },
    { $tag: 0, value: 2 },
    { $tag: 0, value: 3 },
    { $tag: 1 },
  ]);
});

test("feed_from pulls values in order and then reports End", async () => {
  const outcome = await withProgram(function* () {
    const producer = function* (evidence) {
      const generator = evidence["Generator<Int>"];
      yield* generator.yield(1);
      yield* generator.yield(2);
      yield* generator.yield(3);
    };
    const feed = yield* runtime.handlers.feed_from(undefined, "Int", producer);
    try {
      return [yield* feed.next(), yield* feed.next(), yield* feed.next(), yield* feed.next()];
    } finally {
      yield* feed.$finally(true);
    }
  });
  expect(outcome.error).toBeNull();
  expect(outcome.value).toEqual([
    { $tag: 0, value: 1 },
    { $tag: 0, value: 2 },
    { $tag: 0, value: 3 },
    { $tag: 1 },
  ]);
});

test("feed_from does not start the producer before the first next", async () => {
  const order = [];
  const outcome = await withProgram(function* () {
    const producer = function* (evidence) {
      order.push("started");
      yield* evidence["Generator<Int>"].yield(1);
    };
    const feed = yield* runtime.handlers.feed_from(undefined, "Int", producer);
    order.push("before");
    yield* feed.next();
    order.push("after");
    yield* feed.$finally(true);
  });
  expect(outcome.error).toBeNull();
  expect(order).toEqual(["before", "started", "after"]);
});

test("feed_from cancels the producer when the block ends early", async () => {
  const order = [];
  const outcome = await withProgram(function* () {
    const producer = function* (evidence) {
      try {
        yield* evidence["Generator<Int>"].yield(1);
        yield* evidence["Generator<Int>"].yield(2);
      } finally {
        order.push("producer finally");
      }
    };
    const feed = yield* runtime.handlers.feed_from(undefined, "Int", producer);
    yield* feed.next();
    yield* feed.$finally(false);
    order.push("closed");
  });
  expect(outcome.error).toBeNull();
  expect(order).toEqual(["producer finally", "closed"]);
});

test("feed_from rethrows an error from the producer", async () => {
  const outcome = await withProgram(function* () {
    const producer = function* () {
      throw new Error("producer broke");
    };
    const feed = yield* runtime.handlers.feed_from(undefined, "Int", producer);
    try {
      yield* feed.next();
    } finally {
      yield* feed.$finally(true);
    }
  });
  expect(outcome.error.message).toBe("producer broke");
});
