{
  class Abort {
    constructor(marker, value) {
      this.marker = marker;
      this.value = value;
    }
  }

  class Then {
    constructor(state, action) {
      this.state = state;
      this.action = action;
    }
  }

  const GeneratorFunction = Object.getPrototypeOf(function* () {}).constructor;

  function isWaiting(callable) {
    return callable.constructor === GeneratorFunction;
  }

  function marker() {
    return {};
  }

  function abort(marker, value) {
    throw new Abort(marker, value);
  }

  function caught(error, marker) {
    if (error instanceof Abort && error.marker === marker) return error.value;
    throw error;
  }

  function extend(evidence, key, handler) {
    return { ...evidence, [key]: handler };
  }

  function* close(handler, completed) {
    if (handler.$finally) yield* handler.$finally(completed);
  }

  function* invoke(callable, evidence, ...values) {
    if (isWaiting(callable)) return yield* callable(evidence, ...values);
    return callable(...values);
  }

  function callPlain(callable, ...values) {
    if (isWaiting(callable)) return complete(callable(undefined, ...values));
    return callable(...values);
  }

  function complete(generator) {
    const step = generator.next();
    if (step.done) return step.value;
    return completeWaiting(generator, step);
  }

  function completeWaiting(generator, step) {
    throw new Error("todo: completeWaiting");
  }

  function then(state, action) {
    return new Then(state, action);
  }

  function some(value) {
    return { $tag: 0, value };
  }

  const none = { $tag: 1 };

  function ok(value) {
    return { $tag: 0, value };
  }

  function err(error) {
    return { $tag: 1, value: error };
  }

  Object.assign(runtime, {
    Abort, Then, GeneratorFunction, isWaiting,
    marker, abort, caught, extend, close, invoke, callPlain, complete, then,
    some, none, ok, err,
  });
}
