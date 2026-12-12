{
  class Fiber {}

  class Wait {}

  class Signal {}

  function waitFor() {
    throw new Error("todo: waitFor");
  }

  function startFiber() {
    throw new Error("todo: startFiber");
  }

  function cancelFiber() {
    throw new Error("todo: cancelFiber");
  }

  function joinFibers() {
    throw new Error("todo: joinFibers");
  }

  function run() {
    throw new Error("todo: run");
  }

  Object.assign(runtime, { Fiber, Wait, Signal, waitFor, startFiber, cancelFiber, joinFibers, run });
}
