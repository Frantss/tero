mod support;

use support::*;

const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/host\", \"@tero/test\"], exports: [] };\n}\n";

const REPORT: &str = r#"from "@tero/host" import { Console, native_console };
from "@tero/test" import { Expect, ExpectFailure };

needs Console
fn counted(value: Int) -> Int {
  Console.print("evaluated");
  return value;
}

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

fn run_source(name: &str, main: &str) -> Run {
    run_everywhere(name, &compile_valid(&project(main)))
}

fn lines(lines: &[&str]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn with_report(body: &str) -> String {
    format!("{REPORT}{body}")
}

#[test]
fn a_failed_int_check_fails_with_the_literals_of_both_values_in_the_right_fields() {
    let main = with_report(
        r#"fn main() -> ExitCode {
  with native_console();
  report("small", catch Expect.equal(2i, 3i));
  report("negative", catch Expect.equal(-45i, 45i));
  report("grouped", catch Expect.equal(1_000i, -1_234i));
  report("large", catch Expect.equal(9_223_372_036_854_775_807i, -9_223_372_036_854_775_807i));
  report("equal", catch Expect.equal(7i, 7i));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-equal-int", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            r#"small: path=<> expected=<3i> actual=<2i>"#,
            r#"negative: path=<> expected=<45i> actual=<-45i>"#,
            r#"grouped: path=<> expected=<-1_234i> actual=<1_000i>"#,
            r#"large: path=<> expected=<-9_223_372_036_854_775_807i> actual=<9_223_372_036_854_775_807i>"#,
            "equal: pass",
        ])
    );
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn a_failed_bool_check_writes_true_and_false() {
    let main = with_report(
        r#"fn main() -> ExitCode {
  with native_console();
  report("first", catch Expect.equal(true, false));
  report("second", catch Expect.equal(false, true));
  report("equal", catch Expect.equal(true, true));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-equal-bool", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "first: path=<> expected=<false> actual=<true>",
            "second: path=<> expected=<true> actual=<false>",
            "equal: pass",
        ])
    );
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn a_failed_string_check_writes_each_string_as_an_escaped_literal_with_unicode_as_it_is() {
    let main = with_report(
        r#"fn main() -> ExitCode {
  with native_console();
  report("escapes", catch Expect.equal("say \"hi\" \\ \{ok} } end\n\tdone", "plain"));
  report("unicode", catch Expect.equal("héllo ✓ 😀", "hello"));
  report("empty", catch Expect.equal("", "x"));
  report("swapped", catch Expect.equal("x", ""));
  report("equal", catch Expect.equal("é😀", "é😀"));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-equal-string", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            r#"escapes: path=<> expected=<"plain"> actual=<"say \"hi\" \\ \{ok} } end\n\tdone">"#,
            r#"unicode: path=<> expected=<"hello"> actual=<"héllo ✓ 😀">"#,
            r#"empty: path=<> expected=<"x"> actual=<"">"#,
            r#"swapped: path=<> expected=<""> actual=<"x">"#,
            "equal: pass",
        ])
    );
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn each_argument_is_evaluated_once_in_order_whether_the_check_passes_or_fails() {
    let main = with_report(
        r#"fn main() -> ExitCode {
  with native_console();
  report("fail", catch Expect.equal(counted(1i), counted(2i)));
  report("pass", catch Expect.equal(counted(3i), counted(3i)));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-equal-once", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "evaluated",
            "evaluated",
            "fail: path=<> expected=<2i> actual=<1i>",
            "evaluated",
            "evaluated",
            "pass: pass",
        ])
    );
}

#[test]
fn a_passing_check_renders_nothing() {
    let main = with_report(
        r#"fn main() -> ExitCode {
  with native_console();
  report("first", catch Expect.equal(3i, 3i));
  report("second", catch Expect.equal(40i, 40i));
  return ExitCode.Success;
}
"#,
    );
    let bytes = compile_valid(&project(&main));
    assert_eq!(
        count_calls("expect-equal-silent", &bytes, &["rt_write_int"]),
        [0]
    );
}

#[test]
fn a_failed_check_renders_each_value_once() {
    let main = with_report(
        r#"fn main() -> ExitCode {
  with native_console();
  report("first", catch Expect.equal(3i, 4i));
  return ExitCode.Success;
}
"#,
    );
    let bytes = compile_valid(&project(&main));
    assert_eq!(
        count_calls("expect-equal-loud", &bytes, &["rt_write_int"]),
        [2]
    );
}

#[test]
fn a_helper_with_try_passes_the_failure_to_its_caller_and_skips_the_rest_of_its_body() {
    let main = with_report(
        r#"needs Console
fails ExpectFailure
fn checked_total(total: Int) -> Int {
  try Expect.equal(total, 10i);
  Console.print("total is ten");
  return total;
}

needs Console
fails ExpectFailure
fn through_two_helpers(total: Int) -> Int {
  let value = try checked_total(total);
  Console.print("still ten");
  return value;
}

fn describe(outcome: Result<Int, ExpectFailure>) -> String {
  return match outcome {
    Result.Ok { value } => "ok {value}",
    Result.Err { error: ExpectFailure.Mismatch { path, expected, actual } } => "caught <{path}> <{expected}> <{actual}>",
  };
}

fn main() -> ExitCode {
  with native_console();
  report("passes", catch Expect.equal(10i, 10i));
  Console.print(describe(catch through_two_helpers(4i)));
  Console.print(describe(catch through_two_helpers(10i)));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-equal-helper", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "passes: pass",
            "caught <> <10i> <4i>",
            "total is ten",
            "still ten",
            "ok 10",
        ])
    );
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn a_failure_that_reaches_main_is_written_as_the_failure_literal() {
    let main = r#"from "@tero/host" import { Console, native_console };
from "@tero/test" import { Expect, ExpectFailure };

fails ExpectFailure
fn main() -> ExitCode {
  with native_console();
  Console.print("before");
  try Expect.equal("a\"b", "c");
  Console.print("after");
  return ExitCode.Success;
}
"#;
    let run = run_source("expect-equal-main", main);
    assert_eq!(run.stdout, lines(&["before"]));
    assert_eq!(
        run.stderr,
        lines(&[r#"ExpectFailure.Mismatch { path: "", expected: "\"c\"", actual: "\"a\\\"b\"" }"#])
    );
    assert_eq!(run.end, exit_line(1));
}

#[test]
fn a_brand_of_a_scalar_is_written_as_its_constructor_however_the_check_reaches_its_values() {
    let main = with_report(
        r#"type Code = brand Int;
type Label = brand String;
type Flag = brand Bool;

fn code(value: Int) -> Code {
  return Code { value };
}

needs Console
fn through_helper(actual: Code, expected: Code) -> Unit {
  report("helper", catch Expect.equal(actual, expected));
}

fn compare<T>(actual: T, expected: T) -> Result<Unit, ExpectFailure> {
  return catch Expect.equal(actual, expected);
}

fn compare_again<T>(actual: T, expected: T) -> Result<Unit, ExpectFailure> {
  return compare(actual, expected);
}

fn main() -> ExitCode {
  with native_console();
  report("literal", catch Expect.equal(Code { value: 1i }, Code { value: 2i }));
  report("negative", catch Expect.equal(Code { value: -1_000i }, Code { value: 1_000i }));
  let first = code(3i);
  let second = code(4i);
  report("local", catch Expect.equal(first, second));
  report("mixed", catch Expect.equal(first, Code { value: 5i }));
  report("mixed swapped", catch Expect.equal(Code { value: 5i }, first));
  through_helper(Code { value: 6i }, Code { value: 7i });
  report("generic", compare(Code { value: 8i }, Code { value: 9i }));
  report("nested generic", compare_again(Code { value: 10i }, Code { value: 11i }));
  report("generic int", compare_again(12i, 13i));
  report("label", catch Expect.equal(Label { value: "a" }, Label { value: "b" }));
  report("flag", catch Expect.equal(Flag { value: true }, Flag { value: false }));
  report("equal", catch Expect.equal(Code { value: 1i }, Code { value: 1i }));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-equal-brand", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "literal: path=<> expected=<Code { value: 2i }> actual=<Code { value: 1i }>",
            "negative: path=<> expected=<Code { value: 1_000i }> actual=<Code { value: -1_000i }>",
            "local: path=<> expected=<Code { value: 4i }> actual=<Code { value: 3i }>",
            "mixed: path=<> expected=<Code { value: 5i }> actual=<Code { value: 3i }>",
            "mixed swapped: path=<> expected=<Code { value: 3i }> actual=<Code { value: 5i }>",
            "helper: path=<> expected=<Code { value: 7i }> actual=<Code { value: 6i }>",
            "generic: path=<> expected=<Code { value: 9i }> actual=<Code { value: 8i }>",
            "nested generic: path=<> expected=<Code { value: 11i }> actual=<Code { value: 10i }>",
            "generic int: path=<> expected=<13i> actual=<12i>",
            r#"label: path=<> expected=<Label { value: "b" }> actual=<Label { value: "a" }>"#,
            "flag: path=<> expected=<Flag { value: false }> actual=<Flag { value: true }>",
            "equal: pass",
        ])
    );
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn a_brand_of_a_type_without_a_lowering_is_refused_at_its_call_like_the_type_itself() {
    for (name, declarations, call) in [
        (
            "brand of float",
            "type Ratio = brand Float;",
            "Expect.equal(Ratio { value: 1.5f }, Ratio { value: 2.5f })",
        ),
        (
            "brand of array",
            "type Items = brand Array<Int>;",
            "Expect.equal(Items { value: [1i] }, Items { value: [2i] })",
        ),
    ] {
        let main = format!(
            "from \"@tero/test\" import {{ Expect, ExpectFailure }};\n{declarations}\nfails ExpectFailure\nfn main() -> ExitCode {{\n  try {call};\n  return ExitCode.Success;\n}}\n"
        );
        let diagnostics = diagnostics(&project(&main));
        assert!(
            diagnostics.contains("Expect.equal on a type other than Int, Bool and String"),
            "{name}: {diagnostics}"
        );
        assert!(
            diagnostics.contains(r#""start":{"line":5,"column":7"#),
            "{name}: {diagnostics}"
        );
    }
}

#[test]
fn a_check_on_a_type_that_has_no_lowering_yet_is_refused_at_its_call() {
    for (name, declarations, call) in [
        ("float", "", "Expect.equal(1.5f, 1.5f)"),
        ("array", "", "Expect.equal([1i], [1i])"),
    ] {
        let main = format!(
            "from \"@tero/test\" import {{ Expect, ExpectFailure }};\n{declarations}\nfails ExpectFailure\nfn main() -> ExitCode {{\n  try {call};\n  return ExitCode.Success;\n}}\n"
        );
        let diagnostics = diagnostics(&project(&main));
        assert!(
            diagnostics.contains("Expect.equal on a type other than Int, Bool and String"),
            "{name}: {diagnostics}"
        );
        assert!(
            diagnostics.contains(r#""start":{"line":5,"column":7"#),
            "{name}: {diagnostics}"
        );
    }
}
