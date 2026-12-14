import { describe, expect, test } from "bun:test";
import { endOf } from "../src/host.ts";

const STACK: import("../src/protocol.ts").RunEnd = { kind: "defect", defect: { rule: "functions.recursion.stack", site: null } };

class InternalError extends Error {
  override name = "InternalError";
}

describe("[functions.recursion.stack] stack overflow in every engine", () => {
  test("V8 and JavaScriptCore throw RangeError", () => {
    expect(endOf(new RangeError("Maximum call stack size exceeded"))).toEqual(STACK);
    expect(endOf(new RangeError("Maximum call stack size exceeded."))).toEqual(STACK);
  });

  test("SpiderMonkey throws InternalError: too much recursion", () => {
    expect(endOf(new InternalError("too much recursion"))).toEqual(STACK);
  });

  test("an error from another realm is read by its name and message", () => {
    expect(endOf({ name: "RangeError", message: "Maximum call stack size exceeded" })).toEqual(STACK);
    expect(endOf({ name: "InternalError", message: "too much recursion" })).toEqual(STACK);
  });

  test("other errors stay errors", () => {
    expect(endOf(new RangeError("invalid array length")).kind).toBe("error");
    expect(endOf(new InternalError("out of memory")).kind).toBe("error");
    expect(endOf(new TypeError("too much recursion")).kind).toBe("error");
    expect(endOf({ name: "InternalError" }).kind).toBe("error");
    expect(endOf("too much recursion").kind).toBe("error");
    expect(endOf(null).kind).toBe("error");
  });
});
