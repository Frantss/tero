import { existsSync, readFileSync, statSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { type SampleSpec, mulberry32, parseFraction, stratified, subset } from "./sample.ts";
import {
  type Axis,
  type Manifest,
  categoriesOf,
  categoriesOfUnit,
  tagNames,
  tagsOfUnit,
  compilerRoot,
  discoverTargets,
  expandCategories,
  globToRegExp,
  harvestIds,
  leavesOf,
  lintFiles,
  loadManifest,
  repoRoot,
  sampleProgramNames,
  targetMatches,
} from "./categories.ts";

type Options = {
  categories: string[];
  changed: string | null;
  full: boolean;
  release: boolean;
  lint: boolean;
  lintCases: boolean;
  list: boolean;
  timings: boolean;
  sample: SampleSpec | null;
  seed: number | null;
  slow: boolean;
  keepGoing: boolean;
  tags: string[];
  excludeTags: string[];
  byTag: boolean;
  slowOnly: boolean;
};

type Item = {
  id: string;
  kind: "case" | "web" | "chapter";
  crate: string;
  bin: string;
  exe: string;
  name: string;
  leaves: string[];
  tags: string[];
  ignored: boolean;
  slow: boolean;
  axis?: { env: string; values: string[]; spec: Axis };
};

type Binary = { crate: string; bin: string; exe: string };

const usage = [
  "check.sh <category>...             run the named categories (a branch such as time runs time.*)",
  "check.sh --changed [base]          categories touched since base (default feat/compiler), with fmt, clippy and smoke",
  "check.sh --sample <f> [--seed S] <selection>   a random fraction f (above 0, at most 1) of the selection, at least one test per leaf",
  "check.sh --full                    the gate: everything except the slow tier",
  "check.sh --release                 the gate, the slow tier and the benchmarks",
  "check.sh --list                    the categories with their test counts",
  "check.sh --timings [category]...   run each leaf alone and print its wall time",
  "check.sh --lint [--cases]          fail when a test target, case or source path has no category",
  "check.sh --slow <category>...      include the slow tier of the selection",
  "check.sh --slow-only               run only the slow tier (the harvested slow programs included)",
  "check.sh --tag a,b [--exclude-tag c]   select by kind tag (correctness, regression, performance, conformance,",
  "                                   diagnostics, soundness, robustness, integration, benchmark); combines with",
  "                                   categories, --changed and --sample; --tag benchmark runs scripts/bench.sh",
  "check.sh --timings --by-tag         run each tag alone and print its wall time",
].join("\n");

function parseArguments(argv: string[]): Options {
  const options: Options = {
    categories: [],
    changed: null,
    full: false,
    release: false,
    lint: false,
    lintCases: false,
    list: false,
    timings: false,
    sample: null,
    seed: null,
    slow: false,
    keepGoing: false,
    tags: [],
    excludeTags: [],
    byTag: false,
    slowOnly: false,
  };
  for (let at = 0; at < argv.length; at++) {
    const argument = argv[at];
    const next = () => {
      const value = argv[++at];
      if (value === undefined) throw new Error(argument + " needs a value\n" + usage);
      return value;
    };
    if (argument === "--changed") {
      const peek = argv[at + 1];
      options.changed = peek !== undefined && !peek.startsWith("-") && isGitRef(peek) ? (at++, peek) : "feat/compiler";
    } else if (argument === "--full") options.full = true;
    else if (argument === "--release") options.release = true;
    else if (argument === "--lint") options.lint = true;
    else if (argument === "--cases") options.lintCases = true;
    else if (argument === "--list") options.list = true;
    else if (argument === "--timings") options.timings = true;
    else if (argument === "--slow") options.slow = true;
    else if (argument === "--keep-going") options.keepGoing = true;
    else if (argument === "--by-tag") options.byTag = true;
    else if (argument === "--slow-only") options.slowOnly = true;
    else if (argument === "--tag") options.tags.push(...next().split(","));
    else if (argument === "--exclude-tag") options.excludeTags.push(...next().split(","));
    else if (argument === "--seed") options.seed = Number(next()) >>> 0;
    else if (argument === "--sample") options.sample = { fraction: parseFraction(next()) }; else if (argument === "-h" || argument === "--help") {
      console.log(usage);
      process.exit(0);
    } else if (argument.startsWith("-")) throw new Error("unknown option " + argument + "\n" + usage);
    else options.categories.push(argument);
  }
  return options;
}

function isGitRef(text: string): boolean {
  return Bun.spawnSync(["git", "rev-parse", "--verify", "--quiet", text], { cwd: repoRoot }).exitCode === 0;
}

let cargoProfile: string[] = process.env.TERO_PROFILE === "release" ? ["--release"] : [];

function useReleaseBuilds(): void {
  cargoProfile = ["--release"];
}

function run(command: string[], options: { cwd?: string; env?: Record<string, string>; quiet?: boolean } = {}) {
  const started = performance.now();
  const result = Bun.spawnSync(command, {
    cwd: options.cwd ?? compilerRoot,
    env: { ...process.env, CARGO_BUILD_JOBS: process.env.CARGO_BUILD_JOBS ?? "4", ...options.env },
    stdout: "pipe",
    stderr: "pipe",
  });
  return {
    ok: result.exitCode === 0,
    seconds: (performance.now() - started) / 1000,
    output: result.stdout.toString() + result.stderr.toString(),
  };
}

function trackedFiles(): string[] {
  const listed = Bun.spawnSync(["git", "ls-files"], { cwd: repoRoot }).stdout.toString();
  return listed.split("\n").filter((line) => line.length > 0);
}

function buildBinaries(crates: string[]): Binary[] {
  if (crates.length === 0) return [];
  const args = ["cargo", "test", "--no-run", "--message-format=json", ...cargoProfile];
  for (const crate of crates) args.push("-p", crate);
  const started = performance.now();
  const result = Bun.spawnSync(args, {
    cwd: compilerRoot,
    env: { ...process.env, CARGO_BUILD_JOBS: process.env.CARGO_BUILD_JOBS ?? "4" },
    stdout: "pipe",
    stderr: "inherit",
  });
  if (result.exitCode !== 0) {
    process.stderr.write(result.stdout.toString().split("\n").map(renderCompilerMessage).filter(Boolean).join("\n") + "\n");
    throw new Error("the build failed");
  }
  const binaries: Binary[] = [];
  for (const line of result.stdout.toString().split("\n")) {
    if (!line.startsWith("{")) continue;
    const message = JSON.parse(line);
    if (message.reason !== "compiler-artifact" || !message.profile?.test || !message.executable) continue;
    const manifestDirectory: string = message.manifest_path.split("/").slice(-2, -1)[0];
    const kinds: string[] = message.target.kind;
    const bin = kinds.some((kind) => kind === "test") ? message.target.name : kinds.some((kind) => kind === "bin") ? null : "lib";
    if (bin === null) continue;
    binaries.push({ crate: manifestDirectory, bin, exe: message.executable });
  }
  console.log("built tests for " + crates.length + " crate(s) in " + ((performance.now() - started) / 1000).toFixed(1) + "s");
  return binaries;
}

function renderCompilerMessage(line: string): string {
  if (!line.startsWith("{")) return "";
  try {
    const message = JSON.parse(line);
    return message.reason === "compiler-message" ? (message.message?.rendered ?? "") : "";
  } catch {
    return "";
  }
}

function listCases(binary: Binary): { all: string[]; ignored: Set<string> } {
  const cwd = join(compilerRoot, "crates", binary.crate);
  const all = Bun.spawnSync([binary.exe, "--list", "--format", "terse"], { cwd, stdout: "pipe", stderr: "pipe" });
  const ignored = Bun.spawnSync([binary.exe, "--list", "--format", "terse", "--ignored"], { cwd, stdout: "pipe", stderr: "pipe" });
  const names = (text: string) =>
    text
      .split("\n")
      .filter((line) => line.endsWith(": test"))
      .map((line) => line.slice(0, -6));
  return { all: names(all.stdout.toString()), ignored: new Set(names(ignored.stdout.toString())) };
}

function axisValues(axis: Axis, leaves: string[], slowTier: boolean): string[] {
  if (axis.per_leaf === "harvest") {
    return leaves.flatMap((leaf) => harvestIds(leaf, slowTier ? "slow" : "fast"));
  }
  const spec = axis.values ?? "";
  const seeds = /^seeds (\d+)\.\.(\d+)$/.exec(spec);
  if (seeds) {
    const values: string[] = [];
    for (let seed = Number(seeds[1]); seed < Number(seeds[2]); seed++) values.push(String(seed));
    return values;
  }
  if (spec === "programs") return sampleProgramNames();
  throw new Error("unknown axis values " + spec);
}

function crateOf(entryTarget: string, discovered: string[]): string[] {
  return discovered.filter((target) => targetMatches(entryTarget, target)).map((target) => target.split("/")[0]);
}

type Filter = { tags: string[]; excludeTags: string[] };
type Plan = { items: Item[]; web: { file: string; leaves: string[]; tags: string[] }[]; chapters: { file: string; leaves: string[]; tags: string[] }[]; crates: string[] };

function tagOk(tags: string[], filter: Filter): boolean {
  if (filter.tags.length > 0 && !tags.some((tag) => filter.tags.includes(tag))) return false;
  return !tags.some((tag) => filter.excludeTags.includes(tag));
}

function plan(manifest: Manifest, leaves: string[], options: { slow: boolean; withSmoke: boolean } & Partial<Filter>): Plan {
  const filter: Filter = { tags: options.tags ?? [], excludeTags: options.excludeTags ?? [] };
  const wanted = new Set(leaves);
  const discovered = discoverTargets();
  const items: Item[] = [];
  const crates = new Set<string>();
  const entries = manifest.unit.filter((entry) => categoriesOf(entry).some((category) => wanted.has(category)));
  const smokeTargets = options.withSmoke ? manifest.smoke.cases : [];
  const targets = new Set<string>();
  for (const entry of entries) {
    discovered.filter((target) => targetMatches(entry.target, target)).forEach((target) => targets.add(target));
  }
  for (const smoke of smokeTargets) {
    discovered.filter((target) => targetMatches(smoke.target, target)).forEach((target) => targets.add(target));
  }
  targets.forEach((target) => crates.add(target.split("/")[0]));
  const binaries = buildBinaries([...crates].sort());
  const slowSet = new Set(manifest.slow.map((entry) => entry.target + " " + entry.case));
  for (const target of [...targets].sort()) {
    const [crate, bin] = target.split("/");
    const binary = binaries.find((candidate) => candidate.crate === crate && candidate.bin === bin);
    if (!binary) throw new Error("no test binary built for " + target);
    const { all, ignored } = listCases(binary);
    const categories = categoriesOfUnit(manifest, target, all);
    const kinds = tagsOfUnit(manifest, target, all);
    for (const name of all) {
      const owned = [...(categories.get(name) ?? [])];
      const tags = [...(kinds.get(name) ?? [])];
      const chosen = owned.filter((category) => wanted.has(category));
      const smoke = smokeTargets.some(
        (candidate) => targetMatches(candidate.target, target) && (candidate.cases === undefined || new RegExp(candidate.cases).test(name)),
      );
      if (chosen.length === 0 && !smoke) continue;
      if (!smoke && !tagOk(tags, filter)) continue;
      const slow = slowSet.has(target + " " + name);
      if (ignored.has(name) && !slow) continue;
      if (slow && !options.slow) continue;
      const axisSpec = manifest.axis.find(
        (axis) => targetMatches(axis.target, target) && new RegExp(axis.cases).test(name),
      );
      const item: Item = {
        id: target + " " + name,
        kind: "case",
        crate,
        bin,
        exe: binary.exe,
        name,
        leaves: chosen.length > 0 ? chosen : ["smoke"],
        tags,
        ignored: ignored.has(name),
        slow,
      };
      if (axisSpec) {
        const values = axisValues(axisSpec, chosen, slow);
        if (axisSpec.per_leaf && values.length === 0) continue;
        item.axis = { env: axisSpec.env, values, spec: axisSpec };
      }
      items.push(item);
    }
  }
  const webEntries = manifest.web.filter((entry) => entry.categories.some((category) => wanted.has(category)) && tagOk(entry.tags, filter));
  const chapterEntries = manifest.chapter.filter((entry) => entry.categories.some((category) => wanted.has(category)) && tagOk(entry.tags, filter));
  return {
    items,
    web: webEntries.map((entry) => ({ file: entry.file, leaves: entry.categories.filter((c) => wanted.has(c)), tags: entry.tags })),
    chapters: chapterEntries.map((entry) => ({ file: entry.file, leaves: entry.categories.filter((c) => wanted.has(c)), tags: entry.tags })),
    crates: [...crates].sort(),
  };
}

function applySample(selected: Plan, leaves: string[], spec: SampleSpec, random: () => number): Plan {
  type Slot = { kind: "item"; item: Item; leaves: string[] } | { kind: "web"; file: string; leaves: string[]; tags: string[] } | { kind: "chapter"; file: string; leaves: string[]; tags: string[] };
  const slots: Slot[] = [
    ...selected.items.map((item) => ({ kind: "item" as const, item, leaves: item.leaves })),
    ...selected.web.map((entry) => ({ kind: "web" as const, file: entry.file, leaves: entry.leaves, tags: entry.tags })),
    ...selected.chapters.map((entry) => ({ kind: "chapter" as const, file: entry.file, leaves: entry.leaves, tags: entry.tags })),
  ];
  const keyOf = (slot: Slot) => (slot.kind === "item" ? slot.item.id : slot.kind + " " + slot.file);
  const fraction = spec.fraction;
  const items: Item[] = [];
  const web: Plan["web"] = [];
  const chapters: Plan["chapters"] = [];
  for (const slot of stratified(slots, keyOf, leaves, spec, random)) {
    if (slot.kind === "web") web.push({ file: slot.file, leaves: slot.leaves, tags: slot.tags });
    else if (slot.kind === "chapter") chapters.push({ file: slot.file, leaves: slot.leaves, tags: slot.tags });
    else if (slot.item.axis) items.push({ ...slot.item, axis: { ...slot.item.axis, values: subset(slot.item.axis.values, fraction, random) } });
    else items.push(slot.item);
  }
  return { items, web, chapters, crates: selected.crates };
}

function parseFailures(output: string): string[] {
  const names: string[] = [];
  for (const match of output.matchAll(/^test (\S+) \.\.\. FAILED$/gm)) names.push(match[1]);
  return names;
}

function rerunCommand(item: { crate: string; bin: string }, names: string[], env?: { name: string; value: string }): string {
  const target = item.bin === "lib" ? "--lib" : "--test " + item.bin;
  const prefix = env ? env.name + "=" + env.value + " " : "";
  return prefix + "cargo test -p " + item.crate + " " + target + " -- --exact " + names.join(" ");
}

type Outcome = { label: string; seconds: number; tests: number; ok: boolean; rerun?: string; output?: string };

function executeCases(selected: Plan, tier: "fast" | "slow"): Outcome[] {
  const outcomes: Outcome[] = [];
  const byExe = new Map<string, Item[]>();
  for (const item of selected.items) {
    const list = byExe.get(item.exe) ?? [];
    list.push(item);
    byExe.set(item.exe, list);
  }
  for (const [exe, list] of byExe) {
    const first = list[0];
    const cwd = join(compilerRoot, "crates", first.crate);
    const plain = list.filter((item) => !item.axis && !(item.slow && tier === "slow" && false));
    const slowPlain = plain.filter((item) => item.slow);
    const fastPlain = plain.filter((item) => !item.slow);
    const batches: { items: Item[]; env: Record<string, string>; args: string[]; label: string; envText?: { name: string; value: string } }[] = [];
    if (fastPlain.length > 0) batches.push({ items: fastPlain, env: {}, args: [], label: first.crate + "/" + first.bin });
    if (slowPlain.length > 0) batches.push({ items: slowPlain, env: {}, args: ["--ignored"], label: first.crate + "/" + first.bin + " (slow)" });
    for (const item of list.filter((entry) => entry.axis)) {
      const axis = item.axis!;
      const value = axis.values.join(",");
      batches.push({
        items: [item],
        env: { [axis.env]: value },
        args: item.slow ? ["--ignored"] : [],
        label: first.crate + "/" + first.bin + " " + item.name + " [" + axis.env + " x" + axis.values.length + "]",
        envText: { name: axis.env, value },
      });
    }
    for (const batch of batches) {
      const started = performance.now();
      const names = batch.items.map((item) => item.name);
      const everyCase = !batch.items.some((item) => item.axis) && batch.args.length === 0 && wholeBinary(exe, batch.items);
      const args = everyCase ? ["--test-threads=" + (process.env.TERO_TEST_THREADS ?? "10")] : ["--exact", ...batch.args, ...names];
      const result = Bun.spawnSync([exe, ...args], {
        cwd,
        env: { ...process.env, CARGO_BUILD_JOBS: process.env.CARGO_BUILD_JOBS ?? "4", ...batch.env },
        stdout: "pipe",
        stderr: "pipe",
      });
      const seconds = (performance.now() - started) / 1000;
      const output = result.stdout.toString() + result.stderr.toString();
      const ok = result.exitCode === 0;
      const outcome: Outcome = { label: batch.label, seconds, tests: names.length, ok };
      if (!ok) {
        const failed = parseFailures(output);
        outcome.output = output;
        const failedNames = failed.length > 0 ? failed : names;
        let env = batch.envText;
        if (env && batch.items[0].axis) {
          const named = batch.items[0].axis.values.filter((value) => new RegExp("(^|[^\\w/])" + value.replace(/[.*+?^$()|[\]\\]/g, "\\$&") + "([^\\w]|$)").test(output));
          if (named.length > 0) env = { name: env.name, value: named.slice(0, 1).join(",") };
        }
        outcome.rerun = rerunCommand(batch.items[0], failedNames, env) + (batch.args.includes("--ignored") ? " --ignored" : "");
      }
      outcomes.push(outcome);
    }
  }
  return outcomes;
}

const wholeCache = new Map<string, string[]>();
function wholeBinary(exe: string, items: Item[]): boolean {
  const first = items[0];
  let cases = wholeCache.get(exe);
  if (!cases) {
    const listed = listCases({ crate: first.crate, bin: first.bin, exe });
    cases = listed.all.filter((name) => !listed.ignored.has(name));
    wholeCache.set(exe, cases);
  }
  const chosen = new Set(items.map((item) => item.name));
  return cases.length === chosen.size && cases.every((name) => chosen.has(name));
}

function prepareWeb(): void {
  const web = join(compilerRoot, "web");
  if (!existsSync(join(web, "node_modules"))) {
    const installed = run(["bun", "install", "--frozen-lockfile"], { cwd: web });
    if (!installed.ok) throw new Error("bun install failed\n" + installed.output);
  }
  if (!existsSync(join(web, "example/node_modules/@tero"))) {
    run(["rm", "-rf", "example/node_modules"], { cwd: web });
    const installed = run(["bun", "install", "--cwd", "example", "--frozen-lockfile"], { cwd: web });
    if (!installed.ok) throw new Error("bun install in example failed\n" + installed.output);
  }
  const wasm = join(web, "dist/tero_compiler.wasm");
  let stale = !existsSync(wasm) || !existsSync(join(web, "dist/tero_rt.wasm"));
  if (!stale) {
    const built = statSync(wasm).mtimeMs;
    stale = newestSource(join(compilerRoot, "crates")) > built;
  }
  if (stale) {
    const fixture = run(["cargo", "run", "-q", "-p", "tero_wasm", "--example", "clock_fixture"]);
    if (!fixture.ok) throw new Error("clock_fixture failed\n" + fixture.output);
    const built = run(["sh", "scripts/build-wasm.sh"], { cwd: web });
    if (!built.ok) throw new Error("the wasm build failed\n" + built.output);
  }
}

function newestSource(folder: string): number {
  let newest = 0;
  for (const entry of readdirSync(folder, { withFileTypes: true })) {
    if (entry.name === "target") continue;
    const path = join(folder, entry.name);
    if (entry.isDirectory()) newest = Math.max(newest, newestSource(path));
    else if (/\.(rs|tero|toml)$/.test(entry.name) && !path.includes("/tests/")) newest = Math.max(newest, statSync(path).mtimeMs);
  }
  return newest;
}

function executeWeb(selected: Plan, browserRequired = true): Outcome[] {
  if (!browserRequired && !process.env.TERO_BROWSER) {
    selected = { ...selected, web: selected.web.filter((entry) => entry.file !== "browser.test.ts") };
    console.log("skipping the browser test: set TERO_BROWSER to an installed Chromium to run it");
  }
  if (selected.web.length === 0) return [];
  const web = join(compilerRoot, "web");
  const outcomes: Outcome[] = [];
  const needsBrowser = selected.web.some((entry) => entry.file === "browser.test.ts");
  if (needsBrowser && !process.env.TERO_BROWSER) {
    return [{ label: "web/test/browser.test.ts", seconds: 0, tests: 1, ok: false, output: "the browser test needs TERO_BROWSER set to an installed Chromium" }];
  }
  prepareWeb();
  if (needsBrowser) {
    const built = run(["bun", "run", "build:example"], { cwd: web });
    if (!built.ok) return [{ label: "web build:example", seconds: built.seconds, tests: 1, ok: false, output: built.output }];
  }
  const checked = run(["bun", "run", "check"], { cwd: web });
  outcomes.push({ label: "web tsc", seconds: checked.seconds, tests: 1, ok: checked.ok, output: checked.output, rerun: "cd compiler/web && bun run check" });
  for (const entry of selected.web) {
    const result = run(["bun", "test", "test/" + entry.file], { cwd: web });
    outcomes.push({
      label: "web/test/" + entry.file,
      seconds: result.seconds,
      tests: 1,
      ok: result.ok,
      output: result.output,
      rerun: "cd compiler/web && bun test test/" + entry.file,
    });
  }
  return outcomes;
}

function executeChapters(selected: Plan): Outcome[] {
  if (selected.chapters.length === 0) return [];
  const args = ["cargo", "run", "-q", ...cargoProfile, "-p", "tero_conformance", "--"];
  for (const entry of selected.chapters) args.push("--chapter", entry.file);
  const result = run(args);
  return [
    {
      label: "conformance chapters x" + selected.chapters.length,
      seconds: result.seconds,
      tests: selected.chapters.length,
      ok: result.ok,
      output: result.output,
      rerun: "cd compiler && cargo run -q -p tero_conformance -- " + selected.chapters.map((entry) => "--chapter " + entry.file).join(" "),
    },
  ];
}

function report(outcomes: Outcome[]): boolean {
  let failed = false;
  for (const outcome of outcomes) {
    console.log((outcome.ok ? "ok    " : "FAIL  ") + outcome.label + "  " + outcome.tests + " test(s)  " + outcome.seconds.toFixed(1) + "s");
    if (!outcome.ok) {
      failed = true;
      const text = outcome.output ?? "";
      console.log(text.length > 6000 ? "...\n" + text.slice(-6000) : text);
      if (outcome.rerun) console.log("rerun: " + outcome.rerun);
    }
  }
  return !failed;
}

function changedPaths(base: string): string[] {
  const mergeBase = Bun.spawnSync(["git", "merge-base", base, "HEAD"], { cwd: repoRoot }).stdout.toString().trim() || base;
  const diff = Bun.spawnSync(["git", "diff", "--name-only", mergeBase], { cwd: repoRoot }).stdout.toString();
  const untracked = Bun.spawnSync(["git", "ls-files", "--others", "--exclude-standard"], { cwd: repoRoot }).stdout.toString();
  return [...new Set((diff + untracked).split("\n").filter((line) => line.length > 0))].sort();
}

function categoriesForPaths(manifest: Manifest, paths: string[]): { leaves: Set<string>; crates: Set<string>; workspace: boolean; unknown: string[] } {
  const leaves = new Set<string>();
  const crates = new Set<string>();
  const unknown: string[] = [];
  let workspace = false;
  const discovered = discoverTargets();
  for (const path of paths) {
    let known = false;
    const crate = /^compiler\/crates\/([^/]+)\//.exec(path)?.[1];
    if (crate) crates.add(crate);
    if (path === "compiler/Cargo.toml" || path === "compiler/Cargo.lock" || path === "compiler/rust-toolchain.toml") {
      workspace = true;
      known = true;
    }
    for (const entry of manifest.path) {
      if (globToRegExp(entry.glob).test(path)) {
        expandCategories(manifest, entry.categories).forEach((category) => leaves.add(category));
        known = true;
      }
    }
    const test = /^compiler\/crates\/([^/]+)\/tests\/(.+)$/.exec(path);
    if (test) {
      known = true;
      const stem = test[2].includes("/") ? null : test[2].replace(/\.rs$/, "");
      for (const target of discovered.filter((candidate) => candidate.startsWith(test[1] + "/") && candidate !== test[1] + "/lib")) {
        if (stem !== null && target !== test[1] + "/" + stem) continue;
        for (const names of categoriesOfUnit(manifest, target, null).values()) names.forEach((category) => leaves.add(category));
      }
    }
    const harvest = /^compiler\/harvest\/([^/]+)\//.exec(path);
    if (harvest) {
      leaves.add(harvest[1]);
      known = true;
    }
    if (/^compiler\/programs\//.test(path)) {
      manifest.programs.categories.forEach((category) => leaves.add(category));
      known = true;
    }
    const web = /^compiler\/web\/test\/(.+)$/.exec(path);
    if (web) {
      known = true;
      const entry = manifest.web.find((candidate) => candidate.file === web[1]);
      const matched = entry ? [entry] : manifest.web;
      matched.forEach((candidate) => candidate.categories.forEach((category) => leaves.add(category)));
    }
    const chapter = /^spec\/reference\/(\d\d-[^/]+)\.md$/.exec(path);
    if (chapter) {
      known = true;
      manifest.chapter.filter((candidate) => candidate.file === chapter[1]).forEach((candidate) => candidate.categories.forEach((category) => leaves.add(category)));
    }
    if (/^compiler\/(conformance|scripts|tests|bench)\//.test(path) || /^compiler\/[A-Z]+\.md$/.test(path) || !path.startsWith("compiler/") && !path.startsWith("spec/")) known = true;
    if (/^compiler\/conformance\//.test(path)) {
      leavesOf(manifest).filter((leaf) => leaf.startsWith("conformance.")).forEach((leaf) => leaves.add(leaf));
    }
    if (!known) unknown.push(path);
  }
  return { leaves, crates, workspace, unknown };
}

function formatAndClippy(crates: Set<string>, workspace: boolean): Outcome[] {
  const outcomes: Outcome[] = [];
  const format = run(["cargo", "fmt", "--check"]);
  outcomes.push({ label: "cargo fmt --check", seconds: format.seconds, tests: 1, ok: format.ok, output: format.output, rerun: "cd compiler && cargo fmt" });
  if (workspace || crates.size > 0) {
    const args = ["cargo", "clippy", ...cargoProfile, "--all-targets"];
    if (!workspace) for (const crate of [...crates].sort()) args.push("-p", crate);
    args.push("--", "-D", "warnings");
    const clippy = run(args);
    outcomes.push({ label: "clippy " + (workspace ? "workspace" : [...crates].sort().join(" ")), seconds: clippy.seconds, tests: 1, ok: clippy.ok, output: clippy.output, rerun: "cd compiler && " + args.slice(0, -3).join(" ") + " -- -D warnings" });
  }
  return outcomes;
}

function lintManifest(manifest: Manifest, withCases: boolean): string[] {
  const problems = lintFiles(manifest, trackedFiles());
  if (!withCases) return problems;
  const discovered = discoverTargets();
  const binaries = buildBinaries([...new Set(discovered.map((target) => target.split("/")[0]))].sort());
  const blocked = new Set(manifest.blocked.map((entry) => entry.target + " " + entry.case));
  const slow = new Set(manifest.slow.map((entry) => entry.target + " " + entry.case));
  const entryHits = new Map<number, number>();
  const kindHits = new Map<number, number>();
  for (const target of discovered) {
    const [crate, bin] = target.split("/");
    const binary = binaries.find((candidate) => candidate.crate === crate && candidate.bin === bin);
    if (!binary) {
      problems.push(target + " has no test binary");
      continue;
    }
    const { all, ignored } = listCases(binary);
    const categories = categoriesOfUnit(manifest, target, all);
    const kinds = tagsOfUnit(manifest, target, all);
    for (const name of all) {
      if (!categories.get(name) || categories.get(name)!.size === 0) problems.push(target + " " + name + " has no category");
      if (!kinds.get(name) || kinds.get(name)!.size === 0) problems.push(target + " " + name + " has no kind tag");
      const key = target + " " + name;
      if (ignored.has(name) && !blocked.has(key) && !slow.has(key)) problems.push(key + " is ignored but listed neither as slow nor as blocked");
      if (!ignored.has(name) && (blocked.has(key) || slow.has(key))) problems.push(key + " is listed as slow or blocked but not ignored");
    }
    manifest.unit.forEach((entry, index) => {
      if (!targetMatches(entry.target, target) || entry.cases === undefined) return;
      const pattern = new RegExp(entry.cases);
      if (all.some((name) => pattern.test(name))) entryHits.set(index, (entryHits.get(index) ?? 0) + 1);
    });
    manifest.kind.forEach((entry, index) => {
      if (!targetMatches(entry.target, target) || entry.cases === undefined) return;
      const pattern = new RegExp(entry.cases);
      if (all.some((name) => pattern.test(name))) kindHits.set(index, (kindHits.get(index) ?? 0) + 1);
    });
    for (const axis of manifest.axis) {
      if (!targetMatches(axis.target, target)) continue;
      const pattern = new RegExp(axis.cases);
      if (!all.some((name) => pattern.test(name))) problems.push("axis " + axis.target + " " + axis.cases + " matches no case");
    }
    for (const entry of [...manifest.slow, ...manifest.blocked]) {
      if (entry.target === target && !all.includes(entry.case)) problems.push(entry.target + " " + entry.case + " is not a test case");
    }
  }
  manifest.unit.forEach((entry, index) => {
    if (entry.cases !== undefined && !entryHits.has(index)) problems.push("unit " + entry.target + " cases " + entry.cases + " matches no case");
  });
  manifest.kind.forEach((entry, index) => {
    if (entry.cases !== undefined && !kindHits.has(index)) problems.push("kind " + entry.target + " cases " + entry.cases + " matches no case");
  });
  return problems;
}

function printCounts(manifest: Manifest, leaves: string[]): void {
  const selected = plan(manifest, leaves, { slow: true, withSmoke: false });
  const counts = new Map<string, number>();
  const tagCounts = new Map<string, number>();
  const count = (names: string[], tags: string[], weight = 1) => {
    for (const leaf of names) counts.set(leaf, (counts.get(leaf) ?? 0) + weight);
    for (const tag of tags) tagCounts.set(tag, (tagCounts.get(tag) ?? 0) + weight);
  };
  for (const item of selected.items) {
    if (item.axis?.spec.per_leaf) {
      for (const leaf of item.leaves) {
        const programs = item.axis.values.filter((value) => value.startsWith(leaf + "/")).length;
        count([leaf], item.tags, programs);
      }
    } else count(item.leaves, item.tags);
  }
  for (const entry of selected.web) count(entry.leaves, entry.tags);
  for (const entry of selected.chapters) count(entry.leaves, entry.tags);
  for (const leaf of leaves) console.log(leaf.padEnd(42) + String(counts.get(leaf) ?? 0).padStart(5) + "  " + manifest.category[leaf].about);
  console.log("");
  for (const tag of tagNames(manifest)) console.log(tag.padEnd(42) + String(tagCounts.get(tag) ?? 0).padStart(5) + "  " + manifest.tag[tag].about);
}

async function main(): Promise<number> {
  const options = parseArguments(process.argv.slice(2));
  if (options.slow) useReleaseBuilds();
  const manifest = loadManifest();
  const leaves = leavesOf(manifest);

  if (options.lint) {
    const problems = lintManifest(manifest, options.lintCases);
    if (problems.length > 0) {
      console.log(problems.join("\n"));
      console.log(problems.length + " problem(s) in compiler/tests/categories.toml");
      return 1;
    }
    console.log("categories.toml covers every test target" + (options.lintCases ? " and case" : ""));
    return 0;
  }
  if (options.list) {
    printCounts(manifest, leaves);
    return 0;
  }
  if (options.slowOnly) {
    useReleaseBuilds();
    const selected = plan(manifest, leaves, { slow: true, withSmoke: false });
    const slowOnly: Plan = { ...selected, items: selected.items.filter((item) => item.slow), web: [], chapters: [] };
    console.log("slow tier: " + slowOnly.items.length + " test(s)");
    return report(executeCases(slowOnly, "slow")) ? 0 : 1;
  }
  if (options.full || options.release) {
    const problems = lintManifest(manifest, false);
    if (problems.length > 0) {
      console.log(problems.join("\n"));
      return 1;
    }
    const gate = Bun.spawnSync(["sh", join(compilerRoot, "scripts/gate.sh")], { stdio: ["inherit", "inherit", "inherit"] });
    if (gate.exitCode !== 0 || !options.release) return gate.exitCode ?? 1;
    console.log("\n== Slow tier (release builds)");
    useReleaseBuilds();
    const selected = plan(manifest, leaves, { slow: true, withSmoke: false });
    const slowOnly: Plan = { ...selected, items: selected.items.filter((item) => item.slow), web: [], chapters: [] };
    const ok = report(executeCases(slowOnly, "slow"));
    if (!ok) return 1;
    console.log("\n== Benchmarks");
    const bench = Bun.spawnSync(["sh", join(compilerRoot, "scripts/bench.sh")], { stdio: ["inherit", "inherit", "inherit"] });
    return bench.exitCode ?? 1;
  }

  const problems = lintFiles(manifest, trackedFiles());
  if (problems.length > 0) {
    console.log(problems.join("\n"));
    return 1;
  }
  const known = tagNames(manifest);
  for (const tag of [...options.tags, ...options.excludeTags]) {
    if (!known.includes(tag)) throw new Error("unknown tag " + tag + "; known: " + known.join(", "));
  }
  const browserRequired = options.categories.some((name) => "web-host.browser" === name || "web-host.browser".startsWith(name + "."));
  const wantsBenchmark = options.tags.includes("benchmark");
  const testTags = options.tags.filter((tag) => tag !== "benchmark");
  const runTests = !wantsBenchmark || testTags.length > 0;
  const filter: Filter = { tags: testTags, excludeTags: options.excludeTags };

  let chosen: string[];
  let withSmoke = false;
  if (options.changed !== null) {
    const paths = changedPaths(options.changed);
    const found = categoriesForPaths(manifest, paths);
    chosen = [...found.leaves].sort();
    withSmoke = runTests;
    console.log("changed since " + options.changed + ": " + paths.length + " path(s); categories: " + (chosen.join(", ") || "none"));
    if (found.unknown.length > 0) console.log("paths mapped to no category (add [[path]]): " + found.unknown.join(", "));
    if (runTests && !report(formatAndClippy(found.crates, found.workspace))) return 1;
  } else if (options.categories.length > 0) {
    chosen = expandCategories(manifest, options.categories);
  } else if (options.tags.length > 0 || options.excludeTags.length > 0 || options.byTag) {
    chosen = leaves;
  } else {
    console.log(usage);
    return 2;
  }
  if (options.timings) {
    const table: string[] = [];
    const rows: { name: string; leaves: string[]; filter: Filter }[] = options.byTag
      ? (options.tags.length > 0 ? options.tags : known).filter((tag) => tag !== "benchmark").map((tag) => ({ name: tag, leaves: chosen, filter: { tags: [tag], excludeTags: options.excludeTags } }))
      : chosen.map((leaf) => ({ name: leaf, leaves: [leaf], filter }));
    for (const row of rows) {
      const selected = plan(manifest, row.leaves, { slow: options.slow, withSmoke: false, ...row.filter });
      const started = performance.now();
      const outcomes = [...executeCases(selected, "fast"), ...executeWeb(selected, browserRequired), ...executeChapters(selected)];
      const seconds = (performance.now() - started) / 1000;
      const count = countUnits(selected);
      table.push(row.name.padEnd(42) + String(count).padStart(5) + "  " + seconds.toFixed(1).padStart(7) + "s" + (outcomes.every((o) => o.ok) ? "" : "  FAILED"));
    }
    console.log(table.join("\n"));
    return 0;
  }

  const started = performance.now();
  let ok = true;
  if (runTests) {
    let selected = plan(manifest, chosen, { slow: options.slow, withSmoke, ...filter });
    if (options.sample) {
      const seed = options.seed ?? Math.floor(Math.random() * 2 ** 32);
      console.log("sample seed: " + seed + "   rerun the same sample: check.sh " + describeSample(options, seed));
      selected = applySample(selected, chosen, options.sample, mulberry32(seed));
    }
    const total = countUnits(selected);
    console.log("running " + total + " test unit(s) of " + chosen.length + " categor" + (chosen.length === 1 ? "y" : "ies"));
    ok = report([...executeCases(selected, options.slow ? "slow" : "fast"), ...executeWeb(selected, browserRequired), ...executeChapters(selected)]);
  }
  if (ok && wantsBenchmark) {
    console.log("\n== Benchmarks");
    const names = options.categories.length > 0 ? options.categories : options.changed !== null ? chosen : [];
    const bench = Bun.spawnSync(["sh", join(compilerRoot, "scripts/bench.sh"), ...names], { stdio: ["inherit", "inherit", "inherit"] });
    ok = bench.exitCode === 0;
  }
  console.log((ok ? "passed" : "FAILED") + " in " + ((performance.now() - started) / 1000).toFixed(1) + "s");
  return ok ? 0 : 1;
}

function countUnits(selected: Plan): number {
  let total = selected.web.length + selected.chapters.length;
  for (const item of selected.items) total += item.axis?.spec.per_leaf ? item.axis.values.length : 1;
  return total;
}

function describeSample(options: Options, seed: number): string {
  const amount = String(options.sample!.fraction);
  const selection = options.changed !== null ? "--changed " + options.changed : options.categories.join(" ");
  const tags = (options.tags.length > 0 ? " --tag " + options.tags.join(",") : "") + (options.excludeTags.length > 0 ? " --exclude-tag " + options.excludeTags.join(",") : "");
  return "--sample " + amount + " --seed " + seed + " " + selection + tags;
}

try {
  process.exit(await main());
} catch (error) {
  console.error(error instanceof Error ? error.message : String(error));
  process.exit(2);
}
