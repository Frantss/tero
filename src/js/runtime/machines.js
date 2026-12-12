{
  const {
    Signal, startFiber, cancelFiber, joinFibers, shield, unshield,
  } = runtime;
  const { Then, invoke } = runtime;

  function* machine(evidence, initial, transition) {
    let state = yield* initial(evidence);
    let generation = 0;
    let closed = false;
    const work = new Set();
    const lock = createLock();

    function* apply(event) {
      const result = yield* transition(evidence, state, event);
      const next = result instanceof Then ? result.state : result;
      if (!runtime.equals(next, state)) {
        generation += 1;
        for (const fiber of work) cancelFiber(fiber);
        state = next;
      }
      if (result instanceof Then) startWork(generation, result.action);
      return state;
    }

    function* hold(tag, event) {
      yield* lock.acquire();
      shield();
      try {
        if (tag !== null && (closed || tag !== generation)) return state;
        return yield* apply(event);
      } finally {
        unshield();
        lock.release();
      }
    }

    function startWork(tag, action) {
      const fiber = startFiber(workFiber(tag, action));
      fiber.generation = tag;
      work.add(fiber);
      fiber.listen(() => work.delete(fiber));
    }

    function* workFiber(tag, action) {
      let event;
      try {
        event = yield* invoke(action, evidence);
      } catch (error) {
        if (!(error instanceof runtime.Abort)) throw error;
        runtime.panic("an abort left a machine's then work");
      }
      yield* hold(tag, event);
    }

    return {
      *send(event) {
        return yield* hold(null, event);
      },
      *current() {
        return state;
      },
      *$finally() {
        closed = true;
        const fibers = [...work];
        for (const fiber of fibers) cancelFiber(fiber);
        yield joinFibers(fibers);
      },
    };
  }

  function createLock() {
    const tickets = [];
    let busy = false;
    return {
      *acquire() {
        const ticket = { signal: new Signal() };
        tickets.push(ticket);
        try {
          while (busy || tickets[0] !== ticket) yield ticket.signal.wait();
          tickets.shift();
          busy = true;
        } finally {
          const at = tickets.indexOf(ticket);
          if (at >= 0) {
            tickets.splice(at, 1);
            if (!busy && at === 0) signalHead(tickets);
          }
        }
      },
      release() {
        busy = false;
        signalHead(tickets);
      },
    };
  }

  function signalHead(tickets) {
    if (tickets.length > 0) tickets[0].signal.send(undefined);
  }

  Object.assign(runtime, { machine });
}
