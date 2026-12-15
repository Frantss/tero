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

#[test]
fn a_failed_not_equal_check_fails_on_equal_values_with_the_literals_of_both() {
    let main = with_report(
        r#"fn main() -> ExitCode {
  with native_console();
  report("int", catch Expect.not_equal(2i, 2i));
  report("negative grouped", catch Expect.not_equal(-1_234i, -1_234i));
  report("int different", catch Expect.not_equal(2i, 3i));
  report("sign", catch Expect.not_equal(-45i, 45i));
  report("true", catch Expect.not_equal(true, true));
  report("false", catch Expect.not_equal(false, false));
  report("bool different", catch Expect.not_equal(true, false));
  report("string", catch Expect.not_equal("héllo ✓ 😀", "héllo ✓ 😀"));
  report("escapes", catch Expect.not_equal("say \"hi\"\n", "say \"hi\"\n"));
  report("empty", catch Expect.not_equal("", ""));
  report("string different", catch Expect.not_equal("é", "e"));
  report("case", catch Expect.not_equal("a", "A"));
  report("prefix", catch Expect.not_equal("a", "ab"));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-not-equal", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "int: path=<> expected=<2i> actual=<2i>",
            "negative grouped: path=<> expected=<-1_234i> actual=<-1_234i>",
            "int different: pass",
            "sign: pass",
            "true: path=<> expected=<true> actual=<true>",
            "false: path=<> expected=<false> actual=<false>",
            "bool different: pass",
            r#"string: path=<> expected=<"héllo ✓ 😀"> actual=<"héllo ✓ 😀">"#,
            r#"escapes: path=<> expected=<"say \"hi\"\n"> actual=<"say \"hi\"\n">"#,
            r#"empty: path=<> expected=<""> actual=<"">"#,
            "string different: pass",
            "case: pass",
            "prefix: pass",
        ])
    );
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn an_at_most_check_on_int_passes_up_to_its_limit_and_fails_above_it() {
    let main = with_report(
        r#"fn main() -> ExitCode {
  with native_console();
  report("below", catch Expect.at_most(1i, 2i));
  report("limit", catch Expect.at_most(2i, 2i));
  report("above", catch Expect.at_most(3i, 2i));
  report("negative above", catch Expect.at_most(-1_000i, -1_001i));
  report("negative below", catch Expect.at_most(-1_001i, -1_000i));
  report("negative limit", catch Expect.at_most(-1_000i, -1_000i));
  report("sign", catch Expect.at_most(1i, -1i));
  report("zero", catch Expect.at_most(0i, 0i));
  report("lowest", catch Expect.at_most(-9_223_372_036_854_775_807i, 9_223_372_036_854_775_807i));
  report("highest", catch Expect.at_most(9_223_372_036_854_775_807i, -9_223_372_036_854_775_807i));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-at-most-int", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "below: pass",
            "limit: pass",
            "above: path=<> expected=<2i> actual=<3i>",
            "negative above: path=<> expected=<-1_001i> actual=<-1_000i>",
            "negative below: pass",
            "negative limit: pass",
            "sign: path=<> expected=<-1i> actual=<1i>",
            "zero: pass",
            "lowest: pass",
            "highest: path=<> expected=<-9_223_372_036_854_775_807i> actual=<9_223_372_036_854_775_807i>",
        ])
    );
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn an_at_least_check_on_int_passes_from_its_limit_and_fails_below_it() {
    let main = with_report(
        r#"fn main() -> ExitCode {
  with native_console();
  report("above", catch Expect.at_least(3i, 2i));
  report("limit", catch Expect.at_least(2i, 2i));
  report("below", catch Expect.at_least(1i, 2i));
  report("negative below", catch Expect.at_least(-1_001i, -1_000i));
  report("negative above", catch Expect.at_least(-1_000i, -1_001i));
  report("negative limit", catch Expect.at_least(-1_000i, -1_000i));
  report("sign", catch Expect.at_least(-1i, 1i));
  report("zero", catch Expect.at_least(0i, 0i));
  report("highest", catch Expect.at_least(9_223_372_036_854_775_807i, -9_223_372_036_854_775_807i));
  report("lowest", catch Expect.at_least(-9_223_372_036_854_775_807i, 9_223_372_036_854_775_807i));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-at-least-int", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "above: pass",
            "limit: pass",
            "below: path=<> expected=<2i> actual=<1i>",
            "negative below: path=<> expected=<-1_000i> actual=<-1_001i>",
            "negative above: pass",
            "negative limit: pass",
            "sign: path=<> expected=<1i> actual=<-1i>",
            "zero: pass",
            "highest: pass",
            "lowest: path=<> expected=<9_223_372_036_854_775_807i> actual=<-9_223_372_036_854_775_807i>",
        ])
    );
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn the_ordering_checks_on_string_order_by_code_point_and_shorter_prefixes_first() {
    let main = with_report(
        r#"fn main() -> ExitCode {
  with native_console();
  report("most before", catch Expect.at_most("a", "b"));
  report("most same", catch Expect.at_most("a", "a"));
  report("most after", catch Expect.at_most("b", "a"));
  report("most empty", catch Expect.at_most("", "a"));
  report("most over empty", catch Expect.at_most("a", ""));
  report("most both empty", catch Expect.at_most("", ""));
  report("most longer", catch Expect.at_most("ab", "a"));
  report("most prefix", catch Expect.at_most("a", "ab"));
  report("most accent after z", catch Expect.at_most("é", "z"));
  report("most z before accent", catch Expect.at_most("z", "é"));
  report("most accents", catch Expect.at_most("é", "ê"));
  report("most check before emoji", catch Expect.at_most("✓", "😀"));
  report("most emoji after check", catch Expect.at_most("😀", "✓"));
  report("least after", catch Expect.at_least("b", "a"));
  report("least same", catch Expect.at_least("a", "a"));
  report("least before", catch Expect.at_least("a", "b"));
  report("least empty", catch Expect.at_least("", "a"));
  report("least over empty", catch Expect.at_least("a", ""));
  report("least both empty", catch Expect.at_least("", ""));
  report("least prefix", catch Expect.at_least("a", "ab"));
  report("least longer", catch Expect.at_least("ab", "a"));
  report("least accent after z", catch Expect.at_least("é", "z"));
  report("least z before accent", catch Expect.at_least("z", "é"));
  report("least emoji after check", catch Expect.at_least("😀", "✓"));
  report("least check before emoji", catch Expect.at_least("✓", "😀"));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-ordering-string", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "most before: pass",
            "most same: pass",
            r#"most after: path=<> expected=<"a"> actual=<"b">"#,
            "most empty: pass",
            r#"most over empty: path=<> expected=<""> actual=<"a">"#,
            "most both empty: pass",
            r#"most longer: path=<> expected=<"a"> actual=<"ab">"#,
            "most prefix: pass",
            r#"most accent after z: path=<> expected=<"z"> actual=<"é">"#,
            "most z before accent: pass",
            "most accents: pass",
            "most check before emoji: pass",
            r#"most emoji after check: path=<> expected=<"✓"> actual=<"😀">"#,
            "least after: pass",
            "least same: pass",
            r#"least before: path=<> expected=<"b"> actual=<"a">"#,
            r#"least empty: path=<> expected=<"a"> actual=<"">"#,
            "least over empty: pass",
            "least both empty: pass",
            r#"least prefix: path=<> expected=<"ab"> actual=<"a">"#,
            "least longer: pass",
            "least accent after z: pass",
            r#"least z before accent: path=<> expected=<"é"> actual=<"z">"#,
            "least emoji after check: pass",
            r#"least check before emoji: path=<> expected=<"😀"> actual=<"✓">"#,
        ])
    );
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn the_other_checks_on_a_brand_of_a_scalar_write_its_constructor_however_they_reach_their_values() {
    let main = with_report(
        r#"type Code = brand Int;
type Label = brand String;
type Flag = brand Bool;

needs Console
fn through_helper(actual: Code, limit: Code) -> Unit {
  report("helper", catch Expect.at_most(actual, limit));
}

fn not_same<T>(actual: T, expected: T) -> Result<Unit, ExpectFailure> {
  return catch Expect.not_equal(actual, expected);
}

fn most<T>(actual: T, limit: T) -> Result<Unit, ExpectFailure> {
  return catch Expect.at_most(actual, limit);
}

fn most_again<T>(actual: T, limit: T) -> Result<Unit, ExpectFailure> {
  return most(actual, limit);
}

fn least<T>(actual: T, limit: T) -> Result<Unit, ExpectFailure> {
  return catch Expect.at_least(actual, limit);
}

fn main() -> ExitCode {
  with native_console();
  report("not equal", catch Expect.not_equal(Code { value: 1i }, Code { value: 1i }));
  report("not equal different", catch Expect.not_equal(Code { value: 1i }, Code { value: 2i }));
  report("not equal label", catch Expect.not_equal(Label { value: "é" }, Label { value: "é" }));
  report("not equal flag", catch Expect.not_equal(Flag { value: true }, Flag { value: true }));
  report("not equal generic", not_same(Code { value: -1_000i }, Code { value: -1_000i }));
  report("most above", catch Expect.at_most(Code { value: 3i }, Code { value: 2i }));
  report("most limit", catch Expect.at_most(Code { value: 2i }, Code { value: 2i }));
  report("most negative", catch Expect.at_most(Code { value: -1_000i }, Code { value: -1_001i }));
  report("most label", catch Expect.at_most(Label { value: "😀" }, Label { value: "✓" }));
  report("most label limit", catch Expect.at_most(Label { value: "é" }, Label { value: "é" }));
  report("most generic", most(Code { value: 4i }, Code { value: 3i }));
  report("most nested generic", most_again(Code { value: 6i }, Code { value: 5i }));
  report("most generic int", most_again(8i, 7i));
  report("most generic string", most(Label { value: "b" }, Label { value: "a" }));
  through_helper(Code { value: 10i }, Code { value: 9i });
  report("least below", catch Expect.at_least(Code { value: 1i }, Code { value: 2i }));
  report("least limit", catch Expect.at_least(Code { value: 2i }, Code { value: 2i }));
  report("least negative", catch Expect.at_least(Code { value: -1_001i }, Code { value: -1_000i }));
  report("least label", catch Expect.at_least(Label { value: "✓" }, Label { value: "😀" }));
  report("least label limit", catch Expect.at_least(Label { value: "é" }, Label { value: "é" }));
  report("least generic", least(Code { value: 11i }, Code { value: 12i }));
  report("least generic string", least(Label { value: "a" }, Label { value: "b" }));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-checks-brand", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "not equal: path=<> expected=<Code { value: 1i }> actual=<Code { value: 1i }>",
            "not equal different: pass",
            r#"not equal label: path=<> expected=<Label { value: "é" }> actual=<Label { value: "é" }>"#,
            "not equal flag: path=<> expected=<Flag { value: true }> actual=<Flag { value: true }>",
            "not equal generic: path=<> expected=<Code { value: -1_000i }> actual=<Code { value: -1_000i }>",
            "most above: path=<> expected=<Code { value: 2i }> actual=<Code { value: 3i }>",
            "most limit: pass",
            "most negative: path=<> expected=<Code { value: -1_001i }> actual=<Code { value: -1_000i }>",
            r#"most label: path=<> expected=<Label { value: "✓" }> actual=<Label { value: "😀" }>"#,
            "most label limit: pass",
            "most generic: path=<> expected=<Code { value: 3i }> actual=<Code { value: 4i }>",
            "most nested generic: path=<> expected=<Code { value: 5i }> actual=<Code { value: 6i }>",
            "most generic int: path=<> expected=<7i> actual=<8i>",
            r#"most generic string: path=<> expected=<Label { value: "a" }> actual=<Label { value: "b" }>"#,
            "helper: path=<> expected=<Code { value: 9i }> actual=<Code { value: 10i }>",
            "least below: path=<> expected=<Code { value: 2i }> actual=<Code { value: 1i }>",
            "least limit: pass",
            "least negative: path=<> expected=<Code { value: -1_000i }> actual=<Code { value: -1_001i }>",
            r#"least label: path=<> expected=<Label { value: "😀" }> actual=<Label { value: "✓" }>"#,
            "least label limit: pass",
            "least generic: path=<> expected=<Code { value: 12i }> actual=<Code { value: 11i }>",
            r#"least generic string: path=<> expected=<Label { value: "b" }> actual=<Label { value: "a" }>"#,
        ])
    );
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn every_check_evaluates_each_argument_once_in_order_whether_it_passes_or_fails() {
    let main = with_report(
        r#"fn main() -> ExitCode {
  with native_console();
  report("not equal fail", catch Expect.not_equal(counted(1i), counted(1i)));
  report("not equal pass", catch Expect.not_equal(counted(1i), counted(2i)));
  report("most fail", catch Expect.at_most(counted(3i), counted(2i)));
  report("most pass", catch Expect.at_most(counted(2i), counted(3i)));
  report("least fail", catch Expect.at_least(counted(2i), counted(3i)));
  report("least pass", catch Expect.at_least(counted(3i), counted(2i)));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-checks-once", &main);
    let evaluated = "evaluated";
    assert_eq!(
        run.stdout,
        lines(&[
            evaluated,
            evaluated,
            "not equal fail: path=<> expected=<1i> actual=<1i>",
            evaluated,
            evaluated,
            "not equal pass: pass",
            evaluated,
            evaluated,
            "most fail: path=<> expected=<2i> actual=<3i>",
            evaluated,
            evaluated,
            "most pass: pass",
            evaluated,
            evaluated,
            "least fail: path=<> expected=<3i> actual=<2i>",
            evaluated,
            evaluated,
            "least pass: pass",
        ])
    );
}

#[test]
fn a_passing_check_renders_nothing_and_a_failing_one_renders_each_value_once() {
    for (name, passing, failing) in [
        (
            "not-equal",
            "Expect.not_equal(3i, 4i)",
            "Expect.not_equal(3i, 3i)",
        ),
        (
            "at-most",
            "Expect.at_most(3i, 3i)",
            "Expect.at_most(4i, 3i)",
        ),
        (
            "at-least",
            "Expect.at_least(3i, 3i)",
            "Expect.at_least(2i, 3i)",
        ),
    ] {
        for (outcome, call, writes) in [("silent", passing, 0), ("loud", failing, 2)] {
            let main = with_report(&format!(
                "fn main() -> ExitCode {{\n  with native_console();\n  report(\"checked\", catch {call});\n  return ExitCode.Success;\n}}\n"
            ));
            let bytes = compile_valid(&project(&main));
            assert_eq!(
                count_calls(
                    &format!("expect-{name}-{outcome}"),
                    &bytes,
                    &["rt_write_int"]
                ),
                [writes],
                "{name} {outcome}"
            );
        }
    }
}

#[test]
fn a_helper_with_try_passes_the_ordering_failure_to_its_caller_and_skips_the_rest_of_its_body() {
    let main = with_report(
        r#"needs Console
fails ExpectFailure
fn checked(total: Int, other: Int) -> Int {
  try Expect.at_most(total, 10i);
  try Expect.at_least(total, 5i);
  try Expect.not_equal(total, other);
  Console.print("kept {total}");
  return total;
}

fn describe(outcome: Result<Int, ExpectFailure>) -> String {
  return match outcome {
    Result.Ok { value } => "ok {value}",
    Result.Err { error: ExpectFailure.Mismatch { path, expected, actual } } => "caught <{path}> <{expected}> <{actual}>",
  };
}

fn main() -> ExitCode {
  with native_console();
  Console.print(describe(catch checked(11i, 0i)));
  Console.print(describe(catch checked(4i, 0i)));
  Console.print(describe(catch checked(7i, 7i)));
  Console.print(describe(catch checked(7i, 8i)));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-checks-helper", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "caught <> <10i> <11i>",
            "caught <> <5i> <4i>",
            "caught <> <7i> <7i>",
            "kept 7",
            "ok 7",
        ])
    );
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn the_comparison_checks_in_a_routine_that_suspends_pass_and_fail_the_same_after_it_resumes() {
    let main = format!(
        "{}{}",
        REPORT.replace(
            "{ Console, native_console }",
            "{ Clock, Console, native_clock, native_console }"
        ),
        r#"needs Clock
fn waited(value: Int) -> Int {
  Clock.wait(Duration.seconds(0i));
  return value;
}

needs Clock, Console
fails ExpectFailure
fn checked(total: Int, other: Int) -> Int {
  try Expect.at_most(waited(total), waited(10i));
  Clock.wait(Duration.seconds(0i));
  try Expect.at_least(total, 5i);
  Clock.wait(Duration.seconds(0i));
  try Expect.not_equal(total, waited(other));
  Console.print("kept {total}");
  return total;
}

needs Clock, Console
fails ExpectFailure
fn through(total: Int, other: Int) -> Int {
  let value = try checked(total, other);
  Console.print("through {value}");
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
  with native_clock();
  Console.print(describe(catch through(11i, 0i)));
  Console.print(describe(catch through(4i, 0i)));
  Console.print(describe(catch through(7i, 7i)));
  Console.print(describe(catch through(7i, 8i)));
  return ExitCode.Success;
}
"#
    );
    let bytes = compile_valid(&project(&main));
    let run = run_everywhere("expect-checks-suspending", &bytes);
    assert_eq!(
        run.stdout,
        lines(&[
            "caught <> <10i> <11i>",
            "caught <> <5i> <4i>",
            "caught <> <7i> <7i>",
            "kept 7",
            "through 7",
            "ok 7",
        ])
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
    assert_eq!(
        count_calls("expect-checks-suspending", &bytes, &["rt_wait"]),
        [15]
    );
}

#[test]
fn the_other_checks_on_a_type_without_a_lowering_are_refused_at_their_call() {
    for (name, declarations, call, feature) in [
        (
            "not_equal float",
            "",
            "Expect.not_equal(1.5f, 2.5f)",
            "Expect.not_equal on a type other than Int, Bool and String",
        ),
        (
            "not_equal array",
            "",
            "Expect.not_equal([1i], [2i])",
            "Expect.not_equal on a type other than Int, Bool and String",
        ),
        (
            "not_equal brand of float",
            "type Ratio = brand Float;",
            "Expect.not_equal(Ratio { value: 1.5f }, Ratio { value: 2.5f })",
            "Expect.not_equal on a type other than Int, Bool and String",
        ),
        (
            "at_most float",
            "",
            "Expect.at_most(1.5f, 2.5f)",
            "Expect.at_most on a type other than Int and String",
        ),
        (
            "at_most decimal",
            "",
            "Expect.at_most(1.5d, 2.5d)",
            "Expect.at_most on a type other than Int and String",
        ),
        (
            "at_most brand of float",
            "type Ratio = brand Float;",
            "Expect.at_most(Ratio { value: 1.5f }, Ratio { value: 2.5f })",
            "Expect.at_most on a type other than Int and String",
        ),
        (
            "at_least float",
            "",
            "Expect.at_least(1.5f, 2.5f)",
            "Expect.at_least on a type other than Int and String",
        ),
        (
            "at_least decimal",
            "",
            "Expect.at_least(1.5d, 2.5d)",
            "Expect.at_least on a type other than Int and String",
        ),
        (
            "at_least brand of decimal",
            "type Price = brand Decimal;",
            "Expect.at_least(Price { value: 1.5d }, Price { value: 2.5d })",
            "Expect.at_least on a type other than Int and String",
        ),
    ] {
        let main = format!(
            "from \"@tero/test\" import {{ Expect, ExpectFailure }};\n{declarations}\nfails ExpectFailure\nfn main() -> ExitCode {{\n  try {call};\n  return ExitCode.Success;\n}}\n"
        );
        let diagnostics = diagnostics(&project(&main));
        assert!(diagnostics.contains(feature), "{name}: {diagnostics}");
        assert!(
            diagnostics.contains(r#""start":{"line":5,"column":7"#),
            "{name}: {diagnostics}"
        );
    }
}
