mod support;

use support::*;

fn run(name: &str, source: &str) -> Run {
    let mut project = program("hello");
    project.insert("app/main.tero", source);
    run_everywhere(name, &compile_valid(&project))
}

fn stops(name: &str, source: &str, reason: &str) {
    let result = run(name, source);
    assert_eq!(result.stdout, "");
    assert_eq!(result.stderr, "");
    assert_stop(&result, source, reason);
}

fn assert_stop(result: &Run, source: &str, reason: &str) {
    let (before, _) = source.split_once("Never.unreachable").unwrap();
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap().chars().count() + 1;
    assert_eq!(
        result.end,
        format!(
            r#"{{"event":"defect","end":{{"kind":"defect","defect":{{"rule":"memory.defect.explicit","site":{{"path":"app/main.tero","line":{line},"column":{column}}},"reason":"{reason}"}}}}}}"#
        ),
        "[memory.defect.explicit] {source}"
    );
}

#[test]
fn the_reason_is_evaluated_once_before_stopping() {
    let source = r#"from "@tero/host" import { Console, native_console };
needs Console
fn reason() -> String {
  Console.print("before");
  return String.slice("x\u{feff}why?y", 1i, 6i);
}
fn main() -> ExitCode {
  with native_console();
  Never.unreachable(reason());
  Console.print("after");
  return ExitCode.Success;
}"#;
    let result = run("reason-once", source);
    assert_eq!(result.stdout, "before\n", "[memory.defect.explicit]");
    assert_eq!(result.stderr, "");
    assert_stop(&result, source, "\u{feff}why?");
}

#[test]
fn only_the_selected_arm_stops() {
    let source = r#"fn choose(n: Int) -> ExitCode {
  return match n {
    1i => ExitCode.Success,
    _ => Never.unreachable("bad id: {n} 🐦"),
  };
}
fn main() -> ExitCode {
  return choose(1i);
}"#;
    assert_eq!(
        run("untaken", source).end,
        exit_line(0),
        "[memory.defect.explicit]"
    );
    stops(
        "selected",
        &source.replace("choose(1i)", "choose(2i)"),
        "bad id: 2 🐦",
    );
}

#[test]
fn a_closure_reports_its_body_and_captured_reason() {
    stops(
        "closure-stop",
        r#"fn apply(f: (Int) => ExitCode) -> ExitCode {
  return f(7i);
}
fn main() -> ExitCode {
  let label = "café";
  return apply((id) => Never.unreachable("{label}\n{id}"));
}"#,
        r"café\n7",
    );
}

#[test]
fn a_handler_reports_the_operation_body() {
    stops(
        "handler-stop",
        r#"effect Audit {
  record(message: String) -> Unit;
}
handler audit() -> Audit {
  record(message) {
    Never.unreachable(message);
  }
}
fn main() -> ExitCode {
  with audit();
  Audit.record("");
  return ExitCode.Success;
}"#,
        "",
    );
}

#[test]
fn a_task_stops_the_program() {
    stops(
        "task-stop",
        r#"from "@tero/host" import { native_tasks };
fn work(id: Int) -> Int {
  return Never.unreachable("task {id}");
}
fn main() -> ExitCode {
  with native_tasks();
  let _ = Tasks.all([5i], 1i, (id) => work(id));
  return ExitCode.Success;
}"#,
        "task 5",
    );
}

#[test]
fn a_machine_transition_stops_the_program() {
    stops(
        "machine-stop",
        r#"type Counts = { total: Int };
type Event = | Add { amount: Int };
machine Counter() -> Machine<Counts, Event, Never> {
  initial { return Counts { total: 0i }; }
  start state Counting {
    on Event.Add { amount } => stay set { total: Never.unreachable("amount {amount}") };
  }
}
fn main() -> ExitCode {
  with Counter.run();
  let counter = Counter.start();
  let _ = catch Counter.send(counter, Event.Add { amount: 3i });
  let _ = catch Counter.snapshot(counter);
  return ExitCode.Success;
}"#,
        "amount 3",
    );
}

#[test]
fn a_never_returning_function_can_stop_a_value_returning_caller() {
    stops(
        "never-result",
        r#"fn stop(reason: String) -> Never {
  return Never.unreachable(reason);
}
fn main() -> ExitCode {
  return stop("missing key");
}"#,
        "missing key",
    );
}

#[test]
fn a_never_returning_function_value_stops_at_the_inner_call() {
    stops(
        "indirect-never",
        r#"fn invoke(stop: (String) => Never) -> ExitCode {
  return stop("lost");
}
fn main() -> ExitCode {
  return invoke((reason) => Never.unreachable(reason));
}"#,
        "lost",
    );
}

#[test]
fn a_failing_never_call_still_forwards_the_failure() {
    let source = r#"type Problem = | Missing;
fails Problem
fn stop(bad: Bool) -> Never {
  return match bad {
    true => fail Problem.Missing,
    false => Never.unreachable("found"),
  };
}
fails Problem
fn read() -> String {
  return try stop(true);
}
fn main() -> ExitCode {
  return match catch read() {
    Result.Err { error: Problem.Missing } => ExitCode.Success,
    Result.Ok { value: _ } => ExitCode.Failure { code: 2i },
  };
}"#;
    assert_eq!(
        run("never-fail", source).end,
        exit_line(0),
        "[functions.tail.marked]"
    );
}
