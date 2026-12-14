import { readdirSync, readFileSync, statSync } from "node:fs";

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

export const errors = [
  {
    rule: "lexical.number.grouping", line: 5, column: 15,
    main: `from "@tero/host" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  let count = 1_0000i;
  Console.print("{count}");
  return ExitCode.Success;
}
`,
  },
  {
    rule: "types.subtype.none", line: 10, column: 23,
    main: `from "@tero/host" import { Console, native_console };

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
    rule: "capabilities.needs.complete", line: 4, column: 3,
    main: `from "@tero/host" import { Console, native_console };

fn shout() -> Unit {
  Console.print("hey");
}

fn main() -> ExitCode {
  with native_console();
  shout();
  return ExitCode.Success;
}
`,
  },
];