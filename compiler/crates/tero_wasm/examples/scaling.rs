use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use tero_base::{BuildMode, VirtualProject};
use tero_driver::{Stop, compile};

const PRELUDE: &str = r#"from "@tero/host" import { Console, native_console };

fn probe_begin() -> Int {
  return 0i;
}

fn probe_peak() -> Int {
  return 0i;
}

type Point = { x: Int, y: Int };

type Tally = { total: Int, steps: Int, last: Int };

fn descending(n: Int, built: Array<Int>) -> Array<Int> {
  return match n {
    0i => built,
    _ => descending(n - 1i, Array.append(built, n)),
  };
}

fn sum_to(n: Int, total: Int) -> Int {
  return match n {
    0i => total,
    _ => sum_to(n - 1i, total + n),
  };
}

fn tally(n: Int, acc: Tally) -> Tally {
  return match n {
    0i => acc,
    _ => tally(n - 1i, Tally { ...acc, total: acc.total + n, steps: acc.steps + 1i }),
  };
}

fn pieces(n: Int, text: String) -> String {
  return match n {
    0i => text,
    _ => pieces(n - 1i, "{text}ab"),
  };
}

fn squares(n: Int, map: Map<Int, Int>) -> Map<Int, Int> {
  return match n {
    0i => map,
    _ => squares(n - 1i, Map.insert(map, n, n + n)),
  };
}

fn points(n: Int, built: Array<Point>) -> Array<Point> {
  return match n {
    0i => built,
    _ => points(n - 1i, Array.append(built, Point { x: n, y: 1i })),
  };
}

type Doc = { names: Array<String>, count: Int };

type G<T> = | Nil | Cons { head: T, tail: G<T> };

type R = | End | Link { next: R, value: Int };

type T = | Leaf | Node { left: T, value: Int, right: T };

fn edit(n: Int, doc: Doc, history: Array<Doc>) -> Array<Doc> {
  return match n {
    0i => Array.append(history, doc),
    _ => edit(n - 1i, Doc { ...doc, names: Array.append(doc.names, "{n}"), count: doc.count + 1i }, Array.append(history, doc)),
  };
}

fn history_total(items: Array<Doc>) -> Int {
  return Array.reduce(items, 0i, (total, doc) => total + Array.length(doc.names) + doc.count);
}

fn versions(n: Int) -> Int {
  return root(2i * n, 0i);
}

fn root(n: Int, r: Int) -> Int {
  return match (r + 1i) * (r + 1i) <= n { true => root(n, r + 1i), false => r };
}

fn names(n: Int, acc: G<String>) -> G<String> {
  return match n { 0i => acc, _ => names(n - 1i, G.Cons { head: "{n}", tail: acc }) };
}

fn name_total(list: G<String>, total: Int) -> Int {
  return match list { G.Nil => total, G.Cons { head, tail } => name_total(tail, total + String.length(head)) };
}

fn chain(n: Int, acc: R) -> R {
  return match n { 0i => acc, _ => chain(n - 1i, R.Link { next: acc, value: n }) };
}

fn chain_total(list: R, total: Int) -> Int {
  return match list { R.End => total, R.Link { next, value } => chain_total(next, total + value) };
}

fn tree(n: Int, acc: T) -> T {
  return match n { 0i => acc, _ => tree(n - 1i, T.Node { left: acc, value: n, right: T.Node { left: T.Leaf, value: 1i, right: T.Leaf } }) };
}

fn tree_total(node: T, total: Int) -> Int {
  return match node {
    T.Leaf => total,
    T.Node { left, value, right } => tree_total(left, total + value + match right { T.Node { value: inner, ... } => inner, T.Leaf => 0i }),
  };
}

fn point_total(items: Array<Point>) -> Int {
  return Array.reduce(items, 0i, (total, point) => total + point.x + point.y);
}
"#;

struct Workload {
    name: &'static str,
    setup: &'static str,
    work: &'static str,
    check: &'static str,
    expected: fn(u64) -> u64,
}

fn triangle(n: u64) -> u64 {
    n * (n + 1) / 2
}

const WORKLOADS: &[Workload] = &[
    Workload {
        name: "Int sum",
        setup: "",
        work: "sum_to(n, 0i)",
        check: "answer",
        expected: triangle,
    },
    Workload {
        name: "Array<Int> append",
        setup: "",
        work: "descending(n, Array.empty<Int>())",
        check: "Int.sum(answer)",
        expected: triangle,
    },
    Workload {
        name: "record fold",
        setup: "",
        work: "tally(n, Tally { total: 0i, steps: 0i, last: 7i })",
        check: "answer.total + answer.steps + answer.last",
        expected: |n| triangle(n) + n + 7,
    },
    Workload {
        name: "string by interpolation",
        setup: "",
        work: "pieces(n, \"\")",
        check: "String.length(answer)",
        expected: |n| 2 * n,
    },
    Workload {
        name: "Map<Int, Int> insert",
        setup: "",
        work: "squares(n, Map.empty<Int, Int>())",
        check: "Map.size(answer) + Option.value_or(Map.get(answer, n), 0i)",
        expected: |n| 3 * n,
    },
    Workload {
        name: "Array.map Int to Int",
        setup: "let input = descending(n, Array.empty<Int>());\n  let step = 1i;",
        work: "Array.map(input, (item) => item + step)",
        check: "Int.sum(answer)",
        expected: |n| triangle(n) + n,
    },
    Workload {
        name: "Array.filter Int",
        setup: "let input = descending(n, Array.empty<Int>());\n  let half = n / 2i;",
        work: "Array.filter(input, (item) => item > half)",
        check: "Array.length(answer)",
        expected: |n| n - n / 2,
    },
    Workload {
        name: "Array.map Int to record",
        setup: "let input = descending(n, Array.empty<Int>());\n  let step = 1i;",
        work: "Array.map(input, (item) => Point { x: item, y: step })",
        check: "point_total(answer)",
        expected: |n| triangle(n) + n,
    },
    Workload {
        name: "Array.sort Int",
        setup: "let input = descending(n, Array.empty<Int>());",
        work: "Array.sort(input, (left, right) => Int.compare(left, right))",
        check: "Option.value_or(Array.get(answer, 0i), 0i) + 2i * Option.value_or(Array.get(answer, n - 1i), 0i)",
        expected: |n| 1 + 2 * n,
    },
    Workload {
        name: "Array<Point> append",
        setup: "",
        work: "points(n, Array.empty<Point>())",
        check: "point_total(answer)",
        expected: |n| triangle(n) + n,
    },
    Workload {
        name: "record of Array<String> with history",
        setup: "let rounds = versions(n);",
        work: "edit(rounds, Doc { names: [], count: 0i }, [])",
        check: "history_total(answer)",
        expected: |n| {
            let r = ((2 * n) as f64).sqrt() as u64;
            r * (r + 1)
        },
    },
    Workload {
        name: "G<String> list",
        setup: "",
        work: "names(n, G.Nil)",
        check: "name_total(answer, 0i)",
        expected: |n| (1..=n).map(|i| i.to_string().len() as u64).sum(),
    },
    Workload {
        name: "list with the recursive field first",
        setup: "",
        work: "chain(n, R.End)",
        check: "chain_total(answer, 0i)",
        expected: triangle,
    },
    Workload {
        name: "tree",
        setup: "",
        work: "tree(n, T.Leaf)",
        check: "tree_total(answer, 0i)",
        expected: |n| triangle(n) + n,
    },
];

fn source(workload: &Workload, n: u64) -> String {
    format!(
        r#"{PRELUDE}
fn main() -> ExitCode {{
  with native_console();
  let n = {n}i;
  {setup}
  let begun = probe_begin();
  Console.print("start");
  let answer = {work};
  Console.print("stop");
  let peak = probe_peak() + begun;
  let result = {check};
  Console.print("{{result}} {{peak}}");
  return ExitCode.Success;
}}
"#,
        n = grouped(n),
        setup = workload.setup,
        work = workload.work,
        check = workload.check,
    )
}

fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push('_');
        }
        out.push(digit);
    }
    out
}

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn runtime() -> PathBuf {
    let target = workspace().join("target/scaling-runtime");
    let status = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["build", "-q", "-p", "tero_rt", "--profile", "web"])
        .args(["--target", "wasm32-unknown-unknown", "--target-dir"])
        .arg(&target)
        .status()
        .expect("cargo runs");
    assert!(status.success(), "tero_rt builds");
    target.join("wasm32-unknown-unknown/web/tero_rt.wasm")
}

fn module(text: &str) -> Vec<u8> {
    let project = VirtualProject::new()
        .with_file(
            "project.tero",
            include_str!("../../../programs/hello/project.tero"),
        )
        .with_file(
            "app/mod.tero",
            include_str!("../../../programs/hello/app/mod.tero"),
        )
        .with_file("app/main.tero", text);
    let built = compile(&project, BuildMode::Program, Stop::AfterLower);
    assert!(
        built.diagnostics.is_empty(),
        "{:?}\n{text}",
        built.diagnostics
    );
    tero_wasm::emit(&built.core.expect("Core IR"), &built.sources).expect("a module")
}

struct Measured {
    result: u64,
    peak: u64,
    median_ms: f64,
}

fn measure(bytes: &[u8], runtime: &Path) -> Result<Measured, String> {
    let path = workspace().join("target/scaling-program.wasm");
    std::fs::write(&path, bytes).expect("the module is written");
    let output = Command::new("node")
        .args(["--no-liftoff", "--input-type=module", "-e"])
        .arg(include_str!("../tests/support/measure.mjs"))
        .current_dir(workspace().join("web"))
        .arg(&path)
        .arg(runtime)
        .arg("time")
        .output()
        .expect("node runs");
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(stderr.lines().take(3).collect::<Vec<_>>().join(" | "));
    }
    let line = String::from_utf8_lossy(&output.stdout);
    let parts: Vec<&str> = line.split_whitespace().collect();
    Ok(Measured {
        result: parts[0].parse().expect("a result"),
        peak: parts[1].parse().expect("a peak"),
        median_ms: parts[2].parse().expect("a time"),
    })
}

fn main() {
    let only: Vec<String> = std::env::args().skip(1).collect();
    let runtime = runtime();
    println!("| workload | n | result ok | peak bytes | median ms | time ratio | peak ratio |");
    println!("|---|---|---|---|---|---|---|");
    for workload in WORKLOADS {
        if !only.is_empty() && !only.iter().any(|name| workload.name == name) {
            continue;
        }
        let mut previous: Option<Measured> = None;
        for n in [1_000u64, 10_000, 100_000, 1_000_000] {
            if let Some(last) = &previous {
                let projected = last.median_ms * 100.0;
                if (n == 1_000_000 && last.median_ms * 10.0 > 6_000.0) || projected > 60_000.0 {
                    println!(
                        "| {} | {n} | skipped: projected {:.0} s per run at worst | | | | |",
                        workload.name,
                        projected / 1000.0
                    );
                    break;
                }
            }
            let started = Instant::now();
            let bytes = module(&source(workload, n));
            let compiled = started.elapsed();
            match measure(&bytes, &runtime) {
                Ok(measured) => {
                    let ok = measured.result == (workload.expected)(n);
                    let (time_ratio, peak_ratio) =
                        previous
                            .as_ref()
                            .map_or((String::new(), String::new()), |last| {
                                (
                                    format!(
                                        "{:.1}",
                                        measured.median_ms / last.median_ms.max(0.001)
                                    ),
                                    format!(
                                        "{:.1}",
                                        measured.peak as f64 / (last.peak.max(1)) as f64
                                    ),
                                )
                            });
                    println!(
                        "| {} | {n} | {} | {} | {:.2} | {time_ratio} | {peak_ratio} |",
                        workload.name,
                        if ok {
                            "yes".to_string()
                        } else {
                            format!("NO: {} vs {}", measured.result, (workload.expected)(n))
                        },
                        measured.peak,
                        measured.median_ms,
                    );
                    let slow = measured.median_ms > 60_000.0;
                    previous = Some(measured);
                    if slow {
                        break;
                    }
                }
                Err(error) => {
                    println!("| {} | {n} | failed: {error} | | | | |", workload.name);
                    break;
                }
            }
            let _ = compiled;
        }
    }
}
