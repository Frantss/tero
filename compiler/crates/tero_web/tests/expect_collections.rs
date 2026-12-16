mod support;

use support::*;

const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/host\", \"@tero/test\"], exports: [] };\n}\n";

const REPORT: &str = r#"from "@tero/host" import { Console, native_console };
from "@tero/test" import { Expect, ExpectFailure };

needs Console
fn report(label: String, outcome: Result<Unit, ExpectFailure>) -> Unit {
  let line = match outcome {
    Result.Ok { value: _ } => "{label}: pass",
    Result.Err { error: ExpectFailure.Mismatch { path, expected, actual } } => "{label}: path=<{path}> expected=<{expected}> actual=<{actual}>",
  };
  Console.print(line);
}

"#;

fn project(main: &str) -> tero_base::VirtualProject {
    let mut project = program("hello");
    project.insert("app/mod.tero", MODULE);
    project.insert("app/main.tero", main);
    project
}

fn lines(lines: &[&str]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn run_main(name: &str, body: &str) -> Run {
    let main = format!(
        "{REPORT}fn main() -> ExitCode {{\n  with native_console();\n{body}  return ExitCode.Success;\n}}\n"
    );
    run_everywhere(name, &compile_valid(&project(&main)))
}

fn run_main_with_clock(name: &str, body: &str) -> Run {
    let main = format!(
        "{}fn main() -> ExitCode {{\n  with native_console();\n  with native_clock();\n{body}  return ExitCode.Success;\n}}\n",
        REPORT.replace(
            "{ Console, native_console }",
            "{ Clock, Console, native_clock, native_console }"
        )
    );
    run_everywhere(name, &compile_valid(&project(&main)))
}

#[test]
fn every_calls_the_predicate_in_order_and_stops_at_the_first_false() {
    let run = run_main(
        "expect-every-order",
        r#"  let visit = (n) => {
    Console.print("visit {n}");
    return n < 3i;
  };
  report("failing", catch Expect.every([1i, 2i, 3i, 4i], visit));
  report("passing", catch Expect.every([1i, 2i], visit));
  report("empty", catch Expect.every(Array.empty(), visit));
"#,
    );
    assert_eq!(
        run.stdout,
        lines(&[
            "visit 1",
            "visit 2",
            "visit 3",
            "failing: path=<[2]> expected=<visit> actual=<3i>",
            "visit 1",
            "visit 2",
            "passing: pass",
            "empty: pass",
        ])
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn some_calls_the_predicate_in_order_and_stops_at_the_first_true() {
    let run = run_main(
        "expect-some-order",
        r#"  let find = (n) => {
    Console.print("visit {n}");
    return n == 2i;
  };
  report("found", catch Expect.some([1i, 2i, 3i], find));
  report("missing", catch Expect.some([5i, 6i], find));
  report("empty", catch Expect.some(Array.empty(), find));
"#,
    );
    assert_eq!(
        run.stdout,
        lines(&[
            "visit 1",
            "visit 2",
            "found: pass",
            "visit 5",
            "visit 6",
            "missing: path=<[0]> expected=<find> actual=<5i>",
            "empty: path=<> expected=<find> actual=<[]>",
        ])
    );
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn the_failure_quotes_the_predicate_as_written_and_the_first_item_in_literal_text() {
    let run = run_main(
        "expect-collections-literals",
        r#"  report("words", catch Expect.every(["a", "b\n"], (word) => word == "a"));
  report("flags", catch Expect.every([true, false], (flag) => flag));
  report("none", catch Expect.some(["x", "y"], (word) =>   word == "z"));
  report("negative", catch Expect.every([-1_000i], (n) => n > 0i));
"#,
    );
    assert_eq!(
        run.stdout,
        lines(&[
            r#"words: path=<[1]> expected=<(word) => word == "a"> actual=<"b\n">"#,
            "flags: path=<[1]> expected=<(flag) => flag> actual=<false>",
            r#"none: path=<[0]> expected=<(word) =>   word == "z"> actual=<"x">"#,
            "negative: path=<[0]> expected=<(n) => n > 0i> actual=<-1_000i>",
        ])
    );
}

#[test]
fn a_program_defined_check_reports_the_predicate_of_the_call_inside_it() {
    let main = format!(
        "{REPORT}fails ExpectFailure\nfn all_small(items: Array<Int>) -> Unit {{\n  try Expect.every(items, (n) => n < 3i);\n}}\n\nfails ExpectFailure\nfn one_small(items: Array<Int>) -> Unit {{\n  try Expect.some(items, (n) => n < 3i);\n  try Expect.every(items, (n) => n > 0i);\n}}\n\nfn main() -> ExitCode {{\n  with native_console();\n  report(\"all\", catch all_small([1i, 5i]));\n  report(\"one\", catch one_small([7i, 8i]));\n  return ExitCode.Success;\n}}\n"
    );
    let run = run_everywhere("expect-collections-helper", &compile_valid(&project(&main)));
    assert_eq!(
        run.stdout,
        lines(&[
            "all: path=<[1]> expected=<(n) => n < 3i> actual=<5i>",
            "one: path=<[0]> expected=<(n) => n < 3i> actual=<7i>",
        ])
    );
}

#[test]
fn a_predicate_that_suspends_is_called_in_order_and_still_stops() {
    let run = run_main_with_clock(
        "expect-collections-suspending",
        r#"  let waits = (n) => {
    Clock.wait(Duration.seconds(0i));
    Console.print("visit {n}");
    return n < 2i;
  };
  report("every", catch Expect.every([1i, 2i, 3i], waits));
  report("some", catch Expect.some([4i, 1i, 5i], waits));
  report("missing", catch Expect.some([4i, 5i], waits));
"#,
    );
    assert_eq!(
        run.stdout,
        lines(&[
            "visit 1",
            "visit 2",
            "every: path=<[1]> expected=<waits> actual=<2i>",
            "visit 4",
            "visit 1",
            "some: pass",
            "visit 4",
            "visit 5",
            "missing: path=<[0]> expected=<waits> actual=<4i>",
        ])
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn program_functions_named_like_the_helpers_run_their_own_bodies() {
    let main = format!(
        "{REPORT}fails ExpectFailure\nfn expect_every_loop<T>(_: Array<T>, _: (T) => Bool, predicate: String, index: Int) -> Unit {{\n  fail ExpectFailure.Mismatch {{ path: \"program\", expected: predicate, actual: \"{{index}}\" }};\n}}\n\nfails ExpectFailure\nfn expect_some_rest<T>(_: Array<T>, _: (T) => Bool, predicate: String, _: T) -> Unit {{\n  fail ExpectFailure.Mismatch {{ path: \"program\", expected: predicate, actual: \"some\" }};\n}}\n\nfn main() -> ExitCode {{\n  with native_console();\n  report(\"program every\", catch expect_every_loop([1i], (n) => n > 0i, \"p\", 7i));\n  report(\"program some\", catch expect_some_rest([1i], (n) => n > 0i, \"p\", 1i));\n  report(\"every\", catch Expect.every([1i, 2i], (n) => n < 2i));\n  report(\"some\", catch Expect.some([1i, 2i], (n) => n > 5i));\n  return ExitCode.Success;\n}}\n"
    );
    let run = run_everywhere("expect-helper-names", &compile_valid(&project(&main)));
    assert_eq!(
        run.stdout,
        lines(&[
            "program every: path=<program> expected=<p> actual=<7>",
            "program some: path=<program> expected=<p> actual=<some>",
            "every: path=<[1]> expected=<(n) => n < 2i> actual=<2i>",
            "some: path=<[0]> expected=<(n) => n > 5i> actual=<1i>",
        ])
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}
