"use strict";

const fs = require("fs");
const path = require("path");
const { spawnSync } = require("child_process");

const repositoryRoot = path.resolve(__dirname, "..");
const programsDirectory = path.join(__dirname, "programs");
const buildDirectory = path.join(__dirname, ".build");
const measureScript = path.join(__dirname, "measure.js");
const regressionLimit = 0.1;
const confirmationAttempts = 2;
const engineNames = { bun: "JavaScriptCore", node: "V8" };

const usage = `usage: bun benchmarks/run.js [options]
  --engine bun|node|both   engines to measure (default both)
  --only a,b               benchmarks to run (default all)
  --rounds n               measured rounds per program (default 10)
  --warmup n               unmeasured rounds before them (default 3)
  --json out.json          write the results
  --compare base.json      fail when a ratio is more than 10% worse than in base.json
  --tero-bin path          also measure programs built by this compiler, interleaved
  --no-build               use the existing target/release/tero`;

function fail(message) {
  process.stderr.write(`${message}\n`);
  process.exit(2);
}

function parseOptions(argumentsList) {
  const options = {
    engines: ["bun", "node"],
    only: null,
    rounds: 10,
    warmup: 3,
    jsonPath: null,
    comparePath: null,
    alternativeCompiler: null,
    build: true,
  };
  const remaining = [...argumentsList];
  const valueAfter = (flag) => {
    const value = remaining.shift();
    if (value === undefined) fail(`${flag} needs a value\n${usage}`);
    return value;
  };
  const countAfter = (flag) => {
    const count = Number(valueAfter(flag));
    if (!Number.isInteger(count) || count < 0) fail(`${flag} needs a whole number`);
    return count;
  };
  while (remaining.length > 0) {
    const flag = remaining.shift();
    if (flag === "--engine") {
      const engine = valueAfter(flag);
      if (engine === "both") options.engines = ["bun", "node"];
      else if (engine === "bun" || engine === "node") options.engines = [engine];
      else fail(`unknown engine ${engine}`);
    } else if (flag === "--only") options.only = valueAfter(flag).split(",");
    else if (flag === "--rounds") options.rounds = Math.max(1, countAfter(flag));
    else if (flag === "--warmup") options.warmup = countAfter(flag);
    else if (flag === "--json") options.jsonPath = path.resolve(valueAfter(flag));
    else if (flag === "--compare") options.comparePath = path.resolve(valueAfter(flag));
    else if (flag === "--tero-bin") options.alternativeCompiler = path.resolve(valueAfter(flag));
    else if (flag === "--no-build") options.build = false;
    else if (flag === "--help" || flag === "-h") {
      process.stdout.write(`${usage}\n`);
      process.exit(0);
    } else fail(`unknown option ${flag}\n${usage}`);
  }
  return options;
}

function run(command, commandArguments, settings = {}) {
  return spawnSync(command, commandArguments, { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, ...settings });
}

function benchmarkNames(only) {
  const names = fs
    .readdirSync(programsDirectory)
    .filter((file) => file.endsWith(".tero"))
    .map((file) => file.slice(0, -".tero".length))
    .sort();
  for (const name of names) {
    if (!fs.existsSync(path.join(programsDirectory, `${name}.js`))) fail(`benchmarks/programs/${name}.js is missing`);
  }
  if (only === null) return names;
  for (const name of only) if (!names.includes(name)) fail(`unknown benchmark ${name}`);
  return names.filter((name) => only.includes(name));
}

function compileAll(compiler, names) {
  const outputDirectory = path.join(buildDirectory, compiler.label);
  fs.mkdirSync(outputDirectory, { recursive: true });
  for (const name of names) {
    const output = path.join(outputDirectory, `${name}.js`);
    const result = run(compiler.binary, ["build", "--target", "js", path.join(programsDirectory, `${name}.tero`), "-o", output]);
    if (result.status !== 0) fail(`${compiler.binary} could not build ${name}.tero\n${result.stderr}`);
  }
  return outputDirectory;
}

function engineVersion(engine) {
  const result = run(engine, ["--version"]);
  if (result.status !== 0) fail(`cannot run ${engine}`);
  return result.stdout.trim();
}

function commitOf(directory) {
  const head = run("git", ["rev-parse", "--short", "HEAD"], { cwd: directory });
  if (head.status !== 0) return "unknown";
  const status = run("git", ["status", "--porcelain", "--untracked-files=no"], { cwd: directory });
  return status.stdout.trim() === "" ? head.stdout.trim() : `${head.stdout.trim()}-dirty`;
}

function measureBenchmark(engine, name, variants, options) {
  const specificationsDirectory = path.join(buildDirectory, "specifications");
  fs.mkdirSync(specificationsDirectory, { recursive: true });
  const specificationPath = path.join(specificationsDirectory, `${engine}-${name}.json`);
  fs.writeFileSync(specificationPath, JSON.stringify({ variants, rounds: options.rounds, warmup: options.warmup }));
  const engineArguments = engine === "node" ? ["--expose-gc", measureScript, specificationPath] : [measureScript, specificationPath];
  const result = run(engine, engineArguments);
  if (result.status !== 0) return { error: result.stderr.trim() || `${engine} exited with ${result.status}` };
  return JSON.parse(result.stdout);
}

function sameOutput(left, right) {
  return left.outputs.length === 1 && right.outputs.length === 1 && left.outputs[0] === right.outputs[0];
}

function summarize(measured, sizes) {
  const entry = {
    teroMs: measured.tero.median,
    jsMs: measured.js.median,
    ratio: measured.tero.median / measured.js.median,
    teroBytes: sizes.tero,
    jsBytes: sizes.js,
    same: sameOutput(measured.tero, measured.js),
    output: measured.js.outputs[0],
    samples: { tero: measured.tero.samples, js: measured.js.samples },
  };
  if (measured.alt) {
    entry.altMs = measured.alt.median;
    entry.altRatio = measured.alt.median / measured.js.median;
    entry.altVersusTero = measured.alt.median / measured.tero.median;
    entry.altBytes = sizes.alt;
    entry.altSame = sameOutput(measured.alt, measured.js);
    entry.samples.alt = measured.alt.samples;
  }
  return entry;
}

function milliseconds(value) {
  return value < 10 ? value.toFixed(2) : value.toFixed(1);
}

function times(value) {
  return `${value.toFixed(2)}x`;
}

function percent(value) {
  return `${value >= 0 ? "+" : ""}${(value * 100).toFixed(1)}%`;
}

function renderTable(header, rows) {
  const widths = header.map((title, column) => Math.max(title.length, ...rows.map((row) => row[column].length)));
  const line = (cells) => `| ${cells.map((cell, column) => (column === 0 ? cell.padEnd(widths[column]) : cell.padStart(widths[column]))).join(" | ")} |`;
  const divider = `|${widths.map((width, column) => (column === 0 ? `:${"-".repeat(width + 1)}` : `${"-".repeat(width + 1)}:`)).join("|")}|`;
  return [line(header), divider, ...rows.map(line)].join("\n");
}

function tableFor(engineResults, baseResults, hasAlternative) {
  const header = ["benchmark", "tero ms", "js ms", "ratio"];
  if (hasAlternative) header.push("alt ms", "alt ratio", "alt/tero");
  if (baseResults) header.push("base ratio", "change");
  header.push("tero bytes", "js bytes", "same");
  const rows = Object.entries(engineResults).map(([name, entry]) => {
    if (entry.error) return [name, ...header.slice(1, -1).map(() => "-"), "error"];
    const row = [name, milliseconds(entry.teroMs), milliseconds(entry.jsMs), times(entry.ratio)];
    if (hasAlternative) row.push(milliseconds(entry.altMs), times(entry.altRatio), times(entry.altVersusTero));
    if (baseResults) {
      const base = baseResults[name];
      if (base && !base.error) row.push(times(base.ratio), percent(entry.ratio / base.ratio - 1));
      else row.push("-", "-");
    }
    const same = entry.same && (!hasAlternative || entry.altSame);
    row.push(String(entry.teroBytes), String(entry.jsBytes), same ? "yes" : "NO");
    return row;
  });
  return renderTable(header, rows);
}

function isRegression(entry, baseEntry) {
  if (!baseEntry || baseEntry.error || entry.error) return false;
  return entry.ratio / baseEntry.ratio - 1 > regressionLimit;
}

function regressionsAgainst(results, base) {
  const regressions = [];
  for (const [engine, engineResults] of Object.entries(results)) {
    for (const [name, entry] of Object.entries(engineResults)) {
      const baseEntry = base.results[engine] && base.results[engine][name];
      if (!isRegression(entry, baseEntry)) continue;
      const change = entry.ratio / baseEntry.ratio - 1;
      regressions.push(`${engine} ${name}: ${times(baseEntry.ratio)} -> ${times(entry.ratio)} (${percent(change)})`);
    }
  }
  return regressions;
}

function main() {
  const options = parseOptions(process.argv.slice(2));
  const names = benchmarkNames(options.only);
  if (options.build) {
    const build = run("cargo", ["build", "--release", "--quiet"], { cwd: repositoryRoot, stdio: "inherit" });
    if (build.status !== 0) fail("cargo build --release failed");
  }
  const compilers = [{ label: "tero", binary: path.join(repositoryRoot, "target", "release", "tero") }];
  if (options.alternativeCompiler) compilers.push({ label: "alt", binary: options.alternativeCompiler });
  const outputDirectories = Object.fromEntries(compilers.map((compiler) => [compiler.label, compileAll(compiler, names)]));
  const base = options.comparePath ? JSON.parse(fs.readFileSync(options.comparePath, "utf8")) : null;
  const meta = {
    date: new Date().toISOString(),
    commit: commitOf(repositoryRoot),
    alternativeCompiler: options.alternativeCompiler,
    platform: `${process.platform} ${process.arch}`,
    rounds: options.rounds,
    warmup: options.warmup,
    engines: {},
  };
  const results = {};
  let failed = false;
  const measureEntry = (engine, name, rounds) => {
    const variants = compilers.map((compiler) => ({ label: compiler.label, path: path.join(outputDirectories[compiler.label], `${name}.js`) }));
    variants.push({ label: "js", path: path.join(programsDirectory, `${name}.js`) });
    const measured = measureBenchmark(engine, name, variants, { ...options, rounds });
    if (measured.error) {
      process.stderr.write(`${measured.error}\n`);
      return { error: measured.error };
    }
    const sizes = Object.fromEntries(variants.map((variant) => [variant.label, fs.statSync(variant.path).size]));
    return summarize(measured, sizes);
  };
  for (const engine of options.engines) {
    meta.engines[engine] = engineVersion(engine);
    results[engine] = {};
    for (const name of names) {
      process.stderr.write(`${engine} ${name}\n`);
      const entry = measureEntry(engine, name, options.rounds);
      if (entry.error || !entry.same || entry.altSame === false) failed = true;
      results[engine][name] = entry;
    }
    const baseResults = base && base.results[engine];
    if (baseResults) {
      for (const name of names) {
        const entry = results[engine][name];
        const baseEntry = baseResults[name];
        for (let attempt = 1; attempt <= confirmationAttempts && isRegression(entry, baseEntry); attempt += 1) {
          process.stderr.write(`${engine} ${name} looks ${percent(entry.ratio / baseEntry.ratio - 1)} worse, measuring again\n`);
          const again = measureEntry(engine, name, options.rounds * 2);
          if (!again.error && again.ratio < entry.ratio) results[engine][name] = again;
        }
      }
    }
    process.stdout.write(`\n${engine} ${meta.engines[engine]} (${engineNames[engine]}), commit ${meta.commit}\n\n`);
    process.stdout.write(`${tableFor(results[engine], baseResults, Boolean(options.alternativeCompiler))}\n`);
  }
  if (options.jsonPath) fs.writeFileSync(options.jsonPath, `${JSON.stringify({ meta, results }, null, 2)}\n`);
  if (failed) process.stdout.write("\nsome benchmarks failed or gave different results\n");
  if (base) {
    const regressions = regressionsAgainst(results, base);
    if (regressions.length > 0) {
      process.stdout.write(`\nratios more than ${regressionLimit * 100}% worse than ${path.relative(process.cwd(), options.comparePath)}:\n${regressions.join("\n")}\n`);
      failed = true;
    }
  }
  process.exit(failed ? 1 : 0);
}

main();