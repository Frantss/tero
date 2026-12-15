import { readFileSync, readdirSync, existsSync } from "node:fs";
import { join } from "node:path";

export const compilerRoot = join(import.meta.dir, "..");
export const repoRoot = join(compilerRoot, "..");

export type Entry = { target: string; cases?: string; categories?: string[]; harvest?: boolean };
export type Kind = { target: string; cases?: string; tags: string[] };
export type Axis = {
  target: string;
  cases: string;
  env: string;
  values?: string;
  per_leaf?: string;
};
export type Manifest = {
  category: Record<string, { about: string }>;
  smoke: { cases: { target: string; cases?: string }[] };
  unit: Entry[];
  tag: Record<string, { about: string }>;
  kind: Kind[];
  web: { file: string; categories: string[]; tags: string[] }[];
  chapter: { file: string; categories: string[]; tags: string[] }[];
  path: { glob: string; categories: string[] }[];
  axis: Axis[];
  slow: { target: string; case: string }[];
  blocked: { target: string; case: string }[];
  programs: { dir: string; categories: string[]; tags: string[]; ignore_chapters: string[] };
  harvest: { dir: string; tags: string[] };
};

export function loadManifest(): Manifest {
  const text = readFileSync(join(compilerRoot, "tests/categories.toml"), "utf8");
  const raw = Bun.TOML.parse(text) as Partial<Manifest>;
  return {
    category: raw.category ?? {},
    tag: raw.tag ?? {},
    kind: raw.kind ?? [],
    smoke: raw.smoke ?? { cases: [] },
    unit: raw.unit ?? [],
    web: raw.web ?? [],
    chapter: raw.chapter ?? [],
    path: raw.path ?? [],
    axis: raw.axis ?? [],
    slow: raw.slow ?? [],
    blocked: raw.blocked ?? [],
    programs: raw.programs ?? { dir: "programs", categories: ["programs"], tags: [], ignore_chapters: [] },
    harvest: raw.harvest ?? { dir: "harvest", tags: [] },
  };
}

export function leavesOf(manifest: Manifest): string[] {
  return Object.keys(manifest.category).sort();
}

export function expandCategories(manifest: Manifest, names: string[]): string[] {
  const leaves = leavesOf(manifest);
  const chosen = new Set<string>();
  for (const name of names) {
    const hits = leaves.filter((leaf) => leaf === name || leaf.startsWith(name + "."));
    if (hits.length === 0) {
      throw new Error("unknown category " + name + "; known: " + leaves.join(", "));
    }
    hits.forEach((leaf) => chosen.add(leaf));
  }
  return [...chosen].sort();
}

export function globToRegExp(pattern: string): RegExp {
  let source = "";
  for (let at = 0; at < pattern.length; at++) {
    const c = pattern[at];
    if (c === "*" && pattern[at + 1] === "*") {
      source += ".*";
      at++;
      if (pattern[at + 1] === "/") at++;
    } else if (c === "*") {
      source += "[^/]*";
    } else if (c === "?") {
      source += "[^/]";
    } else {
      source += c.replace(/[.+^${}()|[\]\\]/g, "\\$&");
    }
  }
  return new RegExp("^" + source + "$");
}

export function targetMatches(pattern: string, id: string): boolean {
  return globToRegExp(pattern).test(id);
}

export function discoverTargets(): string[] {
  const targets: string[] = [];
  const crates = join(compilerRoot, "crates");
  for (const crate of readdirSync(crates).sort()) {
    const tests = join(crates, crate, "tests");
    if (existsSync(tests)) {
      for (const file of readdirSync(tests).sort()) {
        if (file.endsWith(".rs")) targets.push(crate + "/" + file.slice(0, -3));
      }
    }
    if (hasUnitTests(join(crates, crate, "src"))) targets.push(crate + "/lib");
  }
  return targets;
}

function hasUnitTests(folder: string): boolean {
  if (!existsSync(folder)) return false;
  for (const entry of readdirSync(folder, { withFileTypes: true })) {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) {
      if (hasUnitTests(path)) return true;
    } else if (entry.name.endsWith(".rs") && readFileSync(path, "utf8").includes("#[cfg(test)]")) {
      return true;
    }
  }
  return false;
}

export function listDirectories(path: string): string[] {
  if (!existsSync(path)) return [];
  return readdirSync(path, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort();
}

export function sampleProgramNames(): string[] {
  return listDirectories(join(compilerRoot, "programs"));
}

export function harvestIds(leaf: string, tier: "fast" | "slow"): string[] {
  const folder = join(compilerRoot, "harvest", leaf, tier === "slow" ? "slow" : "");
  if (!existsSync(folder)) return [];
  return readdirSync(folder, { withFileTypes: true })
    .filter((entry) => entry.name !== "slow" && (entry.isDirectory() || entry.name.endsWith(".tero")))
    .map((entry) => leaf + "/" + (tier === "slow" ? "slow/" : "") + entry.name.replace(/\.tero$/, ""))
    .sort();
}

export function chapterFiles(): string[] {
  return readdirSync(join(repoRoot, "spec/reference"))
    .filter((name) => /^\d\d-.*\.md$/.test(name))
    .map((name) => name.slice(0, -3))
    .sort();
}

export function webTestFiles(): string[] {
  return readdirSync(join(compilerRoot, "web/test"))
    .filter((name) => name.endsWith(".test.ts"))
    .sort();
}

export function tagNames(manifest: Manifest): string[] {
  return Object.keys(manifest.tag).sort();
}

export function tagsOfUnit(manifest: Manifest, target: string, cases: string[]): Map<string, Set<string>> {
  const result = new Map<string, Set<string>>();
  for (const entry of manifest.kind) {
    if (!targetMatches(entry.target, target)) continue;
    const pattern = entry.cases === undefined ? null : new RegExp(entry.cases);
    for (const name of cases) {
      if (pattern && !pattern.test(name)) continue;
      const set = result.get(name) ?? new Set<string>();
      entry.tags.forEach((tag) => set.add(tag));
      result.set(name, set);
    }
  }
  return result;
}

export function categoriesOf(entry: Entry): string[] {
  const explicit = entry.categories ?? [];
  if (!entry.harvest) return explicit;
  return [...explicit, ...listDirectories(join(compilerRoot, "harvest"))];
}

export function categoriesOfUnit(manifest: Manifest, target: string, cases: string[] | null): Map<string, Set<string>> {
  const result = new Map<string, Set<string>>();
  for (const entry of manifest.unit) {
    if (!targetMatches(entry.target, target)) continue;
    const pattern = entry.cases === undefined ? null : new RegExp(entry.cases);
    for (const name of cases ?? [""]) {
      if (pattern && !pattern.test(name)) continue;
      const set = result.get(name) ?? new Set<string>();
      categoriesOf(entry).forEach((category) => set.add(category));
      result.set(name, set);
    }
  }
  return result;
}

export function lintFiles(manifest: Manifest, trackedFiles: string[]): string[] {
  const problems: string[] = [];
  const leaves = new Set(leavesOf(manifest));
  const known = (where: string, categories: string[], branchOk = false) => {
    for (const category of categories) {
      const branch = branchOk && [...leaves].some((leaf) => leaf.startsWith(category + "."));
      if (!leaves.has(category) && !branch) problems.push(where + ": unknown category " + category);
    }
  };
  for (const [name, _] of Object.entries(manifest.category)) {
    for (const other of leaves) {
      if (other.startsWith(name + ".")) problems.push("category " + name + " is a branch and a leaf");
    }
  }
  const used = new Set<string>();
  const targets = discoverTargets();
  for (const entry of manifest.unit) {
    known("unit " + entry.target, categoriesOf(entry));
    categoriesOf(entry).forEach((c) => used.add(c));
    if (entry.cases !== undefined) {
      try {
        new RegExp(entry.cases);
      } catch {
        problems.push("unit " + entry.target + ": bad cases pattern " + entry.cases);
      }
    }
    if (!targets.some((target) => targetMatches(entry.target, target))) {
      problems.push("unit " + entry.target + " matches no test target");
    }
  }
  for (const target of targets) {
    if (!manifest.unit.some((entry) => targetMatches(entry.target, target))) {
      problems.push(target + " has no category: add a [[unit]] to compiler/tests/categories.toml");
    }
  }
  const tags = new Set(tagNames(manifest));
  const knownTags = (where: string, list: string[] | undefined) => {
    if (!list || list.length === 0) problems.push(where + " has no kind tag");
    for (const tag of list ?? []) if (!tags.has(tag)) problems.push(where + ": unknown tag " + tag);
  };
  for (const entry of manifest.kind) {
    knownTags("kind " + entry.target, entry.tags);
    if (!targets.some((target) => targetMatches(entry.target, target))) problems.push("kind " + entry.target + " matches no test target");
    if (entry.cases !== undefined) {
      try {
        new RegExp(entry.cases);
      } catch {
        problems.push("kind " + entry.target + ": bad cases pattern " + entry.cases);
      }
    }
  }
  for (const target of targets) {
    if (!manifest.kind.some((entry) => targetMatches(entry.target, target))) {
      problems.push(target + " has no kind tag: add a [[kind]] to compiler/tests/categories.toml");
    }
  }
  const webFiles = webTestFiles();
  for (const file of webFiles) {
    if (!manifest.web.some((entry) => entry.file === file)) {
      problems.push("web/test/" + file + " has no category: add a [[web]] to compiler/tests/categories.toml");
    }
  }
  for (const entry of manifest.web) {
    known("web " + entry.file, entry.categories);
    knownTags("web " + entry.file, entry.tags);
    entry.categories.forEach((c) => used.add(c));
    if (!webFiles.includes(entry.file)) problems.push("web " + entry.file + " matches no file");
  }
  const chapters = chapterFiles().filter((name) => !manifest.programs.ignore_chapters.includes(name.slice(0, 2)));
  for (const chapter of chapters) {
    if (!manifest.chapter.some((entry) => entry.file === chapter)) {
      problems.push("spec/reference/" + chapter + ".md has no category: add a [[chapter]] to compiler/tests/categories.toml");
    }
  }
  for (const entry of manifest.chapter) {
    known("chapter " + entry.file, entry.categories);
    knownTags("chapter " + entry.file, entry.tags);
    entry.categories.forEach((c) => used.add(c));
    if (!chapters.includes(entry.file)) problems.push("chapter " + entry.file + " is not a chapter of the Reference");
  }
  known("programs", manifest.programs.categories);
  knownTags("programs", manifest.programs.tags);
  knownTags("harvest", manifest.harvest.tags);
  manifest.programs.categories.forEach((c) => used.add(c));
  for (const leaf of listDirectories(join(compilerRoot, manifest.harvest.dir))) {
    if (!leaves.has(leaf)) problems.push("compiler/" + manifest.harvest.dir + "/" + leaf + " is not a category");
    used.add(leaf);
  }
  for (const leaf of leaves) {
    if (!used.has(leaf)) problems.push("category " + leaf + " holds no test");
  }
  for (const entry of manifest.path) {
    known("path " + entry.glob, entry.categories, true);
  }
  const globs = manifest.path.map((entry) => globToRegExp(entry.glob));
  for (const file of trackedFiles) {
    const chapter = /^spec\/reference\/(\d\d-.*)\.md$/.exec(file);
    const byChapter = chapter !== null && manifest.chapter.some((entry) => entry.file === chapter[1]);
    if (isSource(file) && !byChapter && !globs.some((glob) => glob.test(file))) {
      problems.push(file + " maps to no category: add a [[path]] to compiler/tests/categories.toml");
    }
  }
  for (const entry of manifest.path) {
    const glob = globToRegExp(entry.glob);
    if (!trackedFiles.some((file) => glob.test(file))) problems.push("path " + entry.glob + " matches no file");
  }
  for (const axis of manifest.axis) {
    if (!targets.some((target) => targetMatches(axis.target, target))) {
      problems.push("axis " + axis.target + " matches no test target");
    }
  }
  return problems;
}

export function isSource(file: string): boolean {
  return (
    /^compiler\/crates\/[^/]+\/(src\/.*|Cargo\.toml)$/.test(file) ||
    /^compiler\/web\/src\/.*/.test(file) ||
    /^spec\/reference\/.*\.md$/.test(file)
  );
}
