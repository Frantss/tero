#[path = "support/frame.rs"]
mod frame;
mod support;

use frame::{Node, lower};
use tero_core::{BlockEnd, Expr, FailAction, FailExit, FunctionId, FunctionKind, Program};
use tero_wasm::{Mutation, emit_with_mutation};

const PRELUDE: &str = r#"from "@tero/host" import { Console, native_console };
fn probe_stack_top() -> Int { return 0i; }
fn probe_frame_mark() -> Int { return 0i; }
fn probe_parameter_0() -> Int { return 0i; }
fn probe_parameter_1() -> Int { return 0i; }
fn probe_parameter_2() -> Int { return 0i; }
fn probe_parameter_3() -> Int { return 0i; }
fn probe_parameter_4() -> Int { return 0i; }
fn probe_mapper_count() -> Int { return 0i; }
fn probe_mapper_head() -> Int { return 0i; }
fn probe_begin() -> Int { return 0i; }
fn probe_peak() -> Int { return 0i; }
fn probe_live() -> Int { return 0i; }
type Point = { x: Int, pad: Int };
fn probe_storage_address_point(_: Point) -> Int { return 0i; }
fn probe_storage_address_array(_: Array<Int>) -> Int { return 0i; }
fn probe_storage_address_string(_: String) -> Int { return 0i; }
"#;

const RESULTS: &str = r#"
fn make(x: Int) -> Point {
  let _ = Array.range(0i, 512i);
  return Point { x, pad: 0i };
}
fn main() -> ExitCode {
  with native_console();
  let _ = probe_begin();
  let p = make(7i);
  let live = probe_live();
  let _ = Array.repeat(42i, 1_024i);
  Console.print("{live} {p.x}");
  return ExitCode.Success;
}
"#;

const FAILURES: &str = r#"
type Stop = | End { n: Int };
fails Stop
fn loop(n: Int) -> Int {
  let bytes = Array.repeat(n, 512i);
  return match n {
    0i => fail Stop.End { n: Array.length(bytes) },
    _ => try loop(n - 1i),
  };
}
fn main() -> ExitCode {
  with native_console();
  let _ = probe_begin();
  let result = catch loop(1_000_000i);
  let live = probe_live();
  let peak = probe_peak();
  let size = match result {
    Result.Ok { value } => value,
    Result.Err { error: Stop.End { n } } => n,
  };
  let bounded = peak <= 1_048_576i;
  let released = live < 128i;
  Console.print("{size} {bounded} {released}");
  return ExitCode.Success;
}
"#;

const WRITTEN: &str = r#"
fn make(i: Int) -> Point {
  let _ = Array.range(0i, 8i);
  return Point { x: i, pad: 0i };
}
fn main() -> ExitCode {
  with native_console();
  let items = Array.map(Array.range(0i, 2_000i), (i) => make(i));
  let total = Array.reduce(items, 0i, (sum, p) => sum + p.x);
  Console.print("{total}");
  return ExitCode.Success;
}
"#;

const PINNED: &str = r#"
type Names = { items: Array<String> };
fn grow(n: Int, s: Names) -> Int {
  return match n {
    0i => {
      let peak = probe_peak();
      return match peak <= 1_048_576i { true => Array.length(s.items), false => -1i };
    },
    _ => grow(n - 1i, Names { items: Array.append(s.items, "x") }),
  };
}
fn main() -> ExitCode {
  with native_console();
  let _ = probe_begin();
  let k = grow(2_000i, Names { items: [] });
  Console.print("{k}");
  return ExitCode.Success;
}
"#;

const TWO_ROOTS: &str = r#"
needs Console
fn step(a: Point, b: Point, n: Int) -> Int {
  let x = probe_parameter_0();
  let y = probe_parameter_1();
  let mark = probe_frame_mark();
  let top = probe_stack_top();
  let separate = x != y and x >= mark and x < top and y >= mark and y < top;
  Console.print("{separate} {a.x} {b.x}");
  return match n {
    0i => b.x,
    _ => step(Point { x: 17i, ...a }, Point { x: b.x, ...b }, n - 1i),
  };
}
fn main() -> ExitCode {
  with native_console();
  let same = Point { x: 3i, pad: 0i };
  let result = step(same, same, 1i);
  Console.print("{result} {same.x}");
  return ExitCode.Success;
}
"#;

const GRAPH: &str = r#"
type Graph = { names: Array<String>, more: Array<String>, get: () => String };
fn probe_storage_address_graph(_: Graph) -> Int { return 0i; }
fn probe_storage_address_names(_: Array<String>) -> Int { return 0i; }
fn probe_storage_address_closure(_: () => String) -> Int { return 0i; }
fn duplicate(g: Graph) -> Graph { return g; }
needs Console
fn observe(g: Graph) -> Unit {
  let root = probe_storage_address_graph(g);
  let names = probe_storage_address_names(g.names);
  let more = probe_storage_address_names(g.more);
  let text = probe_storage_address_string(Option.value_or(Array.first(g.names), ""));
  let block = probe_storage_address_closure(g.get);
  let get = g.get;
  let capture = probe_storage_address_string(get());
  Console.print("{root} {names} {more} {text} {block} {capture}");
}
fn main() -> ExitCode {
  with native_console();
  let n = probe_begin();
  let name = "name {n}";
  let names = [name];
  let g = Graph { names, more: names, get: () => name };
  let start = probe_stack_top();
  let copy = duplicate(g);
  let end = probe_stack_top();
  Console.print("{start} {end}");
  observe(g);
  observe(copy);
  return ExitCode.Success;
}
"#;

const SLIDE: &str = r#"
fn step(p: Point, n: Int) -> Int {
  let _ = Array.range(0i, 32i);
  return match n {
    0i => probe_stack_top() - probe_frame_mark() + p.x,
    _ => step(Point { x: n, pad: 0i }, n - 1i),
  };
}
fn main() -> ExitCode {
  with native_console();
  let size = step(Point { x: 8i, pad: 0i }, 100i);
  Console.print("{size}");
  return ExitCode.Success;
}
"#;

const DEEP: &str = r#"
type Pair = { a: Point, b: Point };
fn step(p: Pair, n: Int) -> Int {
  let _ = Array.repeat(99i, 16i);
  let a = Point { x: n, pad: 0i };
  return match n {
    0i => p.a.x + p.b.x + probe_stack_top() - probe_frame_mark(),
    _ => step(Pair { a, b: a }, n - 1i),
  };
}
fn main() -> ExitCode {
  with native_console();
  let a = Point { x: 10i, pad: 0i };
  let size = step(Pair { a, b: a }, 100i);
  Console.print("{size}");
  return ExitCode.Success;
}
"#;

const MAPPERS: &str = r#"
type Stop = | End { n: Int };
fails Stop
fn step(n: Int, ok: Bool) -> Int {
  let saved = [n];
  return match n {
    0i => match ok {
      true => 123i,
      false => fail Stop.End { n: 0i },
    },
    _ => try step(n - 1i, ok) else (error) => match error {
      Stop.End { n: previous } => match saved {
        [value] => match value == previous + 1i {
          true => Stop.End { n: value },
          false => Stop.End { n: -1i },
        },
        _ => Stop.End { n: -1i },
      },
    },
  };
}
fn main() -> ExitCode {
  with native_console();
  let result = match catch step(10_000i, OK) {
    Result.Ok { value } => value,
    Result.Err { error: Stop.End { n } } => n,
  };
  let head = probe_mapper_head();
  Console.print("{result} {head}");
  return ExitCode.Success;
}
"#;

const IDENTITY: &str = r#"
type A = | First;
type B = | Second;
fails A, B
fn left(n: Int) -> Int {
  return match n {
    0i => fail A.First,
    _ => try right(n - 1i),
  };
}
fails A, B
fn right(n: Int) -> Int {
  return match n {
    0i => match probe_mapper_count() <= 2i { true => fail B.Second, false => 1i },
    _ => try left(n - 1i),
  };
}
fails A, B
fn main() -> ExitCode {
  with native_console();
  let value = try left(1_000_001i);
  Console.print("{value}");
  return ExitCode.Success;
}
"#;

fn reverse_failures(p: &mut Program) {
    let index = |name: &str| p.functions.iter().position(|f| f.name == name).unwrap();
    let left = index("left");
    let right = index("right");
    p.functions[right].fails.reverse();
    let mut routes = Vec::new();
    for ty in p.functions[left].fails.clone() {
        let id = FunctionId(p.functions.len() as u32);
        let mut mapper = support::function(
            support::declared(&format!("pass{}", ty.0), &[("error", ty)], &[], 0, ty, None),
            support::block(vec![], support::yield_operand(support::local(0))),
        );
        mapper.kind = FunctionKind::FunctionValue;
        p.functions.push(mapper);
        routes.push((ty, id));
    }
    for caller in [left, right] {
        let BlockEnd::Yield(expr) = &mut p.functions[caller].body.end else {
            panic!("yield")
        };
        let Expr::Switch(branch) = expr.as_mut() else {
            panic!("switch")
        };
        let BlockEnd::TailCall(tail) = &mut branch.default.as_mut().unwrap().end else {
            panic!("tail")
        };
        if caller == left {
            tail.call.on_failure.reverse();
        }
        for route in &mut tail.call.on_failure {
            let mapper = routes
                .iter()
                .find(|(ty, _)| *ty == route.failure)
                .unwrap()
                .1;
            route.action = FailAction::Map {
                mapper,
                captures: vec![],
                evidence: vec![],
                mapped: route.failure,
                exit: FailExit::Function,
                suspends: false,
            };
        }
    }
    p.finalize();
}

fn independent_graph(text: &str) -> bool {
    let addresses: Vec<i64> = text
        .split([' ', '|'])
        .filter_map(|s| s.parse().ok())
        .collect();
    let [
        start,
        end,
        root,
        names,
        more,
        text,
        block,
        capture,
        copy,
        items,
        other,
        string,
        closure,
        inside,
    ] = addresses[..]
    else {
        return false;
    };
    let before = [root, names, text, block];
    let after = [copy, items, string, closure];
    before.iter().all(|&a| a < start)
        && after.iter().all(|&a| (start..end).contains(&a))
        && names == more
        && items == other
        && text == capture
        && string == inside
        && end - start == 72
}

#[test]
fn every_frame_step_has_a_witness() {
    use Mutation::*;
    let mut node = Node::new();
    let ok = MAPPERS.replace("OK", "true");
    let bad = MAPPERS.replace("OK", "false");
    for (mutation, name, source, expected) in [
        (ResultRelease, "result after temporary", RESULTS, "16 7"),
        (
            FailureRelease,
            "million step failure",
            FAILURES,
            "512 true true",
        ),
        (
            OuterEntryCopy,
            "O2 two owned roots",
            TWO_ROOTS,
            "true 3 3|true 17 3|3 3",
        ),
        (DeepCopyUp, "O7 deep graph", DEEP, "178"),
        (RootSlide, "O7 moved record", SLIDE, "281"),
        (CopyDelta, "O4 overwritten scratch", RESULTS, "16 7"),
        (CopySharing, "O3 diamond", GRAPH, "graph"),
        (MapperCopyOut, "saved arrays", &bad, "10000 0"),
        (MapperReleaseOnSuccess, "mapper success", &ok, "123 0"),
        (MapperReleaseOnFailure, "mapper failure", &bad, "10000 0"),
        (IdentityCollapse, "identity frames", IDENTITY, "failure"),
        (WrittenSlots, "appended records", WRITTEN, "1999000"),
        (PinnedLimit, "replaced arrays", PINNED, "2000"),
    ] {
        let (mut program, sources) = lower(&format!("{PRELUDE}\n{source}"));
        if mutation == IdentityCollapse {
            reverse_failures(&mut program);
        }
        if mutation == CopySharing {
            let duplicate = program
                .functions
                .iter_mut()
                .find(|f| f.name == "duplicate")
                .unwrap();
            duplicate.instance.source = "$copy".into();
            duplicate.instance.type_args = vec![duplicate.result];
            program.finalize();
        }
        let mut run = |step| {
            let bytes = emit_with_mutation(&program, &sources, step)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            node.run(&bytes)
        };
        let matches = |output: &str| match expected {
            "graph" => independent_graph(output),
            "failure" => output.contains("B.Second"),
            _ => output == expected,
        };
        let observed = run(Observe);
        assert!(
            matches(&observed),
            "{name}: {observed} expected {expected}\n{}",
            program.dump()
        );
        let changed = run(mutation);
        assert!(
            !matches(&changed),
            "{name}: {mutation:?} survived with {changed}"
        );
    }
}

const ALL_MODES: &str = r#"
type Stop = | Wrapped { n: Int };
needs Console
fails Stop
fn step(n: Int, original: Array<Int>, pass: Point, acc: Point, current: Point) -> Int {
  let saved = [n];
  let prior = [pass];
  let mark = probe_frame_mark();
  let top = probe_stack_top();
  let a = probe_parameter_2();
  let b = probe_parameter_3();
  let c = probe_parameter_4();
  let before = probe_storage_address_array(original);
  let valid = Array.length(prior) == 1i and before < mark and a >= mark and a < top and b >= mark and b < top and c >= mark and c < top and a != b and a != c and b != c;
  return match valid, n {
    false, _ => -2i,
    true, 0i => {
      let peak = probe_peak();
      Console.print("{pass.x} {acc.x} {current.x} {peak}");
      fail Stop.Wrapped { n: 0i };
    },
    true, ..=-1i => { return try step(n + 1i, original, Point { x: n, pad: 0i }, acc, current); },
    true, _ => try step(n - 1i, original, pass, Point { x: acc.x + 1i, ...acc }, Point { x: n, pad: 0i }) else (error) => match error {
      Stop.Wrapped { n: previous } => match saved {
        [value] => match value == previous + 1i {
          true => Stop.Wrapped { n: value },
          false => Stop.Wrapped { n: -1i },
        },
        _ => Stop.Wrapped { n: -1i },
      },
    },
  };
}
fn main() -> ExitCode {
  with native_console();
  let original = [77i];
  let p = Point { x: 3i, pad: 0i };
  let _ = probe_begin();
  let result = match catch step(DEPTH, original, p, p, p) {
    Result.Ok { value } => value,
    Result.Err { error: Stop.Wrapped { n } } => n,
  };
  Console.print("{result} {p.x}");
  return ExitCode.Success;
}
"#;

#[test]
fn o7_all_modes_and_a_pending_mapper_survive_ten_thousand_transfers() {
    check_transfers(ALL_MODES);
}

#[test]
fn o7_suspension_keeps_all_five_modes_and_pending_mappers() {
    check_transfers(&ALL_MODES.replace(
        "  let saved = [n];",
        "  let _ = Console.read_line();\n  let saved = [n];",
    ));
}

fn check_transfers(source: &str) {
    let mut node = Node::new();
    let mut peaks = Vec::new();
    for (depth, n) in [("100i", 100), ("10_000i", 10000)] {
        let (p, sources) = lower(&format!("{PRELUDE}\n{}", source.replace("DEPTH", depth)));
        let dump = p.dump();
        let step = dump
            .lines()
            .find(|line| {
                line.contains("tailcall") && line.contains("map ") && line.contains("reuses")
            })
            .unwrap_or_else(|| panic!("{dump}"));
        for mode in [
            "scalar",
            "borrowed",
            "owned_pass_through",
            "reuses",
            "fresh",
        ] {
            assert!(step.contains(mode), "{step} lacks {mode}");
        }
        assert!(
            step.contains(", l2,"),
            "pinned pass must not be marked last-use: {step}"
        );
        assert!(dump.contains("_copy"), "{dump}");
        let output = node.run(&emit_with_mutation(&p, &sources, Mutation::Observe).unwrap());
        let (line, result) = output.split_once('|').unwrap_or_else(|| panic!("{output}"));
        let (observed, peak) = line.rsplit_once(' ').unwrap();
        assert_eq!(
            observed,
            format!("3 {} 1", n + 3),
            "[memory.value.semantics]"
        );
        assert_eq!(result, format!("{n} 3"), "[failures.try.passes_on]");
        peaks.push(peak.parse::<u32>().unwrap());
    }
    assert_eq!(peaks[0], peaks[1], "[functions.tail.guaranteed]");
}

#[test]
fn non_tail_construction_keeps_only_the_returned_array_and_elements() {
    let mut node = Node::new();
    for (ty, item, get, size) in [
        ("Int", "n", "value", 8),
        ("Point", "Point { x: n, pad: 0i }", "value.x", 20),
    ] {
        let source = format!(
            r#"{PRELUDE}
fn build(n: Int) -> Array<{ty}> {{
  return match n {{
    0i => Array.empty<{ty}>(),
    _ => Array.append(build(n - 1i), {item}),
  }};
}}
fn main() -> ExitCode {{
  with native_console();
  let _ = probe_begin();
  let items = build(5_000i);
  let live = probe_live();
  let count = Array.length(items);
  let sum = Array.reduce(items, 0i, (acc, value) => acc + {get});
  Console.print("{{count}} {{sum}} {{live}}");
  return ExitCode.Success;
}}
"#
        );
        let (program, sources) = lower(&source);
        let output = node.run(&tero_wasm::emit(&program, &sources).unwrap());
        let live = output
            .strip_prefix("5000 12502500 ")
            .unwrap_or_else(|| panic!("{ty}: {output}"))
            .parse::<usize>()
            .unwrap();
        assert!(
            live <= size * 5000 + 8192,
            "[memory.scope.return] {ty}: {live}"
        );
    }
}

#[test]
fn caught_failures_release_across_segments_after_cleanup() {
    let source = r#"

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
  let _ = probe_begin();
  REPEAT
  let _ = repeat(1_000i);
  let peak = probe_peak();
  Console.print("{peak}");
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
    let (program, sources) = lower(&format!("{PRELUDE}\n{}", source.replace("REPEAT", &body)));
    let bytes = emit_with_mutation(&program, &sources, Mutation::Observe).unwrap();
    let output = Node::new().run(&bytes);
    let (lines, peak) = output
        .rsplit_once('|')
        .unwrap_or_else(|| panic!("{output}"));
    assert_eq!(
        lines,
        expected.trim_end().replace('\n', "|"),
        "[capabilities.cleanup.runs]"
    );
    let peak = peak.parse::<u32>().unwrap();
    assert!(
        (1_048_576..=4_194_304).contains(&peak),
        "[memory.scope.free] {peak}"
    );
}
