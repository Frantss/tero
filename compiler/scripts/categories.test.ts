import { describe, expect, test } from "bun:test";
import {
  categoriesOf,
  discoverTargets,
  tagNames,
  tagsOfUnit,
  expandCategories,
  globToRegExp,
  leavesOf,
  lintFiles,
  loadManifest,
  targetMatches,
} from "./categories.ts";
import { mulberry32, parseFraction, sampleSize, stratified, subset } from "./sample.ts";

const manifest = loadManifest();

describe("the manifest", () => {
  test("covers every test target, web test, chapter and source path", () => {
    const tracked = Bun.spawnSync(["git", "ls-files"], { cwd: "..", stdout: "pipe" }).stdout.toString().split("\n");
    expect(lintFiles(manifest, tracked)).toEqual([]);
  });

  test("names a leaf for every category and no branch twice", () => {
    const leaves = leavesOf(manifest);
    expect(leaves.length).toBeGreaterThan(20);
    for (const leaf of leaves) expect(leaves.filter((other) => other.startsWith(leaf + "."))).toEqual([]);
  });

  test("a branch name selects its leaves and an unknown name is refused", () => {
    const time = expandCategories(manifest, ["time"]);
    expect(time.every((leaf) => leaf.startsWith("time."))).toBe(true);
    expect(time).toContain("time.fields");
    expect(time).toContain("time.arithmetic.core");
    expect(expandCategories(manifest, ["time.arithmetic"])).toEqual(time.filter((leaf) => leaf.startsWith("time.arithmetic.")));
    expect(expandCategories(manifest, ["time.fields"])).toEqual(["time.fields"]);
    expect(expandCategories(manifest, ["matching"])).toEqual(["matching"]);
    expect(() => expandCategories(manifest, ["timee"])).toThrow("unknown category timee");
  });

  test("a test file added to a crate without a line in the manifest is reported", () => {
    const targets = discoverTargets();
    expect(targets).toContain("tero_wasm/frame_shapes");
    const bare = { ...manifest, unit: manifest.unit.filter((entry) => entry.target !== "tero_wasm/frame_shapes") };
    const tracked: string[] = [];
    const problems = lintFiles(bare, tracked);
    expect(problems.some((problem) => problem.startsWith("tero_wasm/frame_shapes has no category"))).toBe(true);
    const untagged = { ...manifest, kind: manifest.kind.filter((entry) => entry.target !== "tero_wasm/frame_shapes") };
    expect(lintFiles(untagged, tracked).some((problem) => problem.startsWith("tero_wasm/frame_shapes has no kind tag"))).toBe(true);
  });
});

describe("kind tags", () => {
  test("the tag set is the owner's nine and every entry uses only those", () => {
    expect(tagNames(manifest)).toEqual(["benchmark", "conformance", "correctness", "diagnostics", "integration", "performance", "regression", "robustness", "soundness"]);
    for (const entry of [...manifest.kind, ...manifest.web, ...manifest.chapter]) {
      expect(entry.tags.length).toBeGreaterThan(0);
      for (const tag of entry.tags) expect(tagNames(manifest)).toContain(tag);
    }
  });

  test("a case takes the tags of every entry that matches its name", () => {
    const tags = tagsOfUnit(manifest, "tero_lexer/lib", ["tests::conformance::a", "tests::names::b"]);
    expect([...tags.get("tests::conformance::a")!]).toEqual(["conformance"]);
    expect([...tags.get("tests::names::b")!].sort()).toEqual(["correctness", "diagnostics"]);
  });

  test("a harvested case is categorised by the folders of compiler/harvest", () => {
    const entry = manifest.unit.find((candidate) => candidate.harvest);
    expect(entry).toBeDefined();
    expect(categoriesOf(entry!).every((category) => leavesOf(manifest).includes(category))).toBe(true);
  });
});

describe("globs", () => {
  test("a star stays inside one path segment and two stars cross them", () => {
    expect(globToRegExp("compiler/crates/*/src/*.rs").test("compiler/crates/tero_rt/src/map.rs")).toBe(true);
    expect(globToRegExp("compiler/crates/*/src/*.rs").test("compiler/crates/tero_rt/src/time/a.rs")).toBe(false);
    expect(globToRegExp("compiler/crates/tero_rt/**").test("compiler/crates/tero_rt/src/time/a.rs")).toBe(true);
    expect(targetMatches("tero_wasm/frame_*", "tero_wasm/frame_pinned")).toBe(true);
    expect(targetMatches("tero_wasm/frame_*", "tero_wasm/time")).toBe(false);
  });
});

describe("sampling", () => {
  const slots = Array.from({ length: 200 }, (_, index) => ({ id: index, leaves: ["a", "b", "c", "d"].filter((_, at) => index % 50 === at || (index > 3 && at === index % 3)) }));
  const keyOf = (slot: { id: number }) => String(slot.id).padStart(4, "0");
  const leaves = ["a", "b", "c", "d"];

  test("the same seed gives the same sample and another seed another", () => {
    const first = stratified(slots, keyOf, leaves, { fraction: 0.05 }, mulberry32(7));
    const again = stratified(slots, keyOf, leaves, { fraction: 0.05 }, mulberry32(7));
    const other = stratified(slots, keyOf, leaves, { fraction: 0.05 }, mulberry32(8));
    expect(again).toEqual(first);
    expect(other).not.toEqual(first);
    expect(first.length).toBe(10);
  });

  test("every leaf gets a test even when the fraction asks for fewer tests than leaves", () => {
    for (const seed of [1, 2, 3, 4, 5]) {
      const chosen = stratified(slots, keyOf, leaves, { fraction: 0.001 }, mulberry32(seed));
      for (const leaf of leaves) expect(chosen.some((slot) => slot.leaves.includes(leaf))).toBe(true);
    }
  });

  test("a fraction of one gives every test, in the order of the seed", () => {
    const all = stratified(slots, keyOf, leaves, { fraction: 1 }, mulberry32(3));
    expect(all.length).toBe(200);
    expect(new Set(all).size).toBe(200);
    expect(all.map(keyOf)).not.toEqual([...all.map(keyOf)].sort());
    expect(stratified(slots, keyOf, leaves, { fraction: 1 }, mulberry32(3))).toEqual(all);
  });

  test("a fraction is a share of the selection and never less than one test", () => {
    expect(sampleSize(200, { fraction: 0.1 })).toBe(20);
    expect(sampleSize(3, { fraction: 0.01 })).toBe(1);
    expect(sampleSize(10, { fraction: 1 })).toBe(10);
  });

  test("a fraction outside 0 to 1, or not a number, is refused with a message", () => {
    expect(parseFraction("0.2")).toBe(0.2);
    expect(parseFraction("1")).toBe(1);
    for (const bad of ["0", "-0.5", "1.5", "20%", "5", "", "abc"]) {
      expect(() => parseFraction(bad)).toThrow("--sample takes a fraction above 0 and at most 1");
    }
  });

  test("a subset of seeds keeps at least one and at most the cap", () => {
    const seeds = Array.from({ length: 2048 }, (_, index) => String(index));
    expect(subset(seeds, 0.0001, mulberry32(1)).length).toBe(1);
    expect(subset(seeds, 0.5, mulberry32(1)).length).toBe(64);
    expect(subset(["x", "y"], 1, mulberry32(1))).toEqual(["x", "y"]);
  });
});
