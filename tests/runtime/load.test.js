const { test, expect } = require("bun:test");
const runtime = require("./load.js");

test("the runtime loads every file", () => {
  expect(typeof runtime.equals).toBe("function");
  expect(typeof runtime.handlers.terminal).toBe("function");
  expect(typeof runtime.natives.Array_map).toBe("function");
});
