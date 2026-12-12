{
  const {
    Wait, Signal, startFiber, cancelFiber, joinFibers,
  } = runtime;
  const {
    Abort, extend, invoke, marker: freshMarker, abort,
  } = runtime;

  const end = { $tag: 1 };
  const timedOut = { $tag: 0 };

  function* native_tasks(evidence) {
    return taskHandler(() => null);
  }

  function* seeded_tasks(evidence, seed) {
    const random = mulberry32(lowBits(seed));
    return taskHandler((count) => shuffled(count, random));
  }

  function* spawn_scope(evidence, type_R) {
    const jobs = new Set();
    return {
      *start(job) {
        const fiber = startFiber(runJob(job, evidence));
        jobs.add(fiber);
        fiber.listen(() => jobs.delete(fiber));
      },
      *$finally(completed) {
        const fibers = [...jobs];
        if (!completed) for (const fiber of fibers) cancelFiber(fiber);
        yield joinFibers(fibers);
        jobs.clear();
      },
    };
  }

  function* feed_from(evidence, type_T, producer) {
    let started = false;
    let ended = false;
    let failure = null;
    let producerFiber = null;
    const items = [];
    const consumers = [];

    function wakeConsumers() {
      const waiting = consumers.splice(0, consumers.length);
      for (const consumer of waiting) consumer.send(undefined);
    }

    function* park(item) {
      const entry = { value: item, taken: new Signal() };
      items.push(entry);
      wakeConsumers();
      yield entry.taken.wait();
    }

    const yielder = { *yield(item) { yield* park(item); } };

    function* produce() {
      try {
        yield* invoke(producer, extend(evidence, "Generator<" + type_T + ">", yielder));
      } catch (error) {
        failure = { error };
      }
      ended = true;
      wakeConsumers();
    }

    return {
      *next() {
        if (!started) {
          started = true;
          producerFiber = startFiber(produce());
        }
        while (true) {
          if (items.length > 0) {
            const entry = items.shift();
            entry.taken.send(undefined);
            return { $tag: 0, value: entry.value };
          }
          if (ended) {
            if (failure !== null) {
              const error = failure.error;
              failure = null;
              throw error;
            }
            return end;
          }
          const consumer = new Signal();
          consumers.push(consumer);
          yield consumer.wait();
        }
      },
      *$finally(completed) {
        if (producerFiber === null) return;
        cancelFiber(producerFiber);
        yield joinFibers([producerFiber]);
      },
    };
  }

  function taskHandler(orderFor) {
    return {
      *all(evidence, type_E, actions) {
        return yield* all(evidence, type_E, actions, orderFor(actions.length));
      },
      *first(evidence, type_E, actions) {
        return yield* first(evidence, type_E, actions, orderFor(actions.length));
      },
      *within(evidence, limit, action) {
        return yield* within(evidence, limit, action);
      },
    };
  }

  function* all(evidence, type_E, actions, order) {
    const catcher = catchFailures();
    const childEvidence = extend(evidence, "Fail<" + type_E + ">", catcher.handler);
    const fibers = startActions(actions, childEvidence, order);
    try {
      yield completion(fibers, (fiber) => fiber.failed);
    } finally {
      yield* settle(fibers);
    }
    const failure = firstFailure(fibers, catcher.marker);
    if (failure !== null) {
      if (failure.escape) throw failure.error;
      return yield* evidence["Fail<" + type_E + ">"].fail(failure.value);
    }
    return fibers.map((fiber) => fiber.value);
  }

  function* first(evidence, type_E, actions, order) {
    const catcher = catchFailures();
    const childEvidence = extend(evidence, "Fail<" + type_E + ">", catcher.handler);
    const fibers = startActions(actions, childEvidence, order);
    try {
      yield completion(fibers, (fiber) => !fiber.failed || !isCaught(fiber, catcher.marker));
    } finally {
      yield* settle(fibers);
    }
    const winner = firstSuccess(fibers);
    if (winner !== null) return winner.value;
    const escape = firstEscape(fibers, catcher.marker);
    if (escape !== null) throw escape.error;
    return yield* evidence["Fail<Array<" + type_E + ">>"].fail(fibers.map((fiber) => classify(fiber, catcher.marker).value));
  }

  function* within(evidence, limit, action) {
    const fiber = startFiber(invoke(action, evidence));
    fiber.handlesError = true;
    let outcome;
    try {
      outcome = yield either(fiber, Number(limit.milliseconds));
    } finally {
      if (!fiber.done) {
        cancelFiber(fiber);
        yield joinFibers([fiber]);
      }
    }
    if (outcome === "done") {
      if (fiber.failed) throw fiber.error;
      return fiber.value;
    }
    return yield* evidence["Fail<TimedOut>"].fail(timedOut);
  }

  function* settle(fibers) {
    for (const fiber of fibers) cancelFiber(fiber);
    yield joinFibers(fibers);
  }

  function* runJob(job, evidence) {
    try {
      yield* invoke(job, evidence);
    } catch (error) {
      if (error instanceof Abort) runtime.panic("an abort left a spawned job");
      runtime.panic("a job crashed: " + runtime.errorText(error));
    }
  }

  function catchFailures() {
    const marker = freshMarker();
    return {
      marker,
      handler: { *fail(error) { abort(marker, error); } },
    };
  }

  function startActions(actions, childEvidence, order) {
    const fibers = new Array(actions.length);
    const starts = order === null ? actions.map((_, index) => index) : order;
    for (const index of starts) {
      const fiber = startFiber(invoke(actions[index], childEvidence));
      fiber.handlesError = true;
      fibers[index] = fiber;
    }
    return fibers;
  }

  function completion(fibers, stop) {
    return new Wait((resolve) => {
      let remaining = 0;
      for (const fiber of fibers) if (!fiber.done) remaining += 1;
      if (remaining === 0) {
        resolve(undefined);
        return undefined;
      }
      const removers = [];
      for (const fiber of fibers) {
        if (fiber.done) continue;
        removers.push(fiber.listen(() => {
          if (stop(fiber)) {
            resolve(undefined);
            return;
          }
          remaining -= 1;
          if (remaining === 0) resolve(undefined);
        }));
      }
      return () => {
        for (const remover of removers) remover();
      };
    });
  }

  function either(fiber, milliseconds) {
    return new Wait((resolve) => {
      const timer = setTimeout(() => resolve("timeout"), milliseconds);
      const remove = fiber.listen(() => {
        clearTimeout(timer);
        resolve("done");
      });
      return () => {
        clearTimeout(timer);
        remove();
      };
    });
  }

  function firstFailure(fibers, marker) {
    const earliest = earliestFailed(fibers);
    return earliest === null ? null : classify(earliest, marker);
  }

  function firstEscape(fibers, marker) {
    let earliest = null;
    for (const fiber of fibers) {
      if (!fiber.failed || isCaught(fiber, marker)) continue;
      if (earliest === null || fiber.completion < earliest.completion) earliest = fiber;
    }
    return earliest;
  }

  function earliestFailed(fibers) {
    let earliest = null;
    for (const fiber of fibers) {
      if (!fiber.failed) continue;
      if (earliest === null || fiber.completion < earliest.completion) earliest = fiber;
    }
    return earliest;
  }

  function firstSuccess(fibers) {
    let earliest = null;
    for (const fiber of fibers) {
      if (fiber.failed) continue;
      if (earliest === null || fiber.completion < earliest.completion) earliest = fiber;
    }
    return earliest;
  }

  function classify(fiber, marker) {
    if (isCaught(fiber, marker)) return { escape: false, value: fiber.error.value };
    return { escape: true, error: fiber.error };
  }

  function isCaught(fiber, marker) {
    return fiber.error instanceof Abort && fiber.error.marker === marker;
  }

  function lowBits(seed) {
    return typeof seed === "bigint" ? Number(BigInt.asUintN(32, seed)) : Number(seed) >>> 0;
  }

  function mulberry32(seed) {
    let state = seed >>> 0;
    return () => {
      state = (state + 0x6d2b79f5) >>> 0;
      let value = state;
      value = Math.imul(value ^ (value >>> 15), value | 1);
      value ^= value + Math.imul(value ^ (value >>> 7), value | 61);
      return ((value ^ (value >>> 14)) >>> 0) / 4294967296;
    };
  }

  function shuffled(count, random) {
    const order = Array.from({ length: count }, (_, index) => index);
    for (let at = count - 1; at > 0; at -= 1) {
      const pick = Math.floor(random() * (at + 1));
      const held = order[at];
      order[at] = order[pick];
      order[pick] = held;
    }
    return order;
  }

  Object.assign(runtime.handlers, { native_tasks, seeded_tasks, spawn_scope, feed_from });
}
