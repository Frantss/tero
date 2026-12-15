import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import type { RunEnd } from "../src/index.ts";

const programs = new URL("../../programs/", import.meta.url).pathname;

function readTree(root: string, folder: string, files: Record<string, string>): void {
  for (const entry of readdirSync(folder).sort()) {
    const path = `${folder}/${entry}`;
    if (statSync(path).isDirectory()) readTree(root, path, files);
    else if (entry.endsWith(".tero")) files[path.slice(root.length + 1)] = readFileSync(path, "utf8");
  }
}

export function programFiles(name: string): Record<string, string> {
  const files: Record<string, string> = {};
  readTree(`${programs}${name}`, `${programs}${name}`, files);
  return files;
}

export function expected(name: string): { stdout: string; exit: number } {
  return {
    stdout: readFileSync(`${programs}${name}/expected.stdout`, "utf8"),
    exit: Number(readFileSync(`${programs}${name}/expected.exit`, "utf8").trim()),
  };
}

export function programNames(): string[] {
  return readdirSync(programs).filter((entry) => statSync(`${programs}${entry}`).isDirectory()).sort();
}

function optional(name: string, file: string): string | null {
  return existsSync(`${programs}${name}/${file}`) ? readFileSync(`${programs}${name}/${file}`, "utf8") : null;
}

export function expectedRun(name: string): { stdout: string; stderr: string; end: RunEnd } {
  const defect = optional(name, "expected.defect");
  let end: RunEnd;
  if (defect === null) {
    end = { kind: "exit", code: Number(readFileSync(`${programs}${name}/expected.exit`, "utf8").trim()) };
  } else {
    const [rule, place] = defect.trim().split(" ");
    const [path, line, column] = place.split(":");
    end = { kind: "defect", defect: { rule, site: { path, line: Number(line), column: Number(column) } } };
  }
  return {
    stdout: readFileSync(`${programs}${name}/expected.stdout`, "utf8"),
    stderr: optional(name, "expected.stderr") ?? "",
    end,
  };
}

export function withMain(main: string): Record<string, string> {
  return { ...programFiles("hello"), "app/main.tero": main };
}

export const variant = `from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  let count = 42i;
  let name = "Ada";
  Console.print("{count} items for {name}");
  return ExitCode.Success;
}
`;

export const deep = `from "@tero/host" import { Console, native_console };

fn dive(depth: Int) -> Int {
  return dive(depth + 1i) + 1i;
}

fn main() -> ExitCode {
  with native_console();
  Console.print("diving");
  let depth = dive(0i);
  Console.print("{depth}");
  return ExitCode.Success;
}
`;

export const hoard = `from "@tero/host" import { Console, native_console };

fn hoard(text: String) -> String {
  return hoard("{text}{text}");
}

fn main() -> ExitCode {
  with native_console();
  Console.print("hoarding");
  let text = hoard("tero");
  Console.print(text);
  return ExitCode.Success;
}
`;

export function largeSource(bytes: number): string {
  const lines = [`from "@tero/host" import { Console, native_console };\n`];
  let size = lines[0].length;
  for (let index = 0; size < bytes; index++) {
    const line = `fn step_${index}(value: Int) -> Int {\n  return value + ${index % 1000}i;\n}\n\n`;
    lines.push(line);
    size += line.length;
  }
  lines.push(`fn main() -> ExitCode {\n  with native_console();\n  let total = step_7(step_3(1i));\n  Console.print("{total}");\n  return ExitCode.Success;\n}\n`);
  return lines.join("");
}

export function manyArms(count: number): string {
  const arms = Array.from({ length: count }, (_, index) => `    ${index.toLocaleString("en-US").replaceAll(",", "_")}i => "${index}",\n`).join("");
  return `from "@tero/host" import { Console, native_console };

fn name_of(value: Int) -> String {
  return match value {
${arms}    _ => "many",
  };
}

fn main() -> ExitCode {
  with native_console();
  Console.print(name_of(7i));
  return ExitCode.Success;
}
`;
}

export const forever = `from "@tero/host" import { Console, native_console };

fn spin(name: String) -> ExitCode {
  return spin(name);
}

fn main() -> ExitCode {
  with native_console();
  Console.print("spinning");
  return spin("Tero");
}
`;

const HEAD = `from "@tero/host" import { Console, native_console };\n`;

function nested(depth: number): string {
  return `${"(".repeat(depth)}1i${")".repeat(depth)}`;
}

export const errors: { phase: string; rule: string; kind: string; line: number; column: number; main: string }[] = [
  {
    phase: "lexical", rule: "lexical.number.grouping", kind: "rule", line: 5, column: 15,
    main: `${HEAD}
fn main() -> ExitCode {
  with native_console();
  let count = 1_0000i;
  Console.print("{count}");
  return ExitCode.Success;
}
`,
  },
  {
    phase: "syntax", rule: "lexical.end.semicolon", kind: "rule", line: 5, column: 15,
    main: `${HEAD}
fn main() -> ExitCode {
  with native_console();
  let count = 3i
  Console.print("{count}");
  return ExitCode.Success;
}
`,
  },
  {
    phase: "modules", rule: "modules.path.unknown", kind: "rule", line: 2, column: 6,
    main: `${HEAD}from "@tero/nowhere" import { Thing };

fn main() -> ExitCode {
  with native_console();
  Console.print("hi");
  return ExitCode.Success;
}
`,
  },
  {
    phase: "names", rule: "names.scope.unknown", kind: "rule", line: 5, column: 17,
    main: `${HEAD}
fn main() -> ExitCode {
  with native_console();
  Console.print(missing);
  return ExitCode.Success;
}
`,
  },
  {
    phase: "types", rule: "types.subtype.none", kind: "rule", line: 10, column: 23,
    main: `${HEAD}
fn greet(name: String) -> String {
  return "Hello, {name}";
}

fn main() -> ExitCode {
  with native_console();
  let count = 3i;
  Console.print(greet(count));
  return ExitCode.Success;
}
`,
  },
  {
    phase: "matching", rule: "matching.coverage.complete", kind: "rule", line: 6, column: 14,
    main: `${HEAD}
fn main() -> ExitCode {
  with native_console();
  let flag = 3i > 2i;
  let word = match flag {
    true => "yes",
  };
  Console.print(word);
  return ExitCode.Success;
}
`,
  },
  {
    phase: "capabilities", rule: "capabilities.needs.complete", kind: "rule", line: 4, column: 3,
    main: `${HEAD}
fn shout() -> Unit {
  Console.print("hey");
}

fn main() -> ExitCode {
  with native_console();
  shout();
  Console.print("done");
  return ExitCode.Success;
}
`,
  },
  {
    phase: "failures", rule: "failures.fails.complete", kind: "rule", line: 16, column: 20,
    main: `${HEAD}
type Refusal =
  | TooLarge;

fails Refusal
fn check(amount: Int) -> Int {
  return match amount > 100i {
    true => fail Refusal.TooLarge,
    false => amount,
  };
}

fn main() -> ExitCode {
  with native_console();
  let amount = try check(5i);
  Console.print("{amount}");
  return ExitCode.Success;
}
`,
  },
  {
    phase: "constants", rule: "bindings.constant.value", kind: "rule", line: 7, column: 13,
    main: `${HEAD}
fn double(value: Int) -> Int {
  return value * 2i;
}

let limit = double(2i);

fn main() -> ExitCode {
  with native_console();
  Console.print("{limit}");
  return ExitCode.Success;
}
`,
  },
  {
    phase: "nesting limit", rule: "notation.grammar", kind: "unsupported", line: 5, column: 77,
    main: `${HEAD}
fn main() -> ExitCode {
  with native_console();
  let deep = ${nested(400)};
  Console.print("{deep}");
  return ExitCode.Success;
}
`,
  },
];
