{
  class Wait {
    constructor(attach) {
      this.attach = attach;
    }
  }

  let nextFiberId = 0;

  class Fiber {
    constructor(generator) {
      this.id = nextFiberId;
      nextFiberId += 1;
      this.generator = generator;
      this.status = "ready";
      this.wait = null;
      this.detach = null;
      this.resume = { mode: "next", value: undefined };
      this.cancelRequested = false;
      this.cancelling = false;
      this.shieldDepth = 0;
      this.handlesError = false;
      this.failed = false;
      this.error = undefined;
      this.value = undefined;
      this.listeners = [];
      this.completion = 0;
    }

    get done() {
      return this.status === "done";
    }

    listen(callback) {
      if (this.done) {
        callback(this);
        return () => {};
      }
      this.listeners.push(callback);
      return () => {
        const at = this.listeners.indexOf(callback);
        if (at >= 0) this.listeners.splice(at, 1);
      };
    }
  }

  class Signal {
    constructor() {
      this.waiters = [];
    }

    wait() {
      return new Wait((resolve) => {
        this.waiters.push(resolve);
        return () => {
          const at = this.waiters.indexOf(resolve);
          if (at >= 0) this.waiters.splice(at, 1);
        };
      });
    }

    send(value) {
      const waiters = this.waiters;
      this.waiters = [];
      for (const resolve of waiters) resolve(value);
    }
  }

  const readyQueue = [];
  const liveFibers = new Set();
  let running = null;
  let pumping = false;
  let stopped = false;
  let completedFibers = 0;
  let root = null;

  function waitFor(promise) {
    return new Wait((resolve, reject) => {
      promise.then(resolve, reject);
    });
  }

  function waitForTimer(milliseconds) {
    return new Wait((resolve) => {
      const timer = setTimeout(() => resolve(undefined), Number(milliseconds));
      return () => clearTimeout(timer);
    });
  }

  function startFiber(generator) {
    const fiber = new Fiber(generator);
    liveFibers.add(fiber);
    readyQueue.push(fiber);
    return fiber;
  }

  function cancelFiber(fiber) {
    if (fiber.done || fiber.cancelling) return;
    if (fiber.shieldDepth > 0) {
      fiber.cancelRequested = true;
      return;
    }
    if (fiber.status === "waiting") {
      fiber.cancelling = true;
      const detach = fiber.detach;
      fiber.wait = null;
      fiber.detach = null;
      if (detach) detach();
      enqueue(fiber, { mode: "return", value: undefined });
      return;
    }
    fiber.cancelRequested = true;
  }

  function joinFibers(fibers) {
    return new Wait((resolve) => {
      const pending = fibers.filter((fiber) => !fiber.done);
      if (pending.length === 0) {
        resolve(undefined);
        return undefined;
      }
      let remaining = pending.length;
      const removers = pending.map((fiber) => fiber.listen(() => {
        remaining -= 1;
        if (remaining === 0) resolve(undefined);
      }));
      return () => {
        for (const remover of removers) remover();
      };
    });
  }

  function run(main, waits) {
    readyQueue.length = 0;
    liveFibers.clear();
    running = null;
    pumping = false;
    stopped = false;
    completedFibers = 0;
    nextFiberId = 0;
    root = null;
    if (!waits) {
      try {
        main();
      } catch (error) {
        reportPanic(error);
      }
      return;
    }
    try {
      root = startFiber(main(undefined));
    } catch (error) {
      reportPanic(error);
      return;
    }
    pump();
  }

  function shield() {
    if (running) running.shieldDepth += 1;
  }

  function unshield() {
    if (running && running.shieldDepth > 0) running.shieldDepth -= 1;
  }

  function enqueue(fiber, resume) {
    fiber.resume = resume;
    fiber.status = "ready";
    readyQueue.push(fiber);
    pump();
  }

  function settleFiber(fiber, wait, resume) {
    if (fiber.wait !== wait) return;
    const detach = fiber.detach;
    fiber.wait = null;
    fiber.detach = null;
    if (detach) detach();
    enqueue(fiber, resume);
  }

  function suspendFiber(fiber, value) {
    if (!(value instanceof Wait)) throw new Error("a fiber can only wait on a Wait");
    if (fiber.cancelRequested && !fiber.cancelling && fiber.shieldDepth === 0) {
      fiber.cancelRequested = false;
      fiber.cancelling = true;
      enqueue(fiber, { mode: "return", value: undefined });
      return;
    }
    fiber.status = "waiting";
    fiber.wait = value;
    const detach = value.attach(
      (resolved) => settleFiber(fiber, value, { mode: "next", value: resolved }),
      (error) => settleFiber(fiber, value, { mode: "throw", error }),
    );
    if (fiber.wait === value) fiber.detach = detach;
    else if (detach) detach();
  }

  function finishFiber(fiber, error, value) {
    if (fiber.status === "done") return;
    fiber.status = "done";
    fiber.completion = ++completedFibers;
    fiber.value = value;
    if (error !== undefined) {
      fiber.failed = true;
      fiber.error = error;
    }
    liveFibers.delete(fiber);
    const listeners = fiber.listeners;
    fiber.listeners = [];
    for (const listener of listeners) listener(fiber);
    if (fiber.failed && !fiber.handlesError) reportPanic(error);
    else if (fiber === root) stopScheduling();
  }

  function stepFiber(fiber) {
    const resume = fiber.resume;
    fiber.resume = null;
    let mode = resume.mode;
    if (mode !== "return" && fiber.cancelRequested && !fiber.cancelling && fiber.shieldDepth === 0) {
      fiber.cancelRequested = false;
      mode = "return";
    }
    if (mode === "return") fiber.cancelling = true;
    fiber.status = "running";
    const previous = running;
    running = fiber;
    try {
      let step;
      if (mode === "return") step = fiber.generator.return(resume.value);
      else if (mode === "throw") step = fiber.generator.throw(resume.error);
      else step = fiber.generator.next(resume.value);
      if (step.done) finishFiber(fiber, undefined, step.value);
      else suspendFiber(fiber, step.value);
    } catch (error) {
      finishFiber(fiber, error);
    } finally {
      running = previous;
    }
  }

  function pump() {
    if (pumping || stopped) return;
    pumping = true;
    try {
      while (readyQueue.length > 0 && !stopped) stepFiber(readyQueue.shift());
    } finally {
      pumping = false;
    }
  }

  function fiberSequence() {
    return nextFiberId;
  }

  function completeNested(generator, pending, firstFreshFiber) {
    if (!(pending instanceof Wait)) runtime.panic("plain code tried to wait for the host");
    const wasStopped = stopped;
    const fiber = new Fiber(generator);
    fiber.handlesError = true;
    fiber.status = "waiting";
    fiber.wait = pending;
    const detach = pending.attach(
      (value) => settleFiber(fiber, pending, { mode: "next", value }),
      (error) => settleFiber(fiber, pending, { mode: "throw", error }),
    );
    if (fiber.wait === pending) fiber.detach = detach;
    else if (detach) detach();
    while (!fiber.done) {
      if (!wasStopped && stopped) return fiber.value;
      const index = readyQueue.findIndex((queued) => queued.id >= firstFreshFiber);
      if (index < 0) {
        const stop = fiber.detach;
        fiber.wait = null;
        fiber.detach = null;
        if (stop) stop();
        runtime.panic("plain code tried to wait for the host");
      }
      stepFiber(readyQueue.splice(index, 1)[0]);
    }
    if (fiber.failed) throw fiber.error;
    return fiber.value;
  }

  function stopScheduling() {
    stopped = true;
    readyQueue.length = 0;
    for (const fiber of liveFibers) {
      const detach = fiber.detach;
      fiber.wait = null;
      fiber.detach = null;
      if (detach) detach();
    }
    liveFibers.clear();
  }

  function reportPanic(error) {
    const message = runtime.errorText(error);
    if (typeof process !== "undefined") {
      process.stderr.write("tero: panic: " + message + "\n");
      process.exitCode = 1;
    }
    stopScheduling();
  }

  Object.assign(runtime, {
    Fiber, Wait, Signal, waitFor, waitForTimer, startFiber, cancelFiber, joinFibers,
    run, shield, unshield, fiberSequence, completeNested,
  });
}
