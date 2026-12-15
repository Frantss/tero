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
fn the_equality_checks_on_a_sum_without_fields_write_its_variants_and_pass_when_they_match() {
    let main = with_report(
        r#"type Stage =
  | NotDue
  | Gentle
  | Firm;

type Level = brand Stage;

fn Stage.for_days(days: Int) -> Stage {
  return match days {
    ..=0i => Stage.NotDue,
    1i..=14i => Stage.Gentle,
    15i.. => Stage.Firm,
  };
}

needs Console
fn through_helper(actual: Level, expected: Level) -> Unit {
  report("helper", catch Expect.equal(actual, expected));
}

fn compare<T>(actual: T, expected: T) -> Result<Unit, ExpectFailure> {
  return catch Expect.equal(actual, expected);
}

fn differ<T>(actual: T, expected: T) -> Result<Unit, ExpectFailure> {
  return catch Expect.not_equal(actual, expected);
}

fn differ_again<T>(actual: T, expected: T) -> Result<Unit, ExpectFailure> {
  return differ(actual, expected);
}

fn main() -> ExitCode {
  with native_console();
  report("new invoice", catch Expect.equal(Stage.for_days(0i), Stage.NotDue));
  report("late invoice", catch Expect.equal(Stage.for_days(14i), Stage.Firm));
  report("swapped", catch Expect.equal(Stage.Firm, Stage.for_days(14i)));
  report("same", catch Expect.equal(Stage.Gentle, Stage.Gentle));
  report("generic", compare(Stage.NotDue, Stage.Firm));
  report("not equal different", catch Expect.not_equal(Stage.for_days(0i), Stage.Firm));
  report("not equal same", catch Expect.not_equal(Stage.for_days(20i), Stage.Firm));
  report("not equal generic", differ_again(Stage.Gentle, Stage.Gentle));
  report("brand", catch Expect.equal(Level { value: Stage.Gentle }, Level { value: Stage.Firm }));
  report("brand same", catch Expect.equal(Level { value: Stage.Gentle }, Level { value: Stage.Gentle }));
  report("brand not equal", catch Expect.not_equal(Level { value: Stage.Firm }, Level { value: Stage.Firm }));
  through_helper(Level { value: Stage.NotDue }, Level { value: Stage.Gentle });
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-equal-sum", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "new invoice: pass",
            "late invoice: path=<> expected=<Stage.Firm> actual=<Stage.Gentle>",
            "swapped: path=<> expected=<Stage.Gentle> actual=<Stage.Firm>",
            "same: pass",
            "generic: path=<> expected=<Stage.Firm> actual=<Stage.NotDue>",
            "not equal different: pass",
            "not equal same: path=<> expected=<Stage.Firm> actual=<Stage.Firm>",
            "not equal generic: path=<> expected=<Stage.Gentle> actual=<Stage.Gentle>",
            "brand: path=<> expected=<Level { value: Stage.Firm }> actual=<Level { value: Stage.Gentle }>",
            "brand same: pass",
            "brand not equal: path=<> expected=<Level { value: Stage.Firm }> actual=<Level { value: Stage.Firm }>",
            "helper: path=<> expected=<Level { value: Stage.Gentle }> actual=<Level { value: Stage.NotDue }>",
        ])
    );
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn a_sum_with_a_field_in_any_variant_is_refused_at_the_equality_checks() {
    for (name, declarations, call, feature) in [
        (
            "option",
            "",
            "Expect.equal(Option.Some { value: 1i }, Option.Some { value: 2i })",
            "Expect.equal",
        ),
        (
            "not_equal option",
            "",
            "Expect.not_equal(Option.Some { value: 1i }, Option.Some { value: 2i })",
            "Expect.not_equal",
        ),
        (
            "payload sum",
            "type Shape =\n  | Dot\n  | Disc { radius: Int };",
            "Expect.equal(Shape.Dot, Shape.Disc { radius: 1i })",
            "Expect.equal",
        ),
        (
            "not_equal payload sum",
            "type Shape =\n  | Dot\n  | Disc { radius: Int };",
            "Expect.not_equal(Shape.Dot, Shape.Disc { radius: 1i })",
            "Expect.not_equal",
        ),
        (
            "brand of payload sum",
            "type Shape =\n  | Dot\n  | Disc { radius: Int };\ntype Wrapped = brand Shape;",
            "Expect.equal(Wrapped { value: Shape.Dot }, Wrapped { value: Shape.Dot })",
            "Expect.equal",
        ),
    ] {
        let main = format!(
            "from \"@tero/test\" import {{ Expect, ExpectFailure }};\n{declarations}\nfails ExpectFailure\nfn main() -> ExitCode {{\n  try {call};\n  return ExitCode.Success;\n}}\n"
        );
        let lines_before = declarations.matches('\n').count();
        let diagnostics = diagnostics(&project(&main));
        assert!(
            diagnostics.contains(&format!(
                "{feature} on a type other than Int, Bool, String, Unit, the time types and sums without fields"
            )),
            "{name}: {diagnostics}"
        );
        assert!(
            diagnostics.contains(&format!(
                r#""start":{{"line":{},"column":7"#,
                5 + lines_before
            )),
            "{name}: {diagnostics}"
        );
    }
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
            diagnostics.contains(
                "Expect.equal on a type other than Int, Bool, String, Unit, the time types and sums without fields"
            ),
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
            diagnostics.contains(
                "Expect.equal on a type other than Int, Bool, String, Unit, the time types and sums without fields"
            ),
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
            "Expect.not_equal on a type other than Int, Bool, String, Unit, the time types and sums without fields",
        ),
        (
            "not_equal array",
            "",
            "Expect.not_equal([1i], [2i])",
            "Expect.not_equal on a type other than Int, Bool, String, Unit, the time types and sums without fields",
        ),
        (
            "not_equal brand of float",
            "type Ratio = brand Float;",
            "Expect.not_equal(Ratio { value: 1.5f }, Ratio { value: 2.5f })",
            "Expect.not_equal on a type other than Int, Bool, String, Unit, the time types and sums without fields",
        ),
        (
            "at_most float",
            "",
            "Expect.at_most(1.5f, 2.5f)",
            "Expect.at_most on a type other than Int, String and the ordered time types",
        ),
        (
            "at_most decimal",
            "",
            "Expect.at_most(1.5d, 2.5d)",
            "Expect.at_most on a type other than Int, String and the ordered time types",
        ),
        (
            "at_most brand of float",
            "type Ratio = brand Float;",
            "Expect.at_most(Ratio { value: 1.5f }, Ratio { value: 2.5f })",
            "Expect.at_most on a type other than Int, String and the ordered time types",
        ),
        (
            "at_least float",
            "",
            "Expect.at_least(1.5f, 2.5f)",
            "Expect.at_least on a type other than Int, String and the ordered time types",
        ),
        (
            "at_least decimal",
            "",
            "Expect.at_least(1.5d, 2.5d)",
            "Expect.at_least on a type other than Int, String and the ordered time types",
        ),
        (
            "at_least brand of decimal",
            "type Price = brand Decimal;",
            "Expect.at_least(Price { value: 1.5d }, Price { value: 2.5d })",
            "Expect.at_least on a type other than Int, String and the ordered time types",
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

#[test]
fn the_equality_checks_on_every_time_type_write_a_literal_or_the_from_call_of_each_value() {
    let main = with_report(
        r#"fails TemporalFailure
fn main() -> ExitCode {
  with native_console();
  let month = try YearMonth.from("2026-12");
  let next_month = try YearMonth.from("2027-01");
  let day = try MonthDay.from("12-14");
  let next_day = try MonthDay.from("12-15");
  let hour = try Duration.from("PT1H");
  let hour_and_half = try Duration.from("PT1H30M");
  let utc = try TimeZone.from("UTC");
  let offset = try TimeZone.from("+01:00");
  let moment = try ZonedDateTime.from("2026-12-14T09:00:00+01:00[+01:00]");
  let later = try ZonedDateTime.from("2026-12-14T09:00:01+01:00[+01:00]");
  report("date", catch Expect.equal(@2026-12-14, @2026-12-15));
  report("time", catch Expect.equal(@09:00:00, @09:00:30.5));
  report("date time", catch Expect.equal(@2026-12-14T09:00:00, @2026-12-14T09:00:01));
  report("instant", catch Expect.equal(@2026-12-14T08:00:00Z, @2026-12-14T08:00:00.5Z));
  report("year month", catch Expect.equal(month, next_month));
  report("month day", catch Expect.equal(day, next_day));
  report("duration", catch Expect.equal(hour, hour_and_half));
  report("time zone", catch Expect.equal(utc, offset));
  report("zoned", catch Expect.equal(moment, later));
  report("date same", catch Expect.equal(@2026-12-14, @2026-12-14));
  report("time same", catch Expect.equal(@09:00:30.5, @09:00:30.5));
  report("date time same", catch Expect.equal(@2026-12-14T09:00:00, @2026-12-14T09:00:00));
  report("instant same", catch Expect.equal(@2026-12-14T08:00:00Z, @2026-12-14T08:00:00Z));
  report("year month same", catch Expect.equal(month, month));
  report("month day same", catch Expect.equal(day, day));
  report("duration same", catch Expect.equal(hour, hour));
  report("time zone same", catch Expect.equal(utc, utc));
  report("zoned same", catch Expect.equal(moment, moment));
  report("not date", catch Expect.not_equal(@2026-12-14, @2026-12-14));
  report("not time", catch Expect.not_equal(@09:00:30.5, @09:00:30.5));
  report("not date time", catch Expect.not_equal(@2026-12-14T09:00:00, @2026-12-14T09:00:00));
  report("not instant", catch Expect.not_equal(@2026-12-14T08:00:00Z, @2026-12-14T08:00:00Z));
  report("not year month", catch Expect.not_equal(month, month));
  report("not month day", catch Expect.not_equal(day, day));
  report("not duration", catch Expect.not_equal(hour, hour));
  report("not time zone", catch Expect.not_equal(utc, utc));
  report("not zoned", catch Expect.not_equal(moment, moment));
  report("not different", catch Expect.not_equal(month, next_month));
  report("not different zone", catch Expect.not_equal(utc, offset));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-time-equality", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "date: path=<> expected=<@2026-12-15> actual=<@2026-12-14>",
            "time: path=<> expected=<@09:00:30.5> actual=<@09:00:00>",
            "date time: path=<> expected=<@2026-12-14T09:00:01> actual=<@2026-12-14T09:00:00>",
            "instant: path=<> expected=<@2026-12-14T08:00:00.5Z> actual=<@2026-12-14T08:00:00Z>",
            r#"year month: path=<> expected=<YearMonth.from("2027-01")> actual=<YearMonth.from("2026-12")>"#,
            r#"month day: path=<> expected=<MonthDay.from("12-15")> actual=<MonthDay.from("12-14")>"#,
            r#"duration: path=<> expected=<Duration.from("PT1H30M")> actual=<Duration.from("PT1H")>"#,
            r#"time zone: path=<> expected=<TimeZone.from("+01:00")> actual=<TimeZone.from("UTC")>"#,
            r#"zoned: path=<> expected=<ZonedDateTime.from("2026-12-14T09:00:01+01:00[+01:00]")> actual=<ZonedDateTime.from("2026-12-14T09:00:00+01:00[+01:00]")>"#,
            "date same: pass",
            "time same: pass",
            "date time same: pass",
            "instant same: pass",
            "year month same: pass",
            "month day same: pass",
            "duration same: pass",
            "time zone same: pass",
            "zoned same: pass",
            "not date: path=<> expected=<@2026-12-14> actual=<@2026-12-14>",
            "not time: path=<> expected=<@09:00:30.5> actual=<@09:00:30.5>",
            "not date time: path=<> expected=<@2026-12-14T09:00:00> actual=<@2026-12-14T09:00:00>",
            "not instant: path=<> expected=<@2026-12-14T08:00:00Z> actual=<@2026-12-14T08:00:00Z>",
            r#"not year month: path=<> expected=<YearMonth.from("2026-12")> actual=<YearMonth.from("2026-12")>"#,
            r#"not month day: path=<> expected=<MonthDay.from("12-14")> actual=<MonthDay.from("12-14")>"#,
            r#"not duration: path=<> expected=<Duration.from("PT1H")> actual=<Duration.from("PT1H")>"#,
            r#"not time zone: path=<> expected=<TimeZone.from("UTC")> actual=<TimeZone.from("UTC")>"#,
            r#"not zoned: path=<> expected=<ZonedDateTime.from("2026-12-14T09:00:00+01:00[+01:00]")> actual=<ZonedDateTime.from("2026-12-14T09:00:00+01:00[+01:00]")>"#,
            "not different: pass",
            "not different zone: pass",
        ])
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn time_values_at_one_place_in_the_order_are_not_equal_but_pass_both_ordering_checks() {
    let main = with_report(
        r#"fails TemporalFailure
fn main() -> ExitCode {
  with native_console();
  let hour = Duration.hours(1i);
  let minutes = Duration.minutes(60i);
  let utc = try ZonedDateTime.from("2026-12-14T08:00:00+00:00[UTC]");
  let offset = try ZonedDateTime.from("2026-12-14T09:00:00+01:00[+01:00]");
  report("duration equal", catch Expect.equal(hour, minutes));
  report("duration equal swapped", catch Expect.equal(minutes, hour));
  report("duration not_equal", catch Expect.not_equal(hour, minutes));
  report("duration at_most", catch Expect.at_most(hour, minutes));
  report("duration at_most swapped", catch Expect.at_most(minutes, hour));
  report("duration at_least", catch Expect.at_least(hour, minutes));
  report("duration at_least swapped", catch Expect.at_least(minutes, hour));
  report("zoned equal", catch Expect.equal(utc, offset));
  report("zoned not_equal", catch Expect.not_equal(utc, offset));
  report("zoned at_most", catch Expect.at_most(utc, offset));
  report("zoned at_most swapped", catch Expect.at_most(offset, utc));
  report("zoned at_least", catch Expect.at_least(utc, offset));
  report("zoned at_least swapped", catch Expect.at_least(offset, utc));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-time-same-place", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            r#"duration equal: path=<> expected=<Duration.from("PT60M")> actual=<Duration.from("PT1H")>"#,
            r#"duration equal swapped: path=<> expected=<Duration.from("PT1H")> actual=<Duration.from("PT60M")>"#,
            "duration not_equal: pass",
            "duration at_most: pass",
            "duration at_most swapped: pass",
            "duration at_least: pass",
            "duration at_least swapped: pass",
            r#"zoned equal: path=<> expected=<ZonedDateTime.from("2026-12-14T09:00:00+01:00[+01:00]")> actual=<ZonedDateTime.from("2026-12-14T08:00:00+00:00[UTC]")>"#,
            "zoned not_equal: pass",
            "zoned at_most: pass",
            "zoned at_most swapped: pass",
            "zoned at_least: pass",
            "zoned at_least swapped: pass",
        ])
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn the_ordering_checks_on_the_ordered_time_types_pass_on_the_right_side_of_the_limit() {
    let main = with_report(
        r#"fails TemporalFailure
fn main() -> ExitCode {
  with native_console();
  let month = try YearMonth.from("2026-12");
  let next_month = try YearMonth.from("2027-01");
  let early = try ZonedDateTime.from("2026-12-14T08:00:00+00:00[UTC]");
  let late = try ZonedDateTime.from("2026-12-14T08:00:01+00:00[UTC]");
  let hour = Duration.hours(1i);
  let two_hours = Duration.hours(2i);
  let day = Duration.days(1i);
  let hours = Duration.hours(24i);
  report("date at_most", catch Expect.at_most(@2026-12-14, @2026-12-15));
  report("date at_most above", catch Expect.at_most(@2026-12-15, @2026-12-14));
  report("date at_least", catch Expect.at_least(@2026-12-15, @2026-12-14));
  report("date at_least below", catch Expect.at_least(@2026-12-14, @2026-12-15));
  report("time at_most above", catch Expect.at_most(@09:00:30.5, @09:00:30));
  report("time at_least below", catch Expect.at_least(@09:00:30, @09:00:30.5));
  report("time limit", catch Expect.at_most(@09:00:30.5, @09:00:30.5));
  report("date time at_most above", catch Expect.at_most(@2026-12-14T09:00:01, @2026-12-14T09:00:00));
  report("date time at_least below", catch Expect.at_least(@2026-12-14T09:00:00, @2026-12-14T09:00:01));
  report("instant at_most above", catch Expect.at_most(@2026-12-14T08:00:00.5Z, @2026-12-14T08:00:00Z));
  report("instant at_least below", catch Expect.at_least(@2026-12-14T08:00:00Z, @2026-12-14T08:00:00.5Z));
  report("year month at_most above", catch Expect.at_most(next_month, month));
  report("year month at_least below", catch Expect.at_least(month, next_month));
  report("year month limit", catch Expect.at_most(month, month));
  report("zoned at_most above", catch Expect.at_most(late, early));
  report("zoned at_least below", catch Expect.at_least(early, late));
  report("zoned at_most", catch Expect.at_most(early, late));
  report("duration at_most above", catch Expect.at_most(two_hours, hour));
  report("duration at_least below", catch Expect.at_least(hour, two_hours));
  report("duration at_most", catch Expect.at_most(hour, two_hours));
  report("day is 24 hours", catch Expect.at_most(day, hours));
  report("day is 24 hours at_least", catch Expect.at_least(day, hours));
  report("negative duration", catch Expect.at_least(Duration.hours(-1i), Duration.minutes(-30i)));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-time-order", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "date at_most: pass",
            "date at_most above: path=<> expected=<@2026-12-14> actual=<@2026-12-15>",
            "date at_least: pass",
            "date at_least below: path=<> expected=<@2026-12-15> actual=<@2026-12-14>",
            "time at_most above: path=<> expected=<@09:00:30> actual=<@09:00:30.5>",
            "time at_least below: path=<> expected=<@09:00:30.5> actual=<@09:00:30>",
            "time limit: pass",
            "date time at_most above: path=<> expected=<@2026-12-14T09:00:00> actual=<@2026-12-14T09:00:01>",
            "date time at_least below: path=<> expected=<@2026-12-14T09:00:01> actual=<@2026-12-14T09:00:00>",
            "instant at_most above: path=<> expected=<@2026-12-14T08:00:00Z> actual=<@2026-12-14T08:00:00.5Z>",
            "instant at_least below: path=<> expected=<@2026-12-14T08:00:00.5Z> actual=<@2026-12-14T08:00:00Z>",
            r#"year month at_most above: path=<> expected=<YearMonth.from("2026-12")> actual=<YearMonth.from("2027-01")>"#,
            r#"year month at_least below: path=<> expected=<YearMonth.from("2027-01")> actual=<YearMonth.from("2026-12")>"#,
            "year month limit: pass",
            r#"zoned at_most above: path=<> expected=<ZonedDateTime.from("2026-12-14T08:00:00+00:00[UTC]")> actual=<ZonedDateTime.from("2026-12-14T08:00:01+00:00[UTC]")>"#,
            r#"zoned at_least below: path=<> expected=<ZonedDateTime.from("2026-12-14T08:00:01+00:00[UTC]")> actual=<ZonedDateTime.from("2026-12-14T08:00:00+00:00[UTC]")>"#,
            "zoned at_most: pass",
            r#"duration at_most above: path=<> expected=<Duration.from("PT1H")> actual=<Duration.from("PT2H")>"#,
            r#"duration at_least below: path=<> expected=<Duration.from("PT2H")> actual=<Duration.from("PT1H")>"#,
            "duration at_most: pass",
            "day is 24 hours: pass",
            "day is 24 hours at_least: pass",
            r#"negative duration: path=<> expected=<Duration.from("-PT30M")> actual=<Duration.from("-PT1H")>"#,
        ])
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn the_checks_on_a_brand_of_a_time_type_write_its_constructor_however_they_reach_their_values() {
    let main = with_report(
        r#"type Due = brand Date;
type Length = brand Duration;
type Opening = brand Time;

needs Console
fn through_helper(actual: Due, limit: Due) -> Unit {
  report("helper", catch Expect.at_most(actual, limit));
}

fn most<T>(actual: T, limit: T) -> Result<Unit, ExpectFailure> {
  return catch Expect.at_most(actual, limit);
}

fn most_again<T>(actual: T, limit: T) -> Result<Unit, ExpectFailure> {
  return most(actual, limit);
}

fn main() -> ExitCode {
  with native_console();
  report("equal", catch Expect.equal(Due { value: @2026-12-14 }, Due { value: @2026-12-15 }));
  report("same", catch Expect.equal(Due { value: @2026-12-14 }, Due { value: @2026-12-14 }));
  report("not_equal", catch Expect.not_equal(Due { value: @2026-12-14 }, Due { value: @2026-12-14 }));
  report("at_most", catch Expect.at_most(Due { value: @2026-12-15 }, Due { value: @2026-12-14 }));
  report("at_least", catch Expect.at_least(Due { value: @2026-12-14 }, Due { value: @2026-12-15 }));
  report("time", catch Expect.at_most(Opening { value: @09:00:30.5 }, Opening { value: @09:00:30 }));
  report("duration equal", catch Expect.equal(Length { value: Duration.hours(1i) }, Length { value: Duration.minutes(60i) }));
  report("duration at_most", catch Expect.at_most(Length { value: Duration.hours(1i) }, Length { value: Duration.minutes(60i) }));
  report("duration at_least", catch Expect.at_least(Length { value: Duration.hours(1i) }, Length { value: Duration.minutes(90i) }));
  through_helper(Due { value: @2026-12-16 }, Due { value: @2026-12-15 });
  report("generic", most(Due { value: @2026-12-16 }, Due { value: @2026-12-15 }));
  report("nested generic", most_again(Length { value: Duration.hours(2i) }, Length { value: Duration.hours(1i) }));
  report("generic pass", most_again(Length { value: Duration.hours(1i) }, Length { value: Duration.hours(1i) }));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-time-brand", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "equal: path=<> expected=<Due { value: @2026-12-15 }> actual=<Due { value: @2026-12-14 }>",
            "same: pass",
            "not_equal: path=<> expected=<Due { value: @2026-12-14 }> actual=<Due { value: @2026-12-14 }>",
            "at_most: path=<> expected=<Due { value: @2026-12-14 }> actual=<Due { value: @2026-12-15 }>",
            "at_least: path=<> expected=<Due { value: @2026-12-15 }> actual=<Due { value: @2026-12-14 }>",
            "time: path=<> expected=<Opening { value: @09:00:30 }> actual=<Opening { value: @09:00:30.5 }>",
            r#"duration equal: path=<> expected=<Length { value: Duration.from("PT60M") }> actual=<Length { value: Duration.from("PT1H") }>"#,
            "duration at_most: pass",
            r#"duration at_least: path=<> expected=<Length { value: Duration.from("PT90M") }> actual=<Length { value: Duration.from("PT1H") }>"#,
            "helper: path=<> expected=<Due { value: @2026-12-15 }> actual=<Due { value: @2026-12-16 }>",
            "generic: path=<> expected=<Due { value: @2026-12-15 }> actual=<Due { value: @2026-12-16 }>",
            r#"nested generic: path=<> expected=<Length { value: Duration.from("PT1H") }> actual=<Length { value: Duration.from("PT2H") }>"#,
            "generic pass: pass",
        ])
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn an_ordering_check_on_durations_with_months_years_or_weeks_defects_at_the_check_unless_unit_equal()
 {
    let ordered = |name: &str, call: &str| {
        let main = with_report(&format!(
            "fn main() -> ExitCode {{\n  with native_console();\n  report(\"first\", catch Expect.equal(1i, 1i));\n  report(\"check\", catch {call});\n  report(\"after\", catch Expect.equal(1i, 1i));\n  return ExitCode.Success;\n}}\n"
        ));
        run_source(name, &main)
    };
    for (name, call) in [
        (
            "month at_most day",
            "Expect.at_most(Duration.months(1i), Duration.days(30i))",
        ),
        (
            "day at_most month",
            "Expect.at_most(Duration.days(30i), Duration.months(1i))",
        ),
        (
            "month at_least day",
            "Expect.at_least(Duration.months(1i), Duration.days(30i))",
        ),
        (
            "year at_most month",
            "Expect.at_most(Duration.years(1i), Duration.months(12i))",
        ),
        (
            "week at_least day",
            "Expect.at_least(Duration.weeks(1i), Duration.days(7i))",
        ),
        (
            "month at_most other months",
            "Expect.at_most(Duration.months(1i), Duration.months(2i))",
        ),
    ] {
        let run = ordered(
            &format!("expect-duration-defect-{}", name.replace(' ', "-")),
            call,
        );
        assert_eq!(run.stdout, "first: pass\n", "{name}");
        assert_eq!(
            run.end_text(),
            "defect expressions.comparison.duration_order app/main.tero:22:25",
            "{name}"
        );
    }
    for (name, call) in [
        (
            "equal months",
            "Expect.at_most(Duration.months(1i), Duration.months(1i))",
        ),
        (
            "equal years",
            "Expect.at_least(Duration.years(2i), Duration.years(2i))",
        ),
        (
            "equal weeks",
            "Expect.at_most(Duration.weeks(3i), Duration.weeks(3i))",
        ),
    ] {
        let run = ordered(
            &format!("expect-duration-unit-equal-{}", name.replace(' ', "-")),
            call,
        );
        assert_eq!(
            run.stdout, "first: pass\ncheck: pass\nafter: pass\n",
            "{name}"
        );
        assert_eq!(run.end, exit_line(0), "{name}");
    }
}

#[test]
fn an_ordering_check_on_unordered_durations_defects_at_the_check_call_in_a_helper_or_after_a_resume()
 {
    let head = REPORT.replace(
        "{ Console, native_console }",
        "{ Clock, Console, native_clock, native_console }",
    );
    for (name, last, site) in [
        (
            "generic",
            r#"report("generic", most(Length { value: Duration.months(1i) }, Length { value: Duration.days(30i) }));"#,
            "22:16",
        ),
        (
            "resumed",
            r#"report("resumed", catch later(Length { value: Duration.days(30i) }, Length { value: Duration.months(1i) }));"#,
            "34:7",
        ),
    ] {
        let main = format!(
            r#"{head}type Length = brand Duration;

fn most<T>(actual: T, limit: T) -> Result<Unit, ExpectFailure> {{
  return catch Expect.at_most(actual, limit);
}}

needs Clock
fn waited(value: Length) -> Length {{
  Clock.wait(Duration.seconds(0i));
  return value;
}}

needs Clock
fails ExpectFailure
fn later(actual: Length, limit: Length) -> Unit {{
  try Expect.at_least(waited(actual), waited(limit));
}}

fn main() -> ExitCode {{
  with native_console();
  with native_clock();
  report("generic order", most(Length {{ value: Duration.hours(2i) }}, Length {{ value: Duration.hours(1i) }}));
  report("generic equal units", most(Length {{ value: Duration.weeks(1i) }}, Length {{ value: Duration.weeks(1i) }}));
  report("resumed order", catch later(Length {{ value: Duration.hours(1i) }}, Length {{ value: Duration.hours(2i) }}));
  report("resumed equal units", catch later(Length {{ value: Duration.months(1i) }}, Length {{ value: Duration.months(1i) }}));
  {last}
  report("after", catch Expect.equal(1i, 1i));
  return ExitCode.Success;
}}
"#
        );
        let run = run_source(&format!("expect-duration-defect-{name}"), &main);
        assert_eq!(
            run.stdout,
            lines(&[
                r#"generic order: path=<> expected=<Length { value: Duration.from("PT1H") }> actual=<Length { value: Duration.from("PT2H") }>"#,
                "generic equal units: pass",
                r#"resumed order: path=<> expected=<Length { value: Duration.from("PT2H") }> actual=<Length { value: Duration.from("PT1H") }>"#,
                "resumed equal units: pass",
            ]),
            "{name}"
        );
        assert_eq!(
            run.end_text(),
            format!("defect expressions.comparison.duration_order app/main.tero:{site}"),
            "{name}"
        );
    }
}

#[test]
fn the_ordering_checks_on_the_time_types_without_an_order_are_a_compile_error() {
    for (name, call) in [
        (
            "month day at_most",
            r#"Expect.at_most(try MonthDay.from("12-14"), try MonthDay.from("12-15"))"#,
        ),
        (
            "month day at_least",
            r#"Expect.at_least(try MonthDay.from("12-14"), try MonthDay.from("12-15"))"#,
        ),
        (
            "time zone at_most",
            r#"Expect.at_most(try TimeZone.from("UTC"), try TimeZone.from("UTC"))"#,
        ),
        (
            "time zone at_least",
            r#"Expect.at_least(try TimeZone.from("UTC"), try TimeZone.from("UTC"))"#,
        ),
    ] {
        let main = format!(
            "from \"@tero/test\" import {{ Expect, ExpectFailure }};\n\nfails ExpectFailure, TemporalFailure\nfn main() -> ExitCode {{\n  try {call};\n  return ExitCode.Success;\n}}\n"
        );
        let diagnostics = diagnostics(&project(&main));
        assert!(
            diagnostics.contains("host.test.expect_ordered"),
            "{name}: {diagnostics}"
        );
    }
}

#[test]
fn the_equality_checks_on_unit_evaluate_each_argument_once_in_order_and_fail_only_not_equal() {
    let main = format!(
        "{}{}",
        REPORT,
        r#"needs Console
fn noted(label: String) -> Unit {
  Console.print(label);
}

fn main() -> ExitCode {
  with native_console();
  report("equal", catch Expect.equal(noted("a1"), noted("a2")));
  report("equal literal", catch Expect.equal((), ()));
  report("equal mixed", catch Expect.equal(noted("m1"), ()));
  report("not equal", catch Expect.not_equal(noted("b1"), noted("b2")));
  report("not equal literal", catch Expect.not_equal((), ()));
  report("not equal mixed", catch Expect.not_equal((), noted("n1")));
  return ExitCode.Success;
}
"#
    );
    let run = run_source("expect-unit", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "a1",
            "a2",
            "equal: pass",
            "equal literal: pass",
            "m1",
            "equal mixed: pass",
            "b1",
            "b2",
            "not equal: path=<> expected=<()> actual=<()>",
            "not equal literal: path=<> expected=<()> actual=<()>",
            "n1",
            "not equal mixed: path=<> expected=<()> actual=<()>",
        ])
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn the_equality_checks_on_unit_and_on_a_brand_of_unit_behave_the_same_through_a_generic_wrapper() {
    let main = with_report(
        r#"type Nothing = brand Unit;

needs Console
fn noted(label: String) -> Unit {
  Console.print(label);
}

needs Console
fn nothing(label: String) -> Nothing {
  return Nothing { value: noted(label) };
}

fn same<T>(actual: T, expected: T) -> Result<Unit, ExpectFailure> {
  return catch Expect.equal(actual, expected);
}

fn different<T>(actual: T, expected: T) -> Result<Unit, ExpectFailure> {
  return catch Expect.not_equal(actual, expected);
}

fn different_again<T>(actual: T, expected: T) -> Result<Unit, ExpectFailure> {
  return different(actual, expected);
}

needs Console
fn through_helper(actual: Nothing, expected: Nothing) -> Unit {
  report("helper", catch Expect.not_equal(actual, expected));
}

fn main() -> ExitCode {
  with native_console();
  report("brand equal", catch Expect.equal(nothing("e1"), nothing("e2")));
  report("brand not equal", catch Expect.not_equal(nothing("f1"), nothing("f2")));
  report("brand literal", catch Expect.not_equal(Nothing { value: () }, Nothing { value: () }));
  through_helper(nothing("h1"), nothing("h2"));
  report("generic unit equal", same((), ()));
  report("generic unit not equal", different((), ()));
  report("nested generic unit", different_again(noted("g1"), noted("g2")));
  report("generic brand equal", same(Nothing { value: () }, Nothing { value: () }));
  report("generic brand not equal", different(Nothing { value: () }, Nothing { value: () }));
  report("nested generic brand", different_again(nothing("k1"), nothing("k2")));
  return ExitCode.Success;
}
"#,
    );
    let run = run_source("expect-unit-brand", &main);
    assert_eq!(
        run.stdout,
        lines(&[
            "e1",
            "e2",
            "brand equal: pass",
            "f1",
            "f2",
            "brand not equal: path=<> expected=<Nothing { value: () }> actual=<Nothing { value: () }>",
            "brand literal: path=<> expected=<Nothing { value: () }> actual=<Nothing { value: () }>",
            "h1",
            "h2",
            "helper: path=<> expected=<Nothing { value: () }> actual=<Nothing { value: () }>",
            "generic unit equal: pass",
            "generic unit not equal: path=<> expected=<()> actual=<()>",
            "g1",
            "g2",
            "nested generic unit: path=<> expected=<()> actual=<()>",
            "generic brand equal: pass",
            "generic brand not equal: path=<> expected=<Nothing { value: () }> actual=<Nothing { value: () }>",
            "k1",
            "k2",
            "nested generic brand: path=<> expected=<Nothing { value: () }> actual=<Nothing { value: () }>",
        ])
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn the_equality_checks_on_unit_in_a_routine_that_suspends_pass_and_fail_the_same_after_it_resumes()
{
    let main = format!(
        "{}{}",
        REPORT.replace(
            "{ Console, native_console }",
            "{ Clock, Console, native_clock, native_console }"
        ),
        r#"needs Clock, Console
fn waited(label: String) -> Unit {
  Clock.wait(Duration.seconds(0i));
  Console.print(label);
}

needs Clock, Console
fails ExpectFailure
fn checked() -> Unit {
  try Expect.equal(waited("a"), waited("b"));
  Clock.wait(Duration.seconds(0i));
  try Expect.not_equal(waited("c"), waited("d"));
  Console.print("unreachable");
}

fn describe(outcome: Result<Unit, ExpectFailure>) -> String {
  return match outcome {
    Result.Ok { value: _ } => "ok",
    Result.Err { error: ExpectFailure.Mismatch { path, expected, actual } } => "caught <{path}> <{expected}> <{actual}>",
  };
}

fn main() -> ExitCode {
  with native_console();
  with native_clock();
  Console.print(describe(catch checked()));
  return ExitCode.Success;
}
"#
    );
    let run = run_everywhere("expect-unit-suspending", &compile_valid(&project(&main)));
    assert_eq!(
        run.stdout,
        lines(&["a", "b", "c", "d", "caught <> <()> <()>"])
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.end, exit_line(0));
}

#[test]
fn the_ordering_checks_on_unit_are_a_compile_error() {
    for (name, call) in [
        ("unit at_most", "Expect.at_most((), ())"),
        ("unit at_least", "Expect.at_least((), ())"),
    ] {
        let main = format!(
            "from \"@tero/test\" import {{ Expect, ExpectFailure }};\n\nfails ExpectFailure\nfn main() -> ExitCode {{\n  try {call};\n  return ExitCode.Success;\n}}\n"
        );
        let diagnostics = diagnostics(&project(&main));
        assert!(
            diagnostics.contains("host.test.expect_ordered"),
            "{name}: {diagnostics}"
        );
    }
}
