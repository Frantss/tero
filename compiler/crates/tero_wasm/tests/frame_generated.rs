#[path = "support/frame.rs"]
mod frame;
#[path = "support/clock.rs"]
pub mod sample;
mod support;
#[path = "support/tasks.rs"]
mod tasks;

use frame::{Node, lower};
use std::cell::RefCell;
use tero_core::Program;

mod eval {
    include!("../../tero_lower/tests/ownership/eval.rs");

    use super::{Node, lower};
    #[test]
    fn suspension_at_random_depths_matches_the_evaluator() {
        let mut node = Node::stepping(0);
        for seed in generate::environment_seeds(0, 256) {
            let mut rng = generate::Seed(seed);
            let body = match seed % 4 {
                0 => rng.loops(),
                1 => rng.mappers(seed % 8 == 1, seed % 16 < 8),
                2 => rng.handling(),
                _ => rng.strings(),
            };
            let pure = generate::compile(&body);
            let expected = expected(&pure);
            let mut waiting = String::new();
            let body = body
                .replace("needs Store\n", "needs Store, Console\n")
                .replace(
                    "fails Broken\n",
                    if body.contains("needs Store") {
                        "fails Broken\n"
                    } else {
                        "needs Console\nfails Broken\n"
                    },
                );
            for line in body.lines() {
                if line.starts_with("fn ") && !line.starts_with("fn descend(") {
                    waiting.push_str("needs Console\n");
                }
                let trimmed = line.trim_start();
                if (trimmed.starts_with("let ") || trimmed.starts_with("return "))
                    && rng.next(3) == 0
                {
                    waiting.push_str(&format!("let _ = pause({}i);\n", rng.next(13)));
                }
                waiting.push_str(line);
                waiting.push('\n');
                if trimmed.starts_with("fn ") {
                    waiting.push_str(&format!("let _ = pause({}i);\n", rng.next(13)));
                }
            }
            let source = format!(
                r#"from "@tero/host" import {{ Console, native_console }};
type P = {{ x: Int, y: Int }};
type W = {{ inner: P }};
type Nest = {{ item: W }};
fn keep(p: P) -> () => P {{ return () => p; }}
effect Store {{ read() -> P; }}
handler holder(initial: P) -> Store {{
  read() {{ return initial; }}
}}
needs Store
fn fetch() -> P {{ return Store.read(); }}
type Broken = | Bad {{ code: Int }};
needs Console
fn pause(depth: Int) -> Int {{
  return match depth {{
    0i => {{
      let _ = Console.read_line();
      return 0i;
    }},
    _ => 1i + pause(depth - 1i),
  }};
}}
{waiting}
fn main() -> ExitCode {{
  with native_console();
  let result = sample();
  Console.print("{{result}}");
  return ExitCode.Success;
}}
"#
            );
            let (program, sources) = lower(&source);
            let bytes = tero_wasm::emit(&program, &sources)
                .unwrap_or_else(|e| panic!("seed {seed}: {e}\n{source}"));
            let result = node.run(&bytes);
            let (waits, actual) = result.split_once(':').unwrap();
            assert!(waits.parse::<usize>().unwrap() >= 2);
            assert_eq!(actual, expected.to_string(), "seed {seed}\n{source}");
        }
    }
    #[test]
    fn random_suspensions_and_scope_cancellation_match_the_evaluator() {
        use super::support::{Host, exit_line, printed, run_everywhere};
        use std::fmt::Write;
        let mut rng = generate::Seed(12014);
        let mut checks = String::new();
        let mut answers = String::new();
        for index in 0..64 {
            let a = 1 + rng.next(30);
            let b = 1 + rng.next(30);
            let c = 1 + rng.next(30);
            let limit = 1 + rng.next(21);
            let factor = 1 + rng.next(23);
            let pure = generate::compile(&format!(
                r#"
fn sooner(a:Int,b:Int) -> Int {{
    return match a < b {{ true => a, false => b }};
}}
fn sample() -> Int {{
    let first=sooner({a}i,sooner({b}i,{c}i));
    return match first < {limit}i {{ true => first * {factor}i, false => 0i }};
}}"#
            ));
            writeln!(answers, "{}", expected(&pure)).unwrap();
            writeln!(checks,"    let v{index} = timed([{a}i, {b}i, {c}i], {limit}i, {factor}i);\n    Console.print(\"{{v{index}}}\");").unwrap();
        }
        let source = format!(
            r#"
needs Clock
fn pause(left:Int) -> Int {{
    Clock.wait(Duration.nanoseconds(1i));
    return match left {{ 1i => 0i, _ => pause(left - 1i) }};
}}
needs Clock
fn run(n:Int, factor:Int) -> Result<Int, Int> {{
    let _ = pause(n);
    return Result.Ok {{ value: n * factor }};
}}
needs Clock, Tasks
fn race(items:Array<Int>, factor:Int) -> Int {{
    let result=Tasks.first(items, 3i, (n) => run(n,factor));
    return match result {{
        Result.Ok {{ value }} => value,
        Result.Err {{ error }} => Array.length(error),
    }};
}}
needs Clock, Tasks
fn timed(items:Array<Int>, limit:Int, factor:Int) -> Int {{
    let result=catch Tasks.within(Duration.nanoseconds(limit), () => race(items,factor));
    return match result {{
        Result.Ok {{ value }} => value,
        Result.Err {{ error: TimedOut.After {{ ... }} }} => 0i,
    }};
}}
needs Clock, Tasks, Console
fn exercise() -> ExitCode {{
{checks}
    return ExitCode.Success;
}}"#
        );
        let bytes = super::tasks::native(&source);
        let (out, events) = printed(&run_everywhere(
            "task-differential",
            &bytes,
            &Host::FakeClock,
        ));
        assert_eq!(
            events.last(),
            Some(&exit_line(0)),
            "[tasks.scope.own] {:?}",
            events.last()
        );
        assert_eq!(
            out, answers,
            "[tasks.first.form] [tasks.within.form] [tasks.cancel.scope]"
        );
    }
    #[test]
    fn random_queues_match_core_machine_callbacks() {
        use super::support::{Host, exit_line, printed, run_everywhere};
        use std::fmt::Write;
        let reference = include_str!("../../../../spec/reference/13-machines.md");
        let machine = reference[reference.find("type TurnstileEvent").unwrap()..]
            .split_once("type LampEvent")
            .unwrap()
            .0;
        let mut rng = generate::Seed(1313);
        let mut actions = String::new();
        let mut batches = Vec::new();
        for i in 0..64 {
            let mut events = Vec::new();
            for _ in 0..=rng.next(20) {
                let event = rng.next(2);
                events.push(event as i64);
                let name = ["Coin", "Push"][event];
                writeln!(
                    actions,
                    "    let _ = catch Turnstile.send(t, TurnstileEvent.{name});"
                )
                .unwrap();
            }
            writeln!(actions,r#"    let row{i}=catch Turnstile.snapshot(t);
    let n{i}=match row{i} {{ Result.Ok {{ value }} => value.context.passes, Result.Err {{ error:MachineEnded.Ended }} => -1i }};
    Console.print("{{n{i}}}");"#).unwrap();
            batches.push(events);
        }
        let (program, sources) = lower(&format!(
            r#"from "@tero/host" import {{ Console, native_console }};
{machine}
fn main() -> ExitCode {{
    with native_console();
    with Turnstile.run();
    let t=Turnstile.start();
{actions}
    return ExitCode.Success;
}}"#
        ));
        let machine = &program.machines[0];
        let initial = machine.initial.unwrap();
        let mut vm = Vm {
            program: &program,
            reuse: false,
            stack: Stack::default(),
            frame: Frame::new(program.function(initial), 0),
        };
        let params = vm.stack.alloc(Kind::Record, vec![]);
        let mut context = vm
            .invoke(Entry {
                id: initial,
                args: vec![params.clone()],
                captures: vec![],
                evidence: vec![],
            })
            .unwrap();
        let mut fields = vm.stack.alloc(Kind::Record, vec![]);
        let mut state = machine.start;
        let mut answers = String::new();
        for batch in batches {
            for event in batch {
                let id = machine.states[state as usize].on_event.unwrap();
                let value = vm
                    .invoke(Entry {
                        id,
                        args: vec![params.clone(), context, fields.clone(), Value::Num(event)],
                        captures: vec![],
                        evidence: vec![],
                    })
                    .unwrap();
                let cell = vm.stack.cell(&value).unwrap();
                let Kind::Variant(tag) = cell.kind else {
                    panic!("[machines.target.type]")
                };
                context = cell.fields[0].clone();
                if tag != 0 {
                    state = tag - 1;
                    fields = cell.fields[1].clone();
                }
            }
            writeln!(
                answers,
                "{}",
                vm.stack.cell(&context).unwrap().fields[0].number().unwrap()
            )
            .unwrap();
        }
        let bytes = tero_wasm::emit(&program, &sources).unwrap();
        let (out, events) = printed(&run_everywhere("machine-differential", &bytes, &Host::Web));
        assert_eq!(events, [exit_line(0)], "[machines.on.one_at_a_time]");
        assert_eq!(out, answers, "[machines.snapshot.call] [machines.set.form]");
    }
    pub fn expected(program: &Program) -> i64 {
        run(program, generate::root(program, "sample"), false).unwrap()
    }
}

thread_local! {
    static NODE:RefCell<Node>=RefCell::new(Node::new());
}

fn project(source: &str) -> Program {
    let Some((body, _)) = source.split_once("fn main()") else {
        panic!("missing generated entry")
    };
    if !body.contains("// seed ") {
        return lower(source).0;
    }
    let main = r#"fn main() -> ExitCode {
  with native_console();
  let result = sample();
  Console.print("{result}");
  return ExitCode.Success;
}"#;
    let (program, sources) = lower(&format!(
        "from \"@tero/host\" import {{ Console, native_console }};\n{body}{main}"
    ));
    let expected = eval::expected(&program);
    let bytes = tero_wasm::emit(&program, &sources).unwrap_or_else(|err| panic!("{err}\n{source}"));
    let actual = NODE.with_borrow_mut(|node| node.run(&bytes));
    assert_eq!(
        actual,
        expected.to_string(),
        "[memory.value.semantics]\n{source}"
    );
    program
}
