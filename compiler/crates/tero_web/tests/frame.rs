mod support;

use support::*;

fn check(name: &str, source: &str, expected: &str) {
    let mut project = program("hello");
    project.insert("app/main.tero", source);
    let run = run_everywhere(name, &compile_valid(&project));
    assert_eq!(run.stdout, expected, "[memory.copy.invisible]");
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn captured_collections_keep_the_index_and_their_nested_values() {
    check(
        "frame-indexed",
        r#"from "@tero/host" import { Console, native_console };

type Row = { label: String };

fn lookup(prefix: String) -> (String) => String {
  let key = "{prefix}9";
  let names = #["a", "b", "c", "d", "e", "f", "g", "h", key];
  let row = Row { label: "{prefix}!" };
  let rows = #{ "a": row, "b": row, "c": row, "d": row, "e": row, "f": row, "g": row, "h": row, key: row };
  return (name) => match Map.get(rows, name) {
    Option.Some { value } => String.join(Set.to_array(names), value.label),
    Option.None => "missing",
  };
}

fn main() -> ExitCode {
  with native_console();
  let read = lookup("x");
  Console.print(read("x9"));
  Console.print(read("other"));
  return ExitCode.Success;
}
"#,
        "ax!bx!cx!dx!ex!fx!gx!hx!x9\nmissing\n",
    );
}

fn run_limited(name: &str, source: &str) -> String {
    limited(name, source, false)
}

fn limited(name: &str, source: &str, exhaust: bool) -> String {
    let mut project = program("hello");
    project.insert("app/main.tero", source);
    let bytes = compile_valid(&project);
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.wasm"));
    std::fs::write(&path, bytes).unwrap();
    let run = std::process::Command::new("node")
        .current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web"))
        .args([
            "--input-type=module",
            "-e",
            r#"
import {readFileSync} from "node:fs";
import {runProgram} from "./src/host.ts";
const module = path => new WebAssembly.Module(readFileSync(path));
const [program,runtime] = process.argv.slice(1,3).map(module);
WebAssembly.Memory = class extends WebAssembly.Memory {
  constructor(descriptor) {
    super({...descriptor,maximum:256});
  }
};
const end = await runProgram({program, runtime, fuel: 1000,
  output(stream, text) { process[stream].write(text); },
  shouldStop: () => false, pause: async () => {}
});
if(process.argv[3] === "true") {
  if(end.kind !== "defect" || end.defect.rule !== "memory.defect.memory" || end.defect.site?.path !== "app/main.tero") throw Error(JSON.stringify(end));
} else if(end.kind !== "exit" || end.code !== 0) throw Error(JSON.stringify(end));
"#,
        ])
        .arg(path)
        .arg(runtime_module())
        .arg(exhaust.to_string())
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "[memory.scope.free] {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        run.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    String::from_utf8(run.stdout).unwrap()
}

#[test]
fn caught_failures_release_across_segments_after_cleanup() {
    let source = r#"from "@tero/host" import { Console, native_console };

type Stop = | Large { count: Int, step: Int };

effect Count {
  number() -> Int;
}

needs Console
handler counter(step: Int) -> Count {
  number() { return step; }

  cleanup {
    Console.print("closed {step}");
  }
}

needs Console
fails Stop
fn allocate(step: Int) -> Int {
  with counter(step);
  let numbers = Array.range(0i, 131_072i);
  fail Stop.Large { count: Array.length(numbers), step: Count.number() };
}

needs Console
fn repeat(n: Int) -> Int {
  let line = match catch allocate(n) {
    Result.Ok { value } => "unexpected {value}",
    Result.Err { error: Stop.Large { count, step } } => "caught {step}: {count}",
  };
  Console.print(line);
  return match n {
    1i => n,
    _ => repeat(n - 1i),
  };
}

fn main() -> ExitCode {
  with native_console();
  REPEAT
  let _ = repeat(1_000i);
  return ExitCode.Success;
}
"#;
    let mut body = String::new();
    let mut expected = String::new();
    for i in 1..=20 {
        body += &format!(
            r#"
  let line{i} = match catch allocate({i}i) {{
    Result.Ok {{ value }} => "unexpected {{value}}",
    Result.Err {{ error: Stop.Large {{ count, step }} }} => "caught {{step}}: {{count}}",
  }};
  Console.print(line{i});"#
        );
        expected += &format!("closed {i}\ncaught {i}: 131072\n");
    }
    for i in (1..=1000).rev() {
        expected += &format!("closed {i}\ncaught {i}: 131072\n");
    }
    assert_eq!(
        run_limited("frame-cleanup", &source.replace("REPEAT", &body)),
        expected,
        "[capabilities.cleanup.runs]"
    );
}

#[test]
fn forty_shared_levels_survive_a_deep_return_and_failure() {
    let source = r#"from "@tero/host" import { Console, native_console };

type Tree = | Leaf { name: String } | Branch { a: Tree, b: Tree };
type Stop = | Graph { root: Tree };

fn make(n: Int) -> Tree {
  let t0 = Tree.Leaf { name: "leaf {n}" };
  BUILD
  return t40;
}

fn walk(t: Tree, side: Bool) -> String {
  let name = match t {
    Tree.Leaf { name } => name,
    Tree.Branch { a, b } => walk(match side { true => a, false => b }, side),
  };
  return "{name}.";
}

fails Stop
fn stop(n: Int) -> Int {
  let _ = Array.range(0i, 131_072i);
  fail Stop.Graph { root: make(n) };
}

fn main() -> ExitCode {
  with native_console();
  let first = make(1i);
  let second = match catch stop(2i) {
    Result.Ok { value } => make(value),
    Result.Err { error: Stop.Graph { root } } => root,
  };
  let _ = Array.range(0i, 131_072i);
  Console.print(walk(first, true));
  Console.print(walk(second, false));
  return ExitCode.Success;
}
"#;
    let mut build = String::new();
    for i in 0..40 {
        build += &format!("  let t{} = Tree.Branch {{ a: t{i}, b: t{i} }};\n", i + 1);
    }
    let path = ".".repeat(41);
    assert_eq!(
        run_limited("frame-dag", &source.replace("BUILD", &build)),
        format!("leaf 1{path}\nleaf 2{path}\n"),
        "[memory.copy.invisible]"
    );
}

const MAPPER: &str = r#"from "@tero/host" import { Console, native_console };

type Broken = | Bad { code: Int };

fails Broken
fn descend(n: Int, stop: Bool) -> Int {
  let saved = [n];
  return match n {
    0i => match stop {
      true => fail Broken.Bad { code: 0i },
      false => 7i,
    },
    _ => try descend(n - 1i, stop) else (error) => match error {
      Broken.Bad { code } => match saved {
        [value] => match value == code + 1i {
          true => Broken.Bad { code: value },
          false => Broken.Bad { code: -1i },
        },
        _ => Broken.Bad { code: -1i },
      },
    },
  };
}

fn run(n: Int, stop: Bool) -> String {
  return match catch descend(n, stop) {
    Result.Ok { value } => "ok {value}",
    Result.Err { error: Broken.Bad { code } } => "bad {code}",
  };
}

fn main() -> ExitCode {
  with native_console();
  Console.print(run(100_000i, false));
  Console.print(run(100_000i, true));
  return ExitCode.Success;
}
"#;

#[test]
fn pending_mappers_observe_each_saved_array_in_reverse_and_release_on_success() {
    assert_eq!(
        run_limited("frame-mapper", MAPPER),
        "ok 7\nbad 100000\n",
        "[failures.try.passes_on]"
    );
}

#[test]
fn ten_million_pending_mappers_exhaust_the_pool_at_a_source_site() {
    let source = MAPPER.replace("100_000i", "10_000_000i");
    assert_eq!(
        limited("frame-exhausted", &source, true),
        "",
        "[memory.defect.memory]"
    );
}
