#[path = "support/frame.rs"]
mod frame;
mod support;

use frame::{Node, lower};
use support::*;
use tero_core::{EvidenceRef, Expr, RegionId};

fn emit(source: &str) -> Vec<u8> {
    let (program, sources) = lower(&format!(
        "from \"@tero/host\" import {{ Console, native_console }};\n{source}"
    ));
    let bytes = tero_wasm::emit(&program, &sources).unwrap();
    wasmparser::Validator::new_with_features(features())
        .validate_all(&bytes)
        .unwrap();
    bytes
}

fn run(bytes: &[u8], cancel: u32) -> String {
    Node::stepping(cancel).run(bytes)
}

#[test]
fn resumes_three_callers_at_their_own_continuations() {
    let mut functions = vec![];
    let mut previous = None;
    for i in 0..3 {
        let evidence = EvidenceRef::Param(0);
        let mut statements = vec![print(evidence, string(&format!("down{i}")))];
        statements.push(let_(
            0,
            previous
                .map(Expr::Call)
                .unwrap_or_else(|| Expr::Operand(string("leaf"))),
        ));
        statements.push(print(evidence, local(0)));
        let mut f = function(
            declared(
                &format!("level{i}"),
                &[],
                &[("answer", STRING)],
                1,
                STRING,
                None,
            ),
            block(statements, yield_operand(string(&format!("up{i}")))),
        );
        f.suspends = true;
        functions.push(f);
        let mut invoke = call(i, vec![], vec![evidence], STRING);
        invoke.suspends = true;
        previous = Some(invoke);
    }
    let installed = EvidenceRef::Installed(RegionId(0));
    let mut invoke = previous.unwrap();
    invoke.evidence = vec![installed];
    let mut main = console_main(
        &[("answer", STRING)],
        vec![let_(1, Expr::Call(invoke)), print(installed, local(1))],
        exit_success(),
    );
    main.suspends = true;
    functions.push(main);
    assert_eq!(
        run(&emit_valid(&program(functions, 3)), 0),
        "7:down2|down1|down0|leaf|up0|up1|up2"
    );
}

#[test]
fn cancelling_bypasses_the_body_but_waits_for_each_cleanup() {
    let bytes = emit(
        r#"
effect Count { number() -> Int; size() -> Int; }
needs Console
handler counter(step: Int) -> Count {
  number() {
    let _ = Console.read_line();
    return step;
  }
  size() { return step; }
  cleanup {
    Console.print("closing {step}");
    let _ = Console.read_line();
    Console.print("closed {step}");
  }
}

needs Console
fn inside() -> Int {
  with counter(2i);
  let value = Count.number();
  Console.print("value {value}");
  return value;
}
fn main() -> ExitCode {
  with native_console();
  with counter(1i);
  let _ = inside();
  Console.print("finished");
  let _ = Count.size();
  return ExitCode.Success;
}
"#,
    );
    assert_eq!(
        run(&bytes, 2),
        "8:closing 2|closed 2|closing 1|closed 1",
        "[tasks.cancel.cleanup] [capabilities.cleanup.order]"
    );
    assert_eq!(
        run(&bytes, 5),
        "9:value 2|closing 2|closed 2|closing 1|closed 1"
    );
    assert_eq!(
        run(&bytes, 0),
        "11:value 2|closing 2|closed 2|finished|closing 1|closed 1"
    );
}

#[test]
fn indirect_tail_after_a_wait_forwards_borrowed_data_and_success() {
    let bytes = emit(
        r#"
type Stop = | Empty;
fn append(items: Array<String>, label: String) -> Array<String> {
  return Array.append(items, label);
}
needs Console
fails Stop
fn dispatch(n: Int, next: (Array<String>) => Array<String>) -> Array<String> {
  let _ = Console.read_line();
  return match n {
    0i => fail Stop.Empty,
    _ => next(["item {n}"]),
  };
}
needs Console
fn run(n: Int) -> String {
  let label = "saved {n}";
  return match catch dispatch(n, (values) => append(values, label)) {
    Result.Ok { value } => String.join(value, ", "),
    Result.Err { error: Stop.Empty } => "empty",
  };
}
fn main() -> ExitCode {
  with native_console();
  Console.print(run(3i));
  Console.print(run(0i));
  return ExitCode.Success;
}
"#,
    );
    assert_eq!(
        Node::new().run(&bytes),
        "item 3, saved 3|empty",
        "[functions.tail.function_values]"
    );
}

#[test]
fn indirect_tail_position_under_with_keeps_the_cleanup() {
    let bytes = emit(
        r#"
effect Count { number() -> Int; }
needs Console
handler counter() -> Count {
  number() { return 7i; }
  cleanup { Console.print("closed"); }
}
needs Console
fn guarded(action: (Int) => Int) -> Int {
  with counter();
  return action(Count.number());
}
fn main() -> ExitCode {
  with native_console();
  let answer = guarded((value) => {
    let _ = Console.read_line();
    Console.print("inside {value}");
    return value + 1i;
  },);
  Console.print("after {answer}");
  return ExitCode.Success;
}
"#,
    );
    assert_eq!(
        Node::new().run(&bytes),
        "inside 7|closed|after 8",
        "[functions.tail.handlers] [functions.tail.function_values]"
    );
}

#[test]
fn indirect_callbacks_keep_captures_and_evidence() {
    let bytes = emit(
        r#"
type Stop = | End;
fails Stop
fn get(n:Int) -> Int {
  return match n { 0i => fail Stop.End, _ => n };
}
fn main() -> ExitCode {
  with native_console();
  let more = 7i;
  let sum = Array.reduce([1i,2i,3i],0i,(acc,n) => {
    let _ = Console.read_line();
    return acc + n + more;
  },);
  let out = Result.map(catch get(sum), (n) => {
    let _ = Console.read_line();
    return n + more;
  },);
  let value = match out {
    Result.Ok { value } => value,
    Result.Err { error: Stop.End } => -1i,
  };
  Console.print("{value}");
  return ExitCode.Success;
}
"#,
    );
    assert_eq!(run(&bytes, 0), "5:34");
}

#[test]
fn pending_tail_mappers_suspend_and_cancel_without_entering_catch() {
    let source = r#"
type Stop = | End { n: Int };
fn probe_state_steps() -> Int { return 0i; }
fn probe_mapper_count() -> Int { return 0i; }
effect Observe { count() -> Int; }
needs Console
handler observe() -> Observe {
  count() { return probe_mapper_count(); }
  cleanup {
    let count = probe_mapper_count();
    Console.print("mappers {count}");
  }
}
needs Console
fails Stop
fn step(n: Int) -> Int {
  let saved = [n];
  return match n {
    0i => fail Stop.End { n: 0i },
    _ => try step(n - 1i) else (error) => {
      let _ = Console.read_line();
      return match error, saved {
        Stop.End { n: previous }, [value] => Stop.End { n: previous * 2i + value },
        Stop.End { n: _ }, _ => Stop.End { n: -1i },
      };
    },
  };
}
fn main() -> ExitCode {
  with native_console();
  with observe();
  let result = match catch step(DEPTH) {
    Result.Ok { value } => value,
    Result.Err { error: Stop.End { n } } => n,
  };
  let steps = probe_state_steps();
  Console.print("{result} {steps}");
  let _ = Observe.count();
  return ExitCode.Success;
}
"#;
    let cost = |depth: usize| {
        let bytes = emit(&source.replace("DEPTH", &format!("{depth}i")));
        let result = run(&bytes, 0);
        let expected = (1..=depth).fold(0, |acc, n| 2 * acc + n);
        let steps = result
            .strip_prefix(&format!("{}:{expected} ", depth + 2))
            .and_then(|s| s.strip_suffix("|mappers 0"))
            .unwrap_or_else(|| panic!("{result}"));
        assert_eq!(
            run(&bytes, (depth / 2) as u32),
            format!("{}:mappers 0", depth / 2)
        );
        steps.parse::<usize>().unwrap()
    };
    linear(cost(10), cost(20));
}

#[test]
fn a_direct_failure_can_wait_in_its_mapper_before_unwinding() {
    let bytes = emit(
        r#"
type Stop = | End { n: Int };
effect Count { number() -> Int; }
needs Console
handler counter(step: Int) -> Count {
  number() { return step; }
  cleanup {
    let _ = Console.read_line();
    Console.print("closed {step}");
  }
}
fails Stop
fn reject(n:Int) -> Int { fail Stop.End { n }; }
needs Console
fails Stop
fn check(n:Int) -> Int {
  with counter(n);
  let answer = try reject(Count.number()) else (error) => {
    let _ = Console.read_line();
    return match error {
      Stop.End { n: value } => Stop.End { n: value + n },
    };
  };
  return answer;
}
fn main() -> ExitCode {
  with native_console();
  let result = match catch check(3i) {
    Result.Ok { value } => value,
    Result.Err { error: Stop.End { n } } => n,
  };
  Console.print("{result}");
  return ExitCode.Success;
}
"#,
    );
    assert_eq!(run(&bytes, 0), "5:closed 3|6");
    assert_eq!(run(&bytes, 2), "4:closed 3");
}

fn instructions(bytes: &[u8]) -> usize {
    wasmparser::Parser::new(0)
        .parse_all(bytes)
        .map(|payload| match payload.unwrap() {
            wasmparser::Payload::CodeSectionEntry(body) => {
                body.get_operators_reader().unwrap().into_iter().count()
            }
            _ => 0,
        })
        .sum()
}

fn linear(small: usize, large: usize) {
    assert!(small < large && large <= small * 2, "{small} -> {large}");
}

#[test]
fn waits_live_slots_and_dispatch_work_scale_with_the_number_of_sites() {
    let cost = |count| {
        let mut sites = String::new();
        for i in 0..count {
            sites.push_str(&format!("let x{i} = Console.read_line();\nlet _ = x{i};\n"));
        }
        let bytes = emit(&format!(
            r#"
fn probe_state_steps() -> Int {{ return 0i; }}
fn main() -> ExitCode {{
  with native_console();
  {sites}
  let steps = probe_state_steps();
  Console.print("{{steps}}");
  return ExitCode.Success;
}}
"#
        ));
        let text = run(&bytes, 0);
        let (waits, steps) = text.split_once(':').unwrap();
        assert_eq!(waits.parse::<usize>().unwrap(), count + 1);
        (instructions(&bytes), steps.parse::<usize>().unwrap())
    };
    let (code, steps) = cost(32);
    let (more_code, more_steps) = cost(64);
    linear(code, more_code);
    linear(steps, more_steps);
}

#[test]
fn cancellation_visits_each_live_frame_and_cleanup_once() {
    let cost = |depth: usize| {
        let bytes = emit(&format!(
            r#"
fn probe_state_steps() -> Int {{ return 0i; }}
effect Guard {{ number() -> Int; }}
needs Console
handler track(n:Int) -> Guard {{
  number() {{ return n; }}
  cleanup {{
    let _ = Console.read_line();
    let steps = probe_state_steps();
    Console.print("{{n}} {{steps}}");
  }}
}}
needs Console
fn descend(n:Int) -> Int {{
  with track(n);
  let total = match n {{
    0i => match Console.read_line() {{
      Option.None => 0i,
      Option.Some {{ value }} => String.length(value),
    }},
    _ => descend(n - 1i) + n,
  }};
  let _ = Guard.number();
  return total;
}}
fn main() -> ExitCode {{
  with native_console();
  let _ = descend({depth}i);
  return ExitCode.Success;
}}
"#
        ));
        let text = run(&bytes, 1);
        let (waits, output) = text.split_once(':').unwrap();
        assert_eq!(waits.parse::<usize>().unwrap(), 1 + 2 * (depth + 1));
        let mut steps = 0;
        for (i, line) in output.split('|').enumerate() {
            let (level, count) = line.split_once(' ').unwrap();
            assert_eq!(i, level.parse::<usize>().unwrap());
            steps = count.parse::<usize>().unwrap();
        }
        assert_eq!(output.split('|').count(), depth + 1);
        steps
    };
    linear(cost(32), cost(64));
}

#[test]
fn a_suspending_tail_transfer_does_not_grow_the_data_stack() {
    let cost = |depth| {
        let bytes = emit(&format!(
            r#"
fn probe_state_steps() -> Int {{ return 0i; }}
fn probe_stack_top() -> Int {{ return 0i; }}
needs Console
fn loop(n:Int) -> Int {{
  let _ = Console.read_line();
  return match n {{
    0i => probe_stack_top(),
    _ => loop(n - 1i),
  }};
}}
fn main() -> ExitCode {{
  with native_console();
  let top = loop({depth}i);
  let steps = probe_state_steps();
  Console.print("{{top}} {{steps}}");
  return ExitCode.Success;
}}
"#
        ));
        let text = Node::new().run(&bytes);
        let (top, steps) = text.split_once(' ').unwrap();
        (top.to_string(), steps.parse::<usize>().unwrap())
    };
    let (top, steps) = cost("100_000");
    let (more_top, more_steps) = cost("200_000");
    assert_eq!(top, more_top, "[functions.tail.guaranteed]");
    linear(steps, more_steps);
}

#[test]
fn cancellation_during_setup_only_closes_installed_handlers() {
    let bytes = emit(
        r#"
effect First { number() -> Int; }
effect Second { number() -> Int; }
needs Console
handler first() -> First {
  number() { return 1i; }
  cleanup { Console.print("first"); }
}
needs Console
handler second() -> Second {
  let value = Console.read_line();
  number() {
    return match value {
      Option.None => 2i,
      Option.Some { value: text } => String.length(text),
    };
  }
  cleanup { Console.print("second"); }
}
fn main() -> ExitCode {
  with native_console();
  with first();
  with second();
  let n = First.number() + Second.number();
  Console.print("{n}");
  return ExitCode.Success;
}
"#,
    );
    assert_eq!(run(&bytes, 1), "1:first");
    assert_eq!(run(&bytes, 2), "2:second|first");
    assert_eq!(run(&bytes, 0), "4:3|second|first");
}

#[test]
fn one_operation_slot_accepts_waiting_and_direct_implementations() {
    let bytes = emit(
        r#"
effect Source { read() -> Int; }
handler fast() -> Source {
  read() { return 7i; }
}
needs Console
handler slow() -> Source {
  read() {
    let _ = Console.read_line();
    return 9i;
  }
}
needs Source
fn read() -> Int { return Source.read(); }
fn main() -> ExitCode {
  with native_console();
  let a = with fast() { return read(); };
  let b = with slow() { return read(); };
  Console.print("{a} {b}");
  return ExitCode.Success;
}
"#,
    );
    assert_eq!(run(&bytes, 0), "4:7 9");
}
