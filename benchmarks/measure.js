"use strict";

const fs = require("fs");

function collectGarbage() {
  if (typeof Bun !== "undefined") Bun.gc(true);
  else if (typeof gc === "function") gc();
}

function loadProgram(path) {
  const source = fs.readFileSync(path, "utf8");
  return new Function("console", "process", "require", `"use strict";\n${source}`);
}

async function runOnce(program) {
  const lines = [];
  const errors = [];
  const capturedConsole = {
    log: (line) => lines.push(String(line)),
    error: (line) => errors.push(String(line)),
  };
  const capturedProcess = {
    stderr: { write: (text) => errors.push(String(text)) },
    exitCode: undefined,
  };
  collectGarbage();
  const started = performance.now();
  const completion = program(capturedConsole, capturedProcess, require);
  if (completion !== undefined && typeof completion.then === "function") await completion;
  const elapsed = performance.now() - started;
  if (errors.length > 0 || capturedProcess.exitCode) throw new Error(errors.join("\n") || "the program set an exit code");
  return { elapsed, output: lines.join("\n") };
}

function median(values) {
  const sorted = [...values].sort((left, right) => left - right);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
}

function rotated(items, offset) {
  const start = offset % items.length;
  return [...items.slice(start), ...items.slice(0, start)];
}

async function measure(specification) {
  const variants = specification.variants.map((variant) => ({
    label: variant.label,
    program: loadProgram(variant.path),
    samples: [],
    outputs: new Set(),
  }));
  const totalRounds = specification.warmup + specification.rounds;
  for (let round = 0; round < totalRounds; round += 1) {
    for (const variant of rotated(variants, round)) {
      const { elapsed, output } = await runOnce(variant.program);
      variant.outputs.add(output);
      if (round >= specification.warmup) variant.samples.push(elapsed);
    }
  }
  const results = {};
  for (const variant of variants) {
    results[variant.label] = {
      median: median(variant.samples),
      samples: variant.samples,
      outputs: [...variant.outputs],
    };
  }
  return results;
}

const specification = JSON.parse(fs.readFileSync(process.argv[2], "utf8"));
measure(specification).then(
  (results) => process.stdout.write(JSON.stringify(results)),
  (error) => {
    process.stderr.write(`${error && error.stack ? error.stack : error}\n`);
    process.exitCode = 1;
  },
);