#[path = "support/frame.rs"]
mod frame;
mod support;

use frame::{lower, optimized_runtime};
use std::process::Command;
use tero_wasm::{Mutation, emit, emit_with_mutation};

const PRELUDE: &str = r#"from "@tero/host" import { Console, native_console };
fn probe_begin() -> Int { return 0i; }
fn probe_live() -> Int { return 0i; }
fn probe_peak() -> Int { return 0i; }
type Input = { x: Int, y: Int };
type Acc = { x: Int, y: Int, z: Int };
"#;

const SUM: &str = r#"
fn go(n: Int, sum: Int) -> Int {
  return match n { 0i => sum, _ => go(n - 1i, sum + n) };
}"#;

const APPEND: &str = r#"
fn go(n: Int, items: Array<Int>) -> Array<Int> {
  return match n { 0i => items, _ => go(n - 1i, Array.append(items, n)) };
}"#;

const FOLD: &str = r#"
fn go(items: Array<Input>, a: Acc) -> Acc {
  return match items {
    [] => a,
    [p, ...rest] => go(rest, Acc { ...a, x: a.x + p.x, y: a.y + p.y, z: a.z + 1i }),
  };
}"#;

const TEXT: &str = r#"
fn go(n: Int, text: String) -> String {
  let piece = String.repeat("x", 3i);
  return match n { 0i => text, _ => go(n - 1i, "{text}{piece}") };
}"#;

const MUTUAL: &str = r#"
fn go(n: Int, a: Input) -> Input {
  return match n {
    0i => a,
    _ => next(n - 1i, Input { ...a, x: a.x + Int.sum(Array.repeat(n, 8i)), y: a.y + 1i }),
  };
}
fn next(n: Int, a: Input) -> Input {
  return match n {
    0i => a,
    _ => go(n - 1i, Input { ...a, x: a.x + Int.sum(Array.repeat(n, 8i)), y: a.y + 1i }),
  };
}"#;

const LARGE: &str = r#"
fn go(n: Int, a: Acc) -> Acc {
  return match n {
    0i => a,
    _ => go(n - 1i, Acc { ...a, x: a.x + Int.sum(Array.repeat(n, 512i)), y: a.y + 1i, z: a.z + 1i }),
  };
}"#;

const TWO: &str = r#"
type Pair = { a: Array<Int>, b: Array<Int> };
fn go(n: Int, a: Array<Int>, b: Array<Int>) -> Pair {
  return match n {
    0i => Pair { a, b },
    _ => go(n - 1i, Array.append(a, n), Array.append(b, 2i * n + 1i)),
  };
}"#;

const MAP: &str = r#"
fn go(n: Int, map: Map<Int, Int>) -> Map<Int, Int> {
  return match n {
    0i => map,
    _ => go(n - 1i, Map.insert(map, n, n + 1i)),
  };
}"#;

const STRINGS: &str = r#"
fn go(n: Int, items: Array<String>) -> Array<String> {
  return match n { 0i => items, _ => go(n - 1i, Array.append(items, "x")) };
}"#;

const RECORDS: &str = r#"
fn go(n: Int, items: Array<Input>) -> Array<Input> {
  return match n { 0i => items, _ => go(n - 1i, Array.append(items, Input { x: n, y: n })) };
}"#;

fn source(name: &str, n: u64) -> (String, u64) {
    let sum = n * (n + 1) / 2;
    let (body, call, check, expected) = match name {
        "P1" => (SUM, "go(n, 0i)", "answer", sum),
        "P2" => (APPEND, "go(n, Array.empty<Int>())", "Int.sum(answer)", sum),
        "P3" => (
            FOLD,
            "go(input, Acc { x: 0i, y: 0i, z: 0i })",
            "answer.x + answer.y + answer.z",
            n * 4,
        ),
        "P4" => (TEXT, "go(n, \"\")", "String.length(answer)", n * 3),
        "P5" => (
            MUTUAL,
            "go(n, Input { x: 0i, y: 0i })",
            "answer.x + answer.y",
            8 * sum + n,
        ),
        "P6" => (
            LARGE,
            "go(n, Acc { x: 0i, y: 0i, z: 0i })",
            "answer.x + answer.y + answer.z",
            512 * sum + n * 2,
        ),
        "P7" => (
            TWO,
            "go(n, Array.empty<Int>(), Array.empty<Int>())",
            "Int.sum(answer.a) + Int.sum(answer.b)",
            3 * sum + n,
        ),
        "Map" => (
            MAP,
            "go(n, Map.empty<Int, Int>())",
            "Map.size(answer) + Option.value_or(Map.get(answer, n), 0i)",
            2 * n + 1,
        ),
        "Strings" => (
            STRINGS,
            "go(n, Array.empty<String>())",
            "String.length(String.join(answer, \"\"))",
            n,
        ),
        "Records" => (
            RECORDS,
            "go(n, Array.empty<Input>())",
            "Array.reduce(answer, 0i, (s, p) => s + p.x + p.y)",
            2 * sum,
        ),
        _ => unreachable!(),
    };
    let setup = if name == "P3" {
        "let input = Array.repeat(Input { x: 1i, y: 2i }, n);"
    } else {
        ""
    };
    let count = match n {
        1000 => "1_000i",
        10000 => "10_000i",
        100000 => "100_000i",
        1000000 => "1_000_000i",
        _ => unreachable!(),
    };
    (
        format!(
            r#"{PRELUDE}
{body}
fn main() -> ExitCode {{
  with native_console();
  let n = {count};
  {setup}
  let _ = probe_begin();
  Console.print("start");
  let answer = {call};
  Console.print("stop");
  let peak = probe_peak();
  let live = probe_live();
  let result = {check};
  Console.print("{{result}} {{peak}} {{live}}");
  return ExitCode.Success;
}}
"#
        ),
        expected,
    )
}

fn run(bytes: &[u8], expected: u64) -> (u64, u64, f64) {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("spike.wasm");
    std::fs::write(&path, bytes).unwrap();
    let result = Command::new("node")
        .args([
            "--no-liftoff",
            "--input-type=module",
            "-e",
            include_str!("support/measure.mjs"),
        ])
        .current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web"))
        .arg(path)
        .arg(optimized_runtime())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let line = String::from_utf8(result.stdout).unwrap();
    let mut parts = line.split_whitespace();
    assert_eq!(
        parts.next().unwrap().parse::<u64>().unwrap(),
        expected,
        "[memory.value.semantics]"
    );
    (
        parts.next().unwrap().parse().unwrap(),
        parts.next().unwrap().parse().unwrap(),
        parts.next().unwrap().parse().unwrap(),
    )
}

#[test]
fn spikes() {
    let measure = std::env::var_os("TERO_MEASURE_FRAMES").is_some();
    for name in [
        "P1", "P2", "P3", "P4", "P5", "P6", "P7", "Map", "Strings", "Records",
    ] {
        let sizes: &[u64] = match name {
            "Strings" | "Records" => &[1000],
            "P1" | "P3" | "P5" | "P6" => &[1000, 10000, 100000, 1000000],
            _ => &[1000, 10000, 100000],
        };
        for &n in sizes {
            let (text, expected) = source(name, n);
            let (program, map) = lower(&text);
            let observed = emit_with_mutation(&program, &map, Mutation::Observe).unwrap();
            let (peak, live, _) = run(&observed, expected);
            let limit = match name {
                "P1" => 0,
                "P2" | "Map" => live * 5 / 2,
                "P3" => 64,
                "P4" => 2 * live + 16,
                "P5" => 256,
                "P6" => 8192,
                "P7" => 4 * live,
                "Strings" | "Records" => 2 * live,
                _ => unreachable!(),
            };
            assert!(
                peak <= limit,
                "[memory.scope.free] {name} n={n}: {peak} > {limit}, result {live}"
            );

            if measure {
                let bytes = emit(&program, &map).unwrap();
                let mut times = vec![run(&bytes, expected).2];
                let repetitions = if times[0] < 50.0 {
                    11
                } else if times[0] < 500.0 {
                    7
                } else if times[0] < 3000.0 {
                    5
                } else {
                    3
                };
                for _ in 1..repetitions {
                    times.push(run(&bytes, expected).2);
                }
                times.sort_by(f64::total_cmp);
                let median = times[times.len() / 2];
                eprintln!("{name} n={n} peak={peak} result={live} median={median:.4}ms");
            }
        }
    }
}
