const fs = require("fs");
const path = require("path");

const order = [
  "values.js",
  "collections.js",
  "effects.js",
  "scheduler.js",
  "tasks.js",
  "machines.js",
  "host.js",
  "natives.js",
];

const directory = path.join(__dirname, "..", "..", "src", "js", "runtime");
const files = order.map((name) => fs.readFileSync(path.join(directory, name), "utf8"));
const source = "\"use strict\";\nconst runtime = { natives: {}, handlers: {} };\n" + files.join("\n") + "\nreturn runtime;";

module.exports = new Function("require", source)(require);
