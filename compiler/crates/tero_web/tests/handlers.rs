mod support;

use support::*;

fn run_source(name: &str, main: &str) -> Run {
    let mut project = program("hello");
    project.insert("app/main.tero", main);
    run_everywhere(name, &compile_valid(&project))
}

fn assert_runs(name: &str, main: &str, stdout: &[&str], stderr: &[&str], exit: i32) {
    let run = run_source(name, main);
    let lines =
        |lines: &[&str]| -> String { lines.iter().map(|line| format!("{line}\n")).collect() };
    assert_eq!(run.stdout, lines(stdout), "{name} stdout");
    assert_eq!(run.stderr, lines(stderr), "{name} stderr");
    assert_eq!(run.end, exit_line(exit), "{name}");
}

#[test]
fn greeter_from_source_prints_its_expected_stdout() {
    let run = run_everywhere("greeter", &compile_valid(&program("greeter")));
    let (stdout, exit) = expected("greeter");
    assert_eq!(run.stdout, stdout);
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(exit));
}

const ORDER: &str = r#"from "@tero/host" import { Console, native_console };

effect Audit {
  record(message: String) -> Unit;
}

effect Ledger {
  post(message: String) -> Unit;
}

needs Console
handler audit_log(name: String) -> Audit {
  let prefix = "audit {name}";

  record(message) {
    Console.print("{prefix}: {message}");
  }

  cleanup {
    Console.print("closing {prefix}");
  }
}

needs Console
handler ledger_log(name: String) -> Ledger {
  let prefix = "ledger {name}";

  post(message) {
    Console.print("{prefix}: {message}");
  }

  cleanup {
    Console.print("closing {prefix}");
  }
}

needs Audit, Ledger
fn work() -> Unit {
  Audit.record("first");
  Ledger.post("second");
}

fn main() -> ExitCode {
  with native_console();
  with audit_log("a");
  with ledger_log("l");
  work();
  Console.print("done");
  return ExitCode.Success;
}
"#;

#[test]
fn cleanups_run_once_and_in_reverse_order_when_the_regions_end_normally() {
    assert_runs(
        "cleanup-success",
        ORDER,
        &[
            "audit a: first",
            "ledger l: second",
            "done",
            "closing ledger l",
            "closing audit a",
        ],
        &[],
        0,
    );
}

const FAILING_REGIONS: &str = r#"from "@tero/host" import { Console, native_console };

type StepFailure = | Broken { step: Int };

effect Audit {
  record(message: String) -> Unit;
}

effect Ledger {
  post(message: String) -> Unit;
}

needs Console
handler audit_log(name: String) -> Audit {
  record(message) {
    Console.print("audit {name}: {message}");
  }

  cleanup {
    Console.print("closing audit {name}");
  }
}

needs Console
handler ledger_log(name: String) -> Ledger {
  post(message) {
    Console.print("ledger {name}: {message}");
  }

  cleanup {
    Console.print("closing ledger {name}");
  }
}

needs Audit, Ledger
fails StepFailure
fn step(number: Int) -> Int {
  Audit.record("step {number}");
  Ledger.post("step {number}");
  return match number {
    3i => fail StepFailure.Broken { step: number },
    _ => number,
  };
}

needs Console
fails StepFailure
fn guarded(limit: Int) -> Int {
  with audit_log("outer");
  with ledger_log("inner");
  let first = try step(1i);
  Console.print("first {first}");
  let second = try step(limit);
  Console.print("second {second}");
  return second;
}

fn main() -> ExitCode {
  with native_console();
  let outcome = catch guarded(3i);
  let text = match outcome {
    Result.Ok { value } => "finished {value}",
    Result.Err { error: StepFailure.Broken { step: at } } => "broken at {at}",
  };
  Console.print(text);
  let again = catch guarded(2i);
  let more = match again {
    Result.Ok { value } => "finished {value}",
    Result.Err { error: StepFailure.Broken { step: at } } => "broken at {at}",
  };
  Console.print(more);
  return ExitCode.Success;
}
"#;

#[test]
fn cleanups_run_once_and_in_reverse_order_when_a_failure_leaves_the_regions() {
    assert_runs(
        "cleanup-failure",
        FAILING_REGIONS,
        &[
            "audit outer: step 1",
            "ledger inner: step 1",
            "first 1",
            "audit outer: step 3",
            "ledger inner: step 3",
            "closing ledger inner",
            "closing audit outer",
            "broken at 3",
            "audit outer: step 1",
            "ledger inner: step 1",
            "first 1",
            "audit outer: step 2",
            "ledger inner: step 2",
            "second 2",
            "closing ledger inner",
            "closing audit outer",
            "finished 2",
        ],
        &[],
        0,
    );
}

const FAILING_SETUP: &str = r#"from "@tero/host" import { Console, native_console };

type OpenFailure = | Refused { name: String };

effect Audit {
  record(message: String) -> Unit;
}

fails OpenFailure
fn admit(name: String) -> String {
  return match name {
    "bad" => fail OpenFailure.Refused { name },
    _ => name,
  };
}

needs Console
handler audit_log(name: String) -> Audit {
  record(message) {
    Console.print("audit {name}: {message}");
  }

  cleanup {
    Console.print("closing audit {name}");
  }
}

needs Console
fails OpenFailure
handler strict_log(name: String) -> Audit {
  let admitted = try admit(name);

  record(message) {
    Console.print("strict {admitted}: {message}");
  }

  cleanup {
    Console.print("closing strict {admitted}");
  }
}

needs Console
fails OpenFailure
fn session(name: String) -> Unit {
  with audit_log("outer");
  Audit.record("before");
  with try strict_log(name);
  Audit.record("inside");
}

fn main() -> ExitCode {
  with native_console();
  let good = catch session("ok");
  let good_text = match good {
    Result.Ok { ... } => "good done",
    Result.Err { error: OpenFailure.Refused { name } } => "refused {name}",
  };
  Console.print(good_text);
  let bad = catch session("bad");
  let bad_text = match bad {
    Result.Ok { ... } => "bad done",
    Result.Err { error: OpenFailure.Refused { name } } => "refused {name}",
  };
  Console.print(bad_text);
  return ExitCode.Success;
}
"#;

#[test]
fn a_failing_setup_ends_the_earlier_regions_and_skips_its_own_cleanup() {
    assert_runs(
        "failing-setup",
        FAILING_SETUP,
        &[
            "audit outer: before",
            "strict ok: inside",
            "closing strict ok",
            "closing audit outer",
            "good done",
            "audit outer: before",
            "closing audit outer",
            "refused bad",
        ],
        &[],
        0,
    );
}

const NESTED: &str = r#"from "@tero/host" import { Console, native_console };

effect Audit {
  record(message: String) -> Unit;
}

needs Console
handler audit_log(name: String) -> Audit {
  record(message) {
    Console.print("{name}: {message}");
  }

  cleanup {
    Console.print("closing {name}");
  }
}

needs Audit
fn note(message: String) -> Unit {
  Audit.record(message);
}

fn main() -> ExitCode {
  with native_console();
  with audit_log("outer");
  note("one");
  with audit_log("inner") {
    note("two");
  };
  note("three");
  return ExitCode.Success;
}
"#;

#[test]
fn an_inner_with_replaces_the_outer_handler_only_inside_its_region() {
    assert_runs(
        "nested",
        NESTED,
        &[
            "outer: one",
            "inner: two",
            "closing inner",
            "outer: three",
            "closing outer",
        ],
        &[],
        0,
    );
}
const FAILING_OPERATION: &str = r#"from "@tero/host" import { Console, native_console };

type StoreFailure =
  | Missing { id: Int }
  | Locked;

effect Store {
  fails StoreFailure
  find(id: Int) -> String;
}

needs Console
handler small_store(owner: String) -> Store {
  find(id) {
    Console.print("{owner} looks for {id}");
    return match id {
      1i => "one",
      2i => fail StoreFailure.Locked,
      _ => fail StoreFailure.Missing { id },
    };
  }

  cleanup {
    Console.print("{owner} closes");
  }
}

needs Store
fails StoreFailure
fn fetch(id: Int) -> String {
  return try Store.find(id);
}

needs Store
fn describe(id: Int) -> String {
  let outcome = catch fetch(id);
  return match outcome {
    Result.Ok { value } => "found {value}",
    Result.Err { error: StoreFailure.Missing { id: missing } } => "missing {missing}",
    Result.Err { error: StoreFailure.Locked } => "locked",
  };
}

fn main() -> ExitCode {
  with native_console();
  with small_store("shop");
  Console.print(describe(1i));
  Console.print(describe(2i));
  Console.print(describe(9i));
  return ExitCode.Success;
}
"#;

#[test]
fn operations_of_a_handler_defined_in_tero_can_fail_and_the_caller_routes_them() {
    assert_runs(
        "failing-operation",
        FAILING_OPERATION,
        &[
            "shop looks for 1",
            "found one",
            "shop looks for 2",
            "locked",
            "shop looks for 9",
            "missing 9",
            "shop closes",
        ],
        &[],
        0,
    );
}

const GROUP: &str = r#"from "@tero/host" import { Console, native_console };

effect Audit {
  record(message: String) -> Unit;
}

effect Ledger {
  post(message: String) -> Unit;
}

needs Console
handler audit_log(name: String) -> Audit {
  record(message) {
    Console.print("audit {name}: {message}");
  }

  cleanup {
    Console.print("closing audit {name}");
  }
}

needs Console
handler ledger_log(name: String) -> Ledger {
  post(message) {
    Console.print("ledger {name}: {message}");
  }

  cleanup {
    Console.print("closing ledger {name}");
  }
}

needs Console
handler books(name: String) {
  with audit_log(name);
  with ledger_log(name);
}

fn main() -> ExitCode {
  with native_console();
  with books("q1");
  Audit.record("open");
  Ledger.post("open");
  return ExitCode.Success;
}
"#;

#[test]
fn a_handler_group_puts_its_lines_in_place_in_order_and_ends_them_in_reverse() {
    assert_runs(
        "group",
        GROUP,
        &[
            "audit q1: open",
            "ledger q1: open",
            "closing ledger q1",
            "closing audit q1",
        ],
        &[],
        0,
    );
}

const MAIN_FAILS_IN_REGION: &str = r#"from "@tero/host" import { Console, native_console };

type Stop = | Halt { code: Int };

effect Audit {
  record(message: String) -> Unit;
}

needs Console
handler audit_log(name: String) -> Audit {
  record(message) {
    Console.print("{name}: {message}");
  }

  cleanup {
    Console.print("closing {name}");
  }
}

needs Audit
fails Stop
fn halt() -> Unit {
  Audit.record("halting");
  fail Stop.Halt { code: 4i };
}

fails Stop
fn main() -> ExitCode {
  with native_console();
  with audit_log("main");
  try halt();
  return ExitCode.Success;
}
"#;

#[test]
fn a_failure_that_leaves_main_runs_the_cleanups_before_it_is_reported() {
    assert_runs(
        "main-fails-in-region",
        MAIN_FAILS_IN_REGION,
        &["main: halting", "closing main"],
        &["Stop.Halt { code: 4i }"],
        1,
    );
}

const NEEDS: &str = r#"from "@tero/host" import { Console, native_console };

effect Audit {
  record(message: String) -> Unit;
}

effect Ledger {
  post(message: String) -> Unit;
}

needs Console
handler ledger_log(name: String) -> Ledger {
  post(message) {
    Console.print("ledger {name}: {message}");
  }

  cleanup {
    Console.print("closing ledger {name}");
  }
}

needs Console, Ledger
handler audit_over_ledger(name: String) -> Audit {
  record(message) {
    Ledger.post("{name} says {message}");
    Console.print("audited {message}");
  }

  cleanup {
    Console.print("closing audit {name}");
    Ledger.post("audit {name} closed");
  }
}

fn main() -> ExitCode {
  with native_console();
  with ledger_log("books");
  with audit_over_ledger("a");
  Audit.record("x");
  return ExitCode.Success;
}
"#;

#[test]
fn operations_and_cleanup_use_the_evidence_the_handler_needs_where_it_was_put_in_place() {
    assert_runs(
        "needs",
        NEEDS,
        &[
            "ledger books: a says x",
            "audited x",
            "closing audit a",
            "ledger books: audit a closed",
            "closing ledger books",
        ],
        &[],
        0,
    );
}

const FUNCTION_VALUE_HANDLERS: &str = r#"from "@tero/host" import { Console, native_console };

effect Voice {
  speak(word: String) -> String;
}

handler quiet() -> Voice {
  speak(word) {
    return "{word}...";
  }
}

handler loud() -> Voice {
  speak(word) {
    return "{word}!";
  }
}

fn heard() -> String {
  with quiet();
  let say = (word) => Voice.speak(word);
  let result = with loud() {
    let shout = Voice.speak("ho");
    return say(shout);
  };
  return result;
}

fn main() -> ExitCode {
  with native_console();
  Console.print(heard());
  return ExitCode.Success;
}
"#;

#[test]
fn a_function_value_called_inside_another_handlers_region_uses_the_handlers_where_it_was_written() {
    assert_runs(
        "function-value-handlers",
        FUNCTION_VALUE_HANDLERS,
        &["ho!..."],
        &[],
        0,
    );
}
