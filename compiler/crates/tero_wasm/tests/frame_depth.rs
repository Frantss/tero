#[path = "support/frame.rs"]
mod frame;
mod support;
use frame::{Node, lower};

const LIST: &str = r#"from "@tero/host" import { Console, native_console };
type L = | Nil | Cons { head: Int, tail: L };
fn build(n: Int, acc: L) -> L { return match n { 0i => acc, _ => build(n - 1i, L.Cons { head: n, tail: acc }) }; }
fn len(l: L, k: Int) -> Int { return match l { L.Nil => k, L.Cons { head: _, tail } => len(tail, k + 1i) }; }
fn main() -> ExitCode {
  with native_console();
  let a = build(DEPTH, L.Nil);
  let k = len(a, 0i);
  Console.print("{k}");
  return ExitCode.Success;
}
"#;

#[test]
fn list_depth() {
    for n in [100_000, 1_000_000] {
        assert_eq!(
            exercise(LIST, n, false, 512),
            n.to_string(),
            "[functions.tail.guaranteed]"
        );
    }
}

#[test]
fn dead_allocations_before_a_constructor_are_not_pinned() {
    let source = LIST.replace("DEPTH", "300i").replace(
        "return match n",
        "let _ = Array.repeat(n, 16_384i); return match n",
    );
    let (program, sources) = lower(&source);
    let mut node = Node::new();
    let bytes = tero_wasm::emit(&program, &sources).unwrap();
    assert_eq!(node.run(&bytes), "300", "[memory.scope.free]");
}

fn exercise(source: &str, depth: usize, report: bool, pages: u32) -> String {
    use std::{
        io::Write,
        path::Path,
        process::{Command, Stdio},
    };
    let depth_literal = match depth {
        10_000 => "10_000i",
        100_000 => "100_000i",
        1_000_000 => "1_000_000i",
        256 => "256i",
        12 => "12i",
        _ => unreachable!(),
    };
    let (program, sources) = lower(&source.replace("DEPTH", depth_literal));
    let bytes = tero_wasm::emit(&program, &sources).unwrap();
    let mut node = Command::new("node")
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web"))
        .args([
            "--stack-size=256",
            "--input-type=module",
            "-e",
            include_str!("support/depth.mjs"),
        ])
        .arg(frame::optimized_runtime())
        .arg(depth.to_string())
        .arg(report.to_string())
        .arg(pages.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    node.stdin.take().unwrap().write_all(&bytes).unwrap();
    let run = node.wait_with_output().unwrap();
    assert!(
        run.status.success(),
        "[memory.value.semantics] depth {depth}"
    );
    String::from_utf8(run.stdout).unwrap().trim().to_owned()
}

const INDIRECT: &str = r#"from "@tero/host" import { Console, native_console };

fn probe_begin() -> Int { return 0i; }
fn probe_peak() -> Int { return 0i; }

fn apply(next: (Array<Int>) => Int, n: Int) -> Int {
  let values = [n];
  let _ = probe_peak();
  return next(values);
}

NEEDS
fn advance(values: Array<Int>, saved: Array<Int>) -> Int {
  let _ = probe_peak();
  return count(Int.sum(values) - 1i, Int.sum(saved) + Int.sum(values));
}

NEEDS
fn count(n: Int, sum: Int) -> Int {
  return match n {
    0i => sum,
    _ => {
      let saved = [sum];
      return apply((values) => BODY, n);
    },
  };
}

fn main() -> ExitCode {
  with native_console();
  let _ = probe_begin();
  let answer = count(DEPTH, 0i);
  let peak = probe_peak();
  Console.print("{answer} {peak}");
  return ExitCode.Success;
}
"#;

fn indirect_depth(needs: &str, body: &str) {
    let source = INDIRECT.replace("NEEDS", needs).replace("BODY", body);
    let run = |n| {
        let text = exercise(&source, n, false, 256);
        let (answer, peak) = text.split_once(' ').unwrap();
        assert_eq!(
            answer,
            (n * (n + 1) / 2).to_string(),
            "[functions.tail.function_values]"
        );
        let peak = peak.parse::<u32>().unwrap();
        eprintln!("[functions.tail.function_values] {n}: {answer}, peak {peak} bytes");
        assert!(
            (1..4096).contains(&peak),
            "[functions.tail.guaranteed] {peak}"
        );
        peak
    };
    assert_eq!(run(10_000), run(100_000), "[functions.tail.guaranteed]");
}

#[test]
fn indirect_tail_calls_keep_captures_and_arguments_at_constant_depth() {
    indirect_depth("", "advance(values, saved)");
}

#[test]
fn indirect_tail_calls_resume_at_constant_depth() {
    indirect_depth(
        "needs Console",
        "{ let _ = Console.read_line(); return advance(values, saved); }",
    );
}

const OPERATIONS: &str = r#"
type Bad = | Deep { list: L };
fn pass(x: L) -> L {return x;}
fn copy(n: Int) -> L {return pass(build(n, L.Nil));}
fn capture(n: Int) -> () => L {
  let list = build(n, L.Nil);
  return () => list;
}
fails Bad
fn stop(n: Int) -> Int {
  fail Bad.Deep { list: build(n, L.Nil) };
}
fails Bad
fn bubble(depth: Int, n: Int) -> Int {
  return match depth {
    0i => try stop(n),
    _ => { let part = try bubble(depth - 1i, n); return 1i + part; },
  };
}
type Pair = { first: L, second: Int };
fn probe_hash_equal(a: L, b: L) -> Bool { return a == b; }
fn small_set(i: Int, items: Set<L>) -> Set<L> {
  return match i {
    0i => items,
    _ => small_set(i - 1i, Set.insert(items, L.Cons {head: -i, tail: L.Nil})),
  };
}
fn small_map(i: Int, items: Map<L, Int>) -> Map<L, Int> {
  return match i {
    0i => items,
    _ => small_map(i - 1i, Map.insert(items, L.Cons {head: -i, tail: L.Nil}, i)),
  };
}
fn main() -> ExitCode {
  with native_console();
  let n = DEPTH;
  let a = copy(n);
  let read = capture(n);
  let b = read();
  let shorter = build(n - 1i, L.Nil);
  let different = Pair {first: a, second: n} != Pair {first: shorter, second: n};
  let collision = probe_hash_equal(a, shorter);
  let same = a == b;
  let old = len(a, 0i);
  let set = Set.insert(small_set(9i, Set.empty<L>()), a);
  let found = Set.contains(set, b);
  let map = Map.insert(small_map(9i, Map.empty<L, Int>()), a, n);
  let value = Option.value_or(Map.get(map, b), 0i);
  let count = match catch bubble(4i, n) {
    Result.Err { error: Bad.Deep { list } } => len(list, 0i),
    Result.Ok { value: got } => got,
  };
  let left = String.repeat("a", n);
  let right = "{left}b";
  let ordered = left < right;
  let size = String.length(right);
  Console.print("{old} {different} {collision} {same} {found} {value} {count} {ordered} {size}");
  return ExitCode.Success;
}
"#;

const REPORT: &str = r#"
type Bad = | Deep { list: L };
fails Bad
fn main() -> ExitCode {
  fail Bad.Deep { list: build(DEPTH, L.Nil) };
}
"#;
#[test]
fn walks_cover_nested_lists_and_full_literal_reports() {
    let (prelude, _) = LIST.split_once("fn main").unwrap();
    for n in [12, 256, 100_000, 1_000_000] {
        let output = exercise(&format!("{prelude}{OPERATIONS}"), n, false, 8192);
        assert_eq!(
            output,
            format!("{n} true false true true {n} {n} true {}", n + 1),
            "[memory.value.semantics]"
        );
    }
    for n in [12, 256, 100_000, 1_000_000] {
        let report = exercise(&format!("{prelude}{REPORT}"), n, true, 4096);
        assert_eq!(report, "reported", "[failures.try.passes_on]");
    }
}

#[test]
fn deep_tail_argument_captures_and_failure_releases() {
    let (prelude, _) = LIST.split_once("fn main").unwrap();
    let (helpers, _) = OPERATIONS.split_once("fn main").unwrap();
    let source = format!(
        "{prelude}{helpers}{}",
        r#"
fn probe_relocate(x: L) -> L { return x; }
fn main() -> ExitCode {
    with native_console();
    let n = DEPTH;
    let list = copy(n);
    let a = len(probe_relocate(list), 0i);
    let read = capture(n);
    let b = len(read(), 0i);
    let c = match catch bubble(4i, n) {
        Result.Err { error: Bad.Deep { list: deep } } => len(deep, 0i),
        Result.Ok { value } => value,
    };
    Console.print("{a} {b} {c}");
    return ExitCode.Success;
}
"#
    );
    assert_eq!(
        exercise(&source, 100_000, false, 64),
        "positioned",
        "[memory.defect.memory]"
    );
    for n in [100_000, 1_000_000] {
        assert_eq!(
            exercise(&source, n, false, 4096),
            format!("{n} {n} {n}"),
            "[memory.scope.free]"
        );
    }
}

#[test]
fn literal_output_exhaustion_reports_the_position_of_the_request() {
    let (prelude, _) = LIST.split_once("fn main").unwrap();
    let source = format!(
        "{prelude}{}",
        r#"
fn probe_literal(_: L) -> String {return "";}
fn main() -> ExitCode {
    with native_console();
    let list = build(DEPTH, L.Nil);
    let text = probe_literal(list);
    Console.print(text);
    return ExitCode.Success;
}
"#
    );
    assert_eq!(
        exercise(&source, 100_000, false, 64),
        "positioned",
        "[memory.defect.memory]"
    );
}

#[test]
fn nested_map_entries_and_record_siblings_keep_their_literal_order() {
    let (prelude, _) = LIST.split_once("fn main").unwrap();
    let source = format!(
        "{prelude}{}",
        r#"
type Row = { items: Array<L>, end: Int };
fn probe_literal(_: Map<Int, Row>) -> String {return "";}
fn main() -> ExitCode {
    with native_console();
    let both = #{1i: Row {items: [build(1i,L.Nil), L.Nil], end: 2i}, 3i: Row {items: [], end: 4i}};
    Console.print(probe_literal(both));
    return ExitCode.Success;
}
"#
    );
    assert_eq!(
        exercise(&source, 12, false, 128),
        "#{ 1i: Row { items: [L.Cons { head: 1i, tail: L.Nil }, L.Nil], end: 2i }, 3i: Row { items: [], end: 4i } }",
        "[host.test.report]"
    );
}
