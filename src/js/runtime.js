const runtime = (() => {
  class Abort {
    constructor(marker, value) {
      this.marker = marker;
      this.value = value;
    }
  }

  function abort(marker, value) {
    throw new Abort(marker, value);
  }

  function equals(left, right) {
    if (left === right) return true;
    if (typeof left !== "object" || typeof right !== "object" || left === null || right === null) return false;
    const leftKeys = Object.keys(left);
    if (leftKeys.length !== Object.keys(right).length) return false;
    return leftKeys.every((key) => Object.hasOwn(right, key) && equals(left[key], right[key]));
  }

  function requireNonZero(divisor) {
    if (divisor === 0) throw new Error("division by zero");
  }

  return {
    newMarker: () => ({}),
    abort,
    catchAbort(error, marker) {
      if (error instanceof Abort && error.marker === marker) return error.value;
      throw error;
    },
    extend: (evidence, key, instance) => ({ ...evidence, [key]: instance }),
    equals,
    divide(left, right) {
      requireNonZero(right);
      return Math.trunc(left / right);
    },
    remainder(left, right) {
      requireNonZero(right);
      return left % right;
    },
    unreachable() {
      throw new Error("no match arm matched");
    },
    handlers: {
      terminal: () => ({
        print: (line) => {
          console.log(line);
        },
      }),
      fail_to_result: (evidence, marker) => ({
        fail: (error) => abort(marker, { $tag: "Err", value: error }),
      }),
    },
    run(main) {
      main({});
    },
  };
})();
