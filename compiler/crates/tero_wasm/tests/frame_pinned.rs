#[path = "support/frame.rs"]
mod frame;

use frame::{Node, lower};
use tero_core::{Block, BlockEnd, Expr, Program, Stmt};
use tero_wasm::{Mutation, emit_with_mutation};

const PRELUDE: &str = r#"from "@tero/host" import { Console, native_console };
fn probe_begin() -> Int { return 0i; }
fn probe_peak() -> Int { return 0i; }
fn probe_live() -> Int { return 0i; }
type Doc = { names: Array<String>, count: Int };
type Node = { id: Int, tags: Array<String> };
type Out = { answer: Int, most: Int };
type L = | Nil | Cons { head: String, tail: L };
fn higher(a: Int, b: Int) -> Int { return match a > b { true => a, false => b }; }
fn length(list: L, k: Int) -> Int { return match list { L.Nil => k, L.Cons { head: _, tail } => length(tail, k + 1i) }; }
"#;

fn clear_frontiers(program: &mut Program) {
    fn block(b: &mut Block) {
        for statement in &mut b.statements {
            let (Stmt::Let { value, .. } | Stmt::Do { value, .. }) = statement;
            expr(value);
        }
        match &mut b.end {
            BlockEnd::TailCall(tail) => tail.frontiers.clear(),
            BlockEnd::Yield(value) => expr(value),
            _ => {}
        }
    }
    fn expr(e: &mut Expr) {
        match e {
            Expr::Switch(s) => {
                for case in &mut s.cases {
                    block(&mut case.body);
                }
                if let Some(d) = &mut s.default {
                    block(d);
                }
            }
            Expr::If {
                then, otherwise, ..
            } => {
                block(then);
                block(otherwise);
            }
            Expr::Block(b) => block(b),
            Expr::With(w) => block(&mut w.body),
            Expr::Catch(c) => block(&mut c.body),
            _ => {}
        }
    }
    for function in &mut program.functions {
        block(&mut function.body);
    }
}

fn source(params: &str, base: &str, step: &str, initial: &str, n: u64) -> String {
    looping(
        params,
        base,
        &format!("run(n - 1i, top, {step})"),
        initial,
        n,
    )
}

fn looping(params: &str, base: &str, again: &str, initial: &str, n: u64) -> String {
    let count = n.to_string();
    let mut grouped = String::new();
    for (i, digit) in count.chars().enumerate() {
        if i > 0 && (count.len() - i).is_multiple_of(3) {
            grouped.push('_');
        }
        grouped.push(digit);
    }
    format!(
        r#"{PRELUDE}
fn run(n: Int, most: Int, {params}) -> Out {{
  let top = higher(most, probe_live());
  return match n {{
    0i => Out {{ answer: {base}, most: top }},
    _ => {again},
  }};
}}
fn main() -> ExitCode {{
  with native_console();
  let _ = probe_begin();
  let out = run({grouped}i, 0i, {initial});
  let peak = probe_peak();
  Console.print("{{out.answer}} {{peak}} {{out.most}}");
  return ExitCode.Success;
}}
"#
    )
}

fn measure(node: &mut Node, text: &str, cleared: bool) -> (i64, u64, u64) {
    let (mut program, sources) = lower(text);
    if cleared {
        clear_frontiers(&mut program);
    }
    let bytes = emit_with_mutation(&program, &sources, Mutation::Observe)
        .unwrap_or_else(|e| panic!("{e}\n{text}"));
    let line = node.run(&bytes);
    let parts: Vec<&str> = line.split_whitespace().collect();
    assert_eq!(parts.len(), 3, "{line}\n{text}");
    (
        parts[0].parse().unwrap(),
        parts[1].parse().unwrap(),
        parts[2].parse().unwrap(),
    )
}

const LOOPS: &[(&str, &str, &str, &str, &str, i64)] = &[
    (
        "label",
        "doc: Doc, label: String",
        "doc.count + String.length(label)",
        "Doc { count: doc.count + 1i, ...doc }, \"step {n}\"",
        "Doc { names: [\"x\"], count: 0i }, \"\"",
        6,
    ),
    (
        "range",
        "doc: Doc, items: Array<Int>",
        "doc.count + Array.length(items)",
        "Doc { count: doc.count + 1i, ...doc }, Array.range(0i, 100i)",
        "Doc { names: [\"x\"], count: 0i }, []",
        100,
    ),
];

#[test]
fn a_replaced_flat_value_does_not_stay_pinned() {
    let mut node = Node::new();
    for &(name, params, base, step, initial, extra) in LOOPS {
        let reference = source(params, base, step, initial, 1_000);
        let (_, flat, most) = measure(&mut node, &reference, true);
        for n in [1_000, 10_000, 100_000, 1_000_000] {
            let text = source(params, base, step, initial, n);
            let (answer, peak, _) = measure(&mut node, &text, false);
            eprintln!("{name} n={n}: peak {peak} (frontiers cleared {flat}), live at most {most}");
            assert_eq!(answer, n as i64 + extra, "[memory.value.semantics] {name}");
            assert!(
                peak <= 5 * most + 16_384,
                "[memory.scope.free] {name} n={n}: peak {peak}, live at most {most}"
            );
        }
    }
}

#[test]
#[ignore = "slow"]
fn a_reset_accumulator_releases_what_it_dropped() {
    let mut node = Node::new();
    let params = "acc: Array<Node>, doc: Doc";
    let base = "Array.length(acc) + doc.count";
    let again = "match Int.remainder(n, 5_000i) { 0i => run(n - 1i, top, [Node { id: n, tags: [] }], Doc { names: [\"r\"], ...doc }), _ => run(n - 1i, top, Array.append(acc, Node { id: n, tags: [\"t\"] }), Doc { count: doc.count + 1i, ...doc }) }";
    let text = looping(
        params,
        base,
        again,
        "[], Doc { names: [\"x\"], count: 0i }",
        50_000,
    );
    let (answer, peak, _) = measure(&mut node, &text, false);
    let (expected, flat, most) = measure(&mut node, &text, true);
    eprintln!("reset: peak {peak} (frontiers cleared {flat}), live at most {most}");
    assert_eq!(answer, expected, "[memory.value.semantics]");
    assert!(
        peak <= 2 * most,
        "[memory.scope.free] reset: peak {peak}, live at most {most}"
    );
}

#[test]
fn a_whole_iteration_restarts_the_pinned_region_from_what_it_kept() {
    let mut node = Node::new();
    let text = format!(
        r#"{PRELUDE}
fn run(n: Int, acc: Array<Node>, doc: Doc, label: String) -> Out {{
  return match n {{
    0i => Out {{ answer: Array.length(acc) + doc.count + String.length(label), most: probe_live() }},
    25_000i => run(n - 1i, [], Doc {{ names: ["r"], ...doc }}, label),
    _ => match n > 25_000i {{
      true => run(n - 1i, Array.append(acc, Node {{ id: n, tags: ["t"] }}), Doc {{ count: doc.count + 1i, ...doc }}, "s{{n}}"),
      false => run(n - 1i, acc, Doc {{ count: doc.count + 1i, ...doc }}, "s{{n}}"),
    }},
  }};
}}
fn main() -> ExitCode {{
  with native_console();
  let _ = probe_begin();
  let out = run(50_000i, [], Doc {{ names: ["x"], count: 0i }}, "");
  let peak = probe_peak();
  Console.print("{{out.answer}} {{peak}} {{out.most}}");
  return ExitCode.Success;
}}
"#
    );
    let (answer, peak, pinned) = measure(&mut node, &text, false);
    eprintln!("after a whole reset: {pinned} bytes pinned at the end, peak {peak}");
    assert_eq!(answer, 49_999 + 2, "[memory.value.semantics]");
    assert!(
        pinned <= 16_384,
        "[memory.scope.free] {pinned} bytes pinned after the reset"
    );
}

struct Seed(u64);

impl Seed {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

#[test]
fn peak_memory_stays_within_five_times_peak_live_for_mixed_tail_arguments() {
    let mut node = Node::new();
    for seed in 0..48 {
        let mut rng = Seed(seed);
        let mut params = Vec::new();
        let mut base = vec!["0i".to_string()];
        let mut steps = Vec::new();
        let mut initial = Vec::new();
        let reset = 50 + rng.next(400);
        match rng.next(3) {
            0 => {
                params.push("acc: Array<Node>");
                base.push("Array.length(acc)".into());
                steps.push(format!("match Int.remainder(n, {reset}i) {{ 0i => [], _ => Array.append(acc, Node {{ id: n, tags: [\"t{{n}}\"] }}) }}"));
                initial.push("[]");
            }
            1 => {
                params.push("acc: L");
                base.push("length(acc, 0i)".into());
                steps.push(format!("match Int.remainder(n, {reset}i) {{ 0i => L.Nil, _ => L.Cons {{ head: \"h{{n}}\", tail: acc }} }}"));
                initial.push("L.Nil");
            }
            _ => {}
        }
        match rng.next(3) {
            0 => {
                params.push("doc: Doc");
                base.push("doc.count".into());
                steps.push("Doc { count: doc.count + 1i, ...doc }".into());
                initial.push("Doc { names: [\"x\"], count: 0i }");
            }
            1 => {
                params.push("doc: Doc");
                base.push("Array.length(doc.names)".into());
                steps.push(
                    "Doc { names: Array.take(Array.append(doc.names, \"n{n}\"), 32i), ...doc }"
                        .into(),
                );
                initial.push("Doc { names: [], count: 0i }");
            }
            _ => {}
        }
        match rng.next(3) {
            0 => {
                params.push("label: String");
                base.push("String.length(label)".into());
                steps.push(format!("\"{}{{n}}\"", "x".repeat(rng.next(40) as usize)));
                initial.push("\"\"");
            }
            1 => {
                params.push("items: Array<Int>");
                base.push("Array.length(items)".into());
                steps.push(format!("Array.range(0i, {}i)", 1 + rng.next(120)));
                initial.push("[]");
            }
            _ => {}
        }
        if rng.next(2) == 0 {
            params.push("index: Map<Int, Array<String>>");
            base.push("Map.size(index)".into());
            steps.push("Map.insert(index, Int.remainder(n, 8i), [\"m{n}\"])".into());
            initial.push("#{}");
        }
        if params.is_empty() {
            continue;
        }
        let n = 2_000 + rng.next(8_000);
        let text = source(
            &params.join(", "),
            &base.join(" + "),
            &steps.join(", "),
            &initial.join(", "),
            n,
        );
        let (answer, peak, _) = measure(&mut node, &text, false);
        let (expected, _, most) = measure(&mut node, &text, true);
        assert_eq!(
            answer, expected,
            "[memory.value.semantics] seed {seed}\n{text}"
        );
        eprintln!("seed {seed}: peak {peak}, live at most {most}");
        assert!(
            peak <= 5 * most + 16_384,
            "[memory.scope.free] seed {seed}: peak {peak}, live at most {most}\n{text}"
        );
    }
}
