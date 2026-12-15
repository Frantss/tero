#[path = "support/copy_bytes.rs"]
mod copy_bytes;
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
        setup: "let input = descending(n, Array.empty());",
        work: "Array.map(input, (item) => Point { x: item, y: 1i })",
        check: "point_total(answer)",
        expected: |n| triangle(n) + n,
    },
    Benchmark {
        name: "records appended to an array",
        setup: "",
        work: "points(n, Array.empty())",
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

fn literal(n: u64) -> &'static str {
    match n {
        500 => "500i",
        1_000 => "1_000i",
        2_000 => "2_000i",
        10_000 => "10_000i",
        100_000 => "100_000i",
        _ => unreachable!(),
    }
}

fn count(benchmark: &Benchmark, n: u64) -> u64 {
    let literal = literal(n);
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
    let line = run(&bytes, benchmark.name);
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

fn run(bytes: &[u8], name: &str) -> String {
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
    node.stdin.take().unwrap().write_all(bytes).unwrap();
    let run = node.wait_with_output().unwrap();
    assert!(
        run.status.success(),
        "[memory.value.semantics] {name}: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    String::from_utf8(run.stdout).unwrap()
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

fn measure(name: &str, n: u64, source: &str, expected: u64) -> (u64, u64, u64) {
    let (program, sources) = lower(source);
    let bytes =
        tero_wasm::emit_with_mutation(&program, &sources, tero_wasm::Mutation::Observe).unwrap();
    let line = run(&copy_bytes::instrument(&bytes), name);
    let values: Vec<u64> = line
        .split_whitespace()
        .map(|s| s.parse().unwrap())
        .collect();
    let [result, peak, steps, copied] = values[..] else {
        panic!("{name}: {line}")
    };
    assert_eq!(result, expected, "[memory.value.semantics] {name} n={n}");
    eprintln!(
        "{name} n={n} result={result} peak_bytes={peak} walk_steps={steps} memory_copy_bytes={copied}"
    );
    (peak, steps, copied)
}

const PROBES: &str = r#"
fn probe_begin() -> Int { return 0i; }
fn probe_peak() -> Int { return 0i; }
"#;

#[test]
fn tail_copy_growing_array() {
    let named = r#"
fn apply(n: Int, built: Array<Int>) -> Array<Int> { return advance(n, built); }
fn advance(k: Int, items: Array<Int>) -> Array<Int> { return grow(k - 1i, items); }
"#;
    let indirect = r#"
fn apply(next: (Int, Array<Int>) => Array<Int>, n: Int, built: Array<Int>) -> Array<Int> {
  return next(n, built);
}
"#;
    for (name, functions, step) in [
        ("named", named, "apply(n, Array.append(built, n))"),
        (
            "indirect",
            indirect,
            "apply((k, items) => grow(k - 1i, items), n, Array.append(built, n))",
        ),
    ] {
        for n in [500, 1_000, 2_000, 10_000, 100_000] {
            let literal = literal(n);
            let source = format!(
                r#"from "@tero/host" import {{ Console, native_console }};
{PROBES}
{functions}
fn grow(n: Int, built: Array<Int>) -> Array<Int> {{
  return match n {{ 0i => built, _ => {step} }};
}}
fn main() -> ExitCode {{
  with native_console();
  Console.print("start");
  let _ = probe_begin();
  let answer = grow({literal}, Array.empty());
  let peak = probe_peak();
  Console.print("stop");
  let result = Int.sum(answer);
  Console.print("{{result}} {{peak}}");
  return ExitCode.Success;
}}
"#
            );
            let (peak, steps, copied) = measure(name, n, &source, triangle(n));
            assert!(
                peak <= 32 * n + 256 && steps <= 12 * n && copied <= 64 * n,
                "[functions.tail.function_values] {name} n={n}: peak {peak}, {steps} walks, {copied} copied bytes"
            );
        }
    }
}

#[test]
fn tail_copy_ordinary_closures() {
    for (kind, closure, call) in [
        ("zero", "() => name_count(list, 0i)", "size()"),
        (
            "string",
            "(label) => { let _ = String.length(label); return name_count(list, 0i); }",
            "size(\"a\")",
        ),
        ("int", "(start) => name_count(list, start)", "size(0i)"),
    ] {
        for (mode, first) in [("apply", "apply((x) => x, answer)"), ("direct", "answer")] {
            let name = format!("{kind}/{mode}");
            for n in [500, 1_000, 2_000] {
                let literal = literal(n);
                let source = format!(
                    r#"{PRELUDE}
{PROBES}
fn main() -> ExitCode {{
  with native_console();
  let list = names({literal}, G.Nil);
  let size = {closure};
  Console.print("start");
  let _ = probe_begin();
  let answer = {call};
  let result = {first} + {call};
  let peak = probe_peak();
  Console.print("stop");
  Console.print("{{result}} {{peak}}");
  return ExitCode.Success;
}}
"#
                );
                let (_, steps, copied) = measure(&name, n, &source, 2 * n);
                assert!(
                    steps <= 16 && copied <= 256,
                    "[functions.tail.function_values] {name} n={n}: {steps} walk steps, {copied} bytes"
                );
            }
        }
    }
}

#[test]
fn tail_copy_retained_values_survive_ordinary_and_indirect_entries() {
    let source = format!(
        r#"{PRELUDE}
{PROBES}
fn bump(p: Point) -> Point {{ return Point {{ x: p.x + 1i, ...p }}; }}
fn relay(next: (Point) => Point, p: Point) -> Point {{ return next(p); }}
fn send(next: (Point) => Point, n: Int) -> Point {{
  return relay(next, Point {{ x: n, y: 2i }});
}}
fn through(next: (Array<Int>) => Array<Int>, items: Array<Int>) -> Array<Int> {{
  return next(items);
}}
fn retain(items: Array<Int>) -> Array<Int> {{
  return through((newer) => Array.append(newer, Int.sum(items)), Array.append(items, 7i));
}}
fn main() -> ExitCode {{
  with native_console();
  let inc = (p) => bump(p);
  let old = Point {{ x: 5i, y: 2i }};
  let before = descending(4i, []);
  Console.print("start");
  let _ = probe_begin();
  let updated = inc(old);
  let moved = send(inc, 9i);
  let after = retain(before);
  let peak = probe_peak();
  Console.print("stop");
  let result = old.x * 10_000i + updated.x * 1_000i + moved.x * 100i + Int.sum(before) + Int.sum(after);
  Console.print("{{result}} {{peak}}");
  return ExitCode.Success;
}}
"#
    );
    measure("retained", 4, &source, 57_037);
}
