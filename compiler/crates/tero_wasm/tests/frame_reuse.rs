#[path = "support/frame.rs"]
mod frame;

use frame::{lower, optimized_runtime};
use std::io::Write;
use std::process::{Command, Stdio};

const PRELUDE: &str = r#"from "@tero/host" import { Console, native_console };
type Point = { x: Int, y: Int };
type Doc = { names: Array<String>, count: Int, pad: Int };
type G<T> = | Nil | Cons { head: T, tail: G<T> };
type R = | End | Link { next: R, value: Int };
type T = | Leaf | Node { left: T, value: Int, right: T };
fn apply(change: (Int) => Int, n: Int) -> Int { return change(n); }
fn descending(n: Int, built: Array<Int>) -> Array<Int> {
  return match n { 0i => built, _ => descending(n - 1i, Array.append(built, n)) };
}
fn points(n: Int, built: Array<Point>) -> Array<Point> {
  return match n { 0i => built, _ => points(n - 1i, Array.append(built, Point { x: n, y: 1i })) };
}
fn point_total(items: Array<Point>) -> Int {
  return Array.reduce(items, 0i, (total, point) => total + point.x + point.y);
}
fn edit(n: Int, doc: Doc, history: Array<Doc>) -> Array<Doc> {
  return match n {
    0i => Array.append(history, doc),
    _ => edit(n - 1i, Doc { names: Array.append(doc.names, "{n}"), count: doc.count + 1i, ...doc }, Array.append(history, doc)),
  };
}
fn history_total(items: Array<Doc>) -> Int {
  return Array.reduce(items, 0i, (total, doc) => total + Array.length(doc.names) + doc.count);
}
fn root(n: Int, r: Int) -> Int {
  return match (r + 1i) * (r + 1i) <= n { true => root(n, r + 1i), false => r };
}
fn names(n: Int, acc: G<String>) -> G<String> {
  return match n { 0i => acc, _ => names(n - 1i, G.Cons { head: "{n}", tail: acc }) };
}
fn name_count(list: G<String>, total: Int) -> Int {
  return match list { G.Nil => total, G.Cons { head: _, tail } => name_count(tail, total + 1i) };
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
"#;

struct Benchmark {
    name: &'static str,
    setup: &'static str,
    work: &'static str,
    check: &'static str,
    expected: fn(u64) -> u64,
}

fn triangle(n: u64) -> u64 {
    n * (n + 1) / 2
}

fn rounds(n: u64) -> u64 {
    ((2 * n) as f64).sqrt() as u64
}

const BENCHMARKS: &[Benchmark] = &[
    Benchmark {
        name: "Array.map Int to record",
        setup: "let input = descending(n, Array.empty<Int>());",
        work: "Array.map(input, (item) => Point { x: item, y: 1i })",
        check: "point_total(answer)",
        expected: |n| triangle(n) + n,
    },
    Benchmark {
        name: "records appended to an array",
        setup: "",
        work: "points(n, Array.empty<Point>())",
        check: "point_total(answer)",
        expected: |n| triangle(n) + n,
    },
    Benchmark {
        name: "a record of Array<String> updated while old versions are kept",
        setup: "let versions = root(2i * n, 0i);",
        work: "edit(versions, Doc { names: [], count: 0i, pad: 0i }, [])",
        check: "history_total(answer)",
        expected: |n| rounds(n) * (rounds(n) + 1),
    },
    Benchmark {
        name: "generic list of strings",
        setup: "",
        work: "names(n, G.Nil)",
        check: "name_count(answer, 0i)",
        expected: |n| n,
    },
    Benchmark {
        name: "list whose recursive field is not last",
        setup: "",
        work: "chain(n, R.End)",
        check: "chain_total(answer, 0i)",
        expected: triangle,
    },
    Benchmark {
        name: "tree",
        setup: "",
        work: "tree(n, T.Leaf)",
        check: "tree_total(answer, 0i)",
        expected: |n| triangle(n) + n,
    },
];

fn count(benchmark: &Benchmark, n: u64) -> u64 {
    let literal = match n {
        500 => "500i",
        1_000 => "1_000i",
        10_000 => "10_000i",
        100_000 => "100_000i",
        _ => unreachable!(),
    };
    let source = format!(
        r#"{PRELUDE}
fn main() -> ExitCode {{
  with native_console();
  let n = {literal};
  {setup}
  Console.print("start");
  let answer = {work};
  Console.print("stop");
  let result = {check};
  Console.print("{{result}}");
  return ExitCode.Success;
}}
"#,
        setup = benchmark.setup,
        work = benchmark.work,
        check = benchmark.check,
    );
    let (program, sources) = lower(&source);
    let bytes = tero_wasm::emit(&program, &sources).unwrap();
    let mut node = Command::new("node")
        .current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web"))
        .args([
            "--stack-size=256",
            "--input-type=module",
            "-e",
            include_str!("support/work.mjs"),
        ])
        .arg(optimized_runtime())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    node.stdin.take().unwrap().write_all(&bytes).unwrap();
    let run = node.wait_with_output().unwrap();
    assert!(
        run.status.success(),
        "[memory.value.semantics] {}",
        benchmark.name
    );
    let line = String::from_utf8(run.stdout).unwrap();
    let mut parts = line.split_whitespace();
    let result: u64 = parts.next().unwrap().parse().unwrap();
    assert_eq!(
        result,
        (benchmark.expected)(n),
        "[memory.value.semantics] {}",
        benchmark.name
    );
    parts.next().unwrap().parse().unwrap()
}

#[test]
fn ordinary_closure_borrows_its_list_across_a_named_tail_call() {
    let case = Benchmark {
        name: "captured list",
        setup: "let list = names(n, G.Nil); let size = () => name_count(list, 0i);",
        work: "size()",
        check: "apply((x) => x, answer) + size()",
        expected: |n| 2 * n,
    };
    let small = count(&case, 500);
    let large = count(&case, 1_000);
    eprintln!("captured list: {small} {large}");
    assert!(
        large <= 3 * small.max(1) && large <= 40 * 1_000,
        "[functions.tail.function_values] {small} {large} copy steps at 500 and 1,000 nodes"
    );
}

#[test]
fn reuse_benchmarks_copy_work_linear_in_what_they_build() {
    for benchmark in BENCHMARKS {
        let small = count(benchmark, 10_000);
        let large = count(benchmark, 100_000);
        eprintln!("{}: {small} {large}", benchmark.name);
        assert!(
            large <= 20 * small.max(1) && large <= 40 * 100_000,
            "[memory.reuse.in_place] {}: {small} walk steps at 10^4, {large} at 10^5",
            benchmark.name
        );
    }
}
