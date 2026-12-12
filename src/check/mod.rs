mod blocks;
mod body;
mod calls;
mod collect;
mod declarations;
mod effects;
mod exhaustiveness;
mod expressions;
mod handlers;
mod inference;
mod matching;
mod naming;
pub mod types;

use crate::diagnostic::Diagnostic;
use crate::syntax::ast::Program;
use body::State;
use types::CheckedProgram;

pub fn check(program: Program) -> Result<CheckedProgram, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let declarations = collect::collect(&program, &mut diagnostics);
    let mut state = State {
        diagnostics,
        ..State::default()
    };
    handlers::check_all(&program, &declarations, &mut state);
    let mut diagnostics = state.diagnostics;
    if !diagnostics.is_empty() {
        diagnostics.sort_by_key(|diagnostic| diagnostic.span.start);
        return Err(diagnostics);
    }
    Ok(CheckedProgram {
        program,
        types: state.types,
        resolved_names: state.resolved_names,
        operations: state.operations,
        provides: state.provides,
        constructors: declarations
            .constructors
            .into_iter()
            .map(|(name, definition)| (name, definition.info))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;
    use crate::syntax::parser::parse;

    const HEADER: &str = "from \"host/terminal\" import { terminal }\n";

    fn messages(source: &str) -> Vec<String> {
        let program = parse(source, "test.tero").expect("source parses");
        match check(program) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => diagnostics
                .into_iter()
                .map(|diagnostic| diagnostic.message)
                .collect(),
        }
    }

    fn with_main(declarations: &str) -> String {
        format!(
            "{HEADER}{declarations}\nfn main() -> Unit {{\n  provide terminal()\n  Console.print(\"ok\")\n}}\n"
        )
    }

    fn assert_accepts(declarations: &str) {
        let found = messages(&with_main(declarations));
        assert!(found.is_empty(), "unexpected errors: {found:?}");
    }

    fn assert_rejects(declarations: &str, expected: &str) {
        let found = messages(&with_main(declarations));
        assert!(
            found.iter().any(|message| message.contains(expected)),
            "expected {expected:?} in {found:?}"
        );
    }

    fn example_files(directory: &str, extension: &str) -> Vec<std::path::PathBuf> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(directory);
        let mut files: Vec<_> = fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|found| found == extension))
            .collect();
        files.sort();
        files
    }

    #[test]
    fn every_example_program_checks() {
        for path in example_files("examples", "tero") {
            let source = fs::read_to_string(&path).unwrap();
            let program =
                parse(&source, "example.tero").unwrap_or_else(|_| panic!("{path:?} parses"));
            if let Err(diagnostics) = check(program) {
                panic!("{path:?}: {diagnostics:?}");
            }
        }
    }

    #[test]
    fn every_error_example_that_parses_reports_its_message() {
        for path in example_files("examples/errors", "tero") {
            let source = fs::read_to_string(&path).unwrap();
            let expected = fs::read_to_string(path.with_extension("err")).unwrap();
            let Ok(program) = parse(&source, "example.tero") else {
                continue;
            };
            let diagnostics = check(program).expect_err(&format!("{path:?} must fail"));
            let rendered = crate::diagnostic::render_all(&diagnostics, "example.tero", &source);
            assert!(rendered.contains(expected.trim()), "{path:?}: {rendered}");
        }
    }

    #[test]
    fn checked_program_fills_the_side_tables() {
        let source =
            fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/fail.tero"))
                .unwrap();
        let checked = check(parse(&source, "fail.tero").unwrap()).unwrap();
        assert_eq!(checked.provides.len(), 2);
        assert!(
            checked
                .operations
                .values()
                .any(|key| key.to_string() == "Fail<WithdrawError>")
        );
        assert_eq!(checked.constructors["Negative"].type_name, "WithdrawError");
        assert_eq!(
            checked.constructors["Err"].fields,
            vec!["value".to_string()]
        );
        assert!(
            checked
                .types
                .values()
                .all(|value_type| !format!("{value_type:?}").contains("Variable"))
        );
        assert!(!checked.resolved_names.is_empty());
    }

    #[test]
    fn rejects_unknown_types_and_wrong_arity() {
        assert_rejects("fn f(x: Nope) -> Unit {\n  ()\n}", "unknown type `Nope`");
        assert_rejects(
            "fn f(x: Int) -> Int {\n  x\n}\nfn g() -> Int {\n  f(1, 2)\n}",
            "`f` expects 1 arguments, found 2",
        );
    }

    #[test]
    fn rejects_missing_and_unknown_fields() {
        let point = "type Point = {\n  x: Int,\n  y: Int,\n}\n";
        assert_rejects(
            &format!("{point}fn f() -> Point {{\n  Point {{ x: 1 }}\n}}"),
            "missing field `y` in `Point`",
        );
        assert_rejects(
            &format!("{point}fn f() -> Int {{\n  let p = Point {{ x: 1, y: 2 }}\n  p.z\n}}"),
            "type `Point` has no field `z`",
        );
    }

    #[test]
    fn rejects_record_patterns_that_skip_fields() {
        let point = "type Point = {\n  x: Int,\n  y: Int,\n}\n";
        assert_rejects(
            &format!(
                "{point}fn f(p: Point) -> Int {{\n  match p {{\n    Point {{ x }} -> x\n  }}\n}}"
            ),
            "pattern for `Point` does not mention field `y`; add it or `..`",
        );
    }

    #[test]
    fn reports_the_uncovered_payload_variant() {
        let shape = "type Shape =\n  | Circle { radius: Int }\n  | Dot\n";
        assert_rejects(
            &format!(
                "{shape}fn f(s: Shape) -> Int {{\n  match s {{\n    Dot -> 0\n    Circle {{ radius }} when radius > 1 -> radius\n  }}\n}}"
            ),
            "non-exhaustive match: `Circle { .. }` is not covered",
        );
    }

    #[test]
    fn integer_matches_need_a_wildcard() {
        assert_rejects(
            "fn f(n: Int) -> Int {\n  match n {\n    0 -> 1\n  }\n}",
            "non-exhaustive match: `_` is not covered",
        );
        assert_accepts("fn f(n: Int) -> Int {\n  match n {\n    0 -> 1\n    _ -> 2\n  }\n}");
    }

    #[test]
    fn nested_result_patterns_report_the_missing_case() {
        assert_rejects(
            "fn f(r: Result<Int, Text>) -> Int {\n  match r {\n    Ok(0) -> 1\n    Err(_) -> 2\n  }\n}",
            "non-exhaustive match: `Ok(_)` is not covered",
        );
    }

    #[test]
    fn bool_matches_must_cover_both_values() {
        assert_rejects(
            "fn f(b: Bool) -> Int {\n  match b {\n    true -> 1\n  }\n}",
            "non-exhaustive match: `false` is not covered",
        );
    }

    #[test]
    fn rejects_arms_with_different_types() {
        assert_rejects(
            "fn f(b: Bool) -> Int {\n  match b {\n    true -> 1\n    false -> \"no\"\n  }\n}",
            "type mismatch: expected Int, found Text",
        );
    }

    #[test]
    fn rejects_non_bool_guards() {
        assert_rejects(
            "fn f(n: Int) -> Int {\n  match n {\n    0 when 1 -> 1\n    _ -> 2\n  }\n}",
            "type mismatch: expected Bool, found Int",
        );
    }

    #[test]
    fn rejects_comparison_of_different_types() {
        assert_rejects(
            "fn f() -> Bool {\n  1 == \"a\"\n}",
            "type mismatch: expected Int, found Text",
        );
        assert_rejects(
            "fn f() -> Bool {\n  true < false\n}",
            "operator `<` expects Int, found Bool",
        );
    }

    #[test]
    fn rejects_duplicate_declarations() {
        assert_rejects(
            "fn f() -> Int {\n  1\n}\nfn f() -> Int {\n  2\n}",
            "`f` is declared twice",
        );
        assert_rejects(
            "type A = {\n  x: Int,\n}\ntype B =\n  | A",
            "`A` is declared twice",
        );
    }

    #[test]
    fn rejects_bad_names() {
        assert_rejects(
            "fn f(badName: Int) -> Int {\n  badName\n}",
            "parameter `badName` must be snake_case",
        );
        assert_rejects(
            "type T = {\n  badField: Int,\n}",
            "field `badField` must be snake_case",
        );
        assert_rejects("type T =\n  | lower", "variant `lower` must be PascalCase");
        assert_rejects(
            "effect lower {\n  go() -> Unit\n}",
            "effect `lower` must be PascalCase",
        );
        assert_rejects(
            "fn f() -> Int {\n  let badName = 1\n  badName\n}",
            "variable `badName` must be snake_case",
        );
    }

    #[test]
    fn rejects_shadowing_by_patterns_and_sibling_scopes_are_fine() {
        assert_rejects(
            "fn f(n: Int) -> Int {\n  match n {\n    n -> n\n  }\n}",
            "`n` is already defined",
        );
        assert_accepts(
            "fn f(r: Result<Int, Int>) -> Int {\n  match r {\n    Ok(value) -> value\n    Err(value) -> value\n  }\n}",
        );
    }

    #[test]
    fn rejects_unresolvable_result_holes() {
        assert_rejects(
            "fn f() -> Unit {\n  let r = Ok(1)\n  ()\n}",
            "cannot infer the type of this expression",
        );
    }

    #[test]
    fn handler_must_handle_every_operation_once() {
        let effect = "effect Pair {\n  left() -> Int\n  right() -> Int\n}\n";
        assert_rejects(
            &format!("{effect}handler partial() -> Pair {{\n  left() {{ 1 }}\n}}"),
            "handler `partial` does not handle operation `right`",
        );
        assert_rejects(
            &format!(
                "{effect}handler extra() -> Pair {{\n  left() {{ 1 }}\n  right() {{ 2 }}\n  middle() {{ 3 }}\n}}"
            ),
            "effect `Pair` has no operation `middle`",
        );
    }

    #[test]
    fn handler_operation_body_must_match_the_declared_return_type() {
        assert_rejects(
            "effect Count {\n  next() -> Int\n}\nhandler wrong() -> Count {\n  next() { \"no\" }\n}",
            "type mismatch: expected Int, found Text",
        );
    }

    #[test]
    fn provide_needs_must_be_available() {
        assert_rejects(
            "handler loud() needs [Console] -> Console {\n  print(line) { Console.print(line) }\n}\nfn f() -> Unit {\n  provide loud()\n  Console.print(\"x\")\n}",
            "effect `Console` is not available here",
        );
    }

    #[test]
    fn a_later_provide_that_needs_the_key_counts_as_use() {
        assert_accepts(
            "handler loud() needs [Console] -> Console {\n  print(line) { Console.print(line) }\n}\nfn f() -> Unit {\n  provide terminal()\n  provide loud()\n  Console.print(\"x\")\n}",
        );
    }

    #[test]
    fn abort_type_must_match_the_block_holding_the_provide() {
        let handler = "effect Stop {\n  halt() -> Unit\n}\nhandler stop_with_text() -> Stop {\n  halt() { abort(\"stopped\") }\n}\nfn run() needs [Stop] -> Unit {\n  Stop.halt()\n}\n";
        assert_rejects(
            &format!("{handler}fn f() -> Int {{\n  provide stop_with_text()\n  run()\n  1\n}}"),
            "type mismatch: expected Text, found Int",
        );
        assert_accepts(&format!(
            "{handler}fn f() -> Text {{\n  provide stop_with_text()\n  run()\n  \"done\"\n}}"
        ));
    }

    #[test]
    fn abort_with_result_holes_is_generalised_per_provide() {
        let handler = "effect Stop {\n  halt(code: Int) -> Unit\n}\nhandler stop_as_error() -> Stop {\n  halt(code) { abort(Err(code)) }\n}\nfn run() needs [Stop] -> Unit {\n  Stop.halt(1)\n}\n";
        assert_accepts(&format!(
            "{handler}fn first() -> Result<Int, Int> {{\n  provide stop_as_error()\n  run()\n  Ok(1)\n}}\nfn second() -> Result<Text, Int> {{\n  provide stop_as_error()\n  run()\n  Ok(\"x\")\n}}"
        ));
    }

    #[test]
    fn handlers_may_provide_handlers_declared_later() {
        assert_accepts(
            "handler outer() -> Greeting {\n  hello() {\n    provide inner()\n    Greeting.hello()\n  }\n}\nhandler inner() -> Greeting {\n  hello() { () }\n}\neffect Greeting {\n  hello() -> Unit\n}",
        );
    }

    #[test]
    fn handlers_that_provide_each_other_are_rejected() {
        assert_rejects(
            "effect Ping {\n  ping() -> Unit\n}\nhandler first() -> Ping {\n  ping() {\n    provide second()\n    Ping.ping()\n  }\n}\nhandler second() -> Ping {\n  ping() {\n    provide first()\n    Ping.ping()\n  }\n}",
            "handler `first` provides itself, directly or through other handlers; recursive handlers are not supported",
        );
    }

    #[test]
    fn a_block_ending_in_fail_has_the_abort_type() {
        assert_rejects(
            "fn f() -> Int {\n  let outcome = {\n    provide fail_to_result<Text>()\n    Fail.fail(\"boom\")\n  }\n  outcome\n}",
            "type mismatch: expected Int, found Result<_, Text>",
        );
    }

    #[test]
    fn fail_with_a_partly_known_error_finds_the_matching_instance() {
        assert_accepts(
            "fn f() needs [Fail<Result<Int, Text>>, Fail<Int>] -> Int {\n  Fail.fail(Err(\"bad\"))\n}",
        );
    }

    #[test]
    fn imports_are_validated() {
        let found = messages("from \"other\" import { terminal }\nfn main() -> Unit {\n  ()\n}");
        assert!(
            found.contains(&"unknown library `other`".to_string()),
            "{found:?}"
        );
        let found =
            messages("from \"host/terminal\" import { nothing }\nfn main() -> Unit {\n  ()\n}");
        assert!(
            found.contains(&"library `host/terminal` has no `nothing`".to_string()),
            "{found:?}"
        );
    }

    #[test]
    fn fail_instances_are_told_apart_by_type() {
        assert_accepts(
            "fn both() needs [Fail<Int>, Fail<Text>] -> Int {\n  Fail.fail(1)\n}\nfn handled() -> Result<Result<Int, Int>, Text> {\n  provide fail_to_result<Text>()\n  let inner = {\n    provide fail_to_result<Int>()\n    let value = both()\n    Ok(value)\n  }\n  Ok(inner)\n}",
        );
    }

    #[test]
    fn fail_to_result_needs_a_type_argument() {
        assert_rejects(
            "fn f() -> Result<Int, Int> {\n  provide fail_to_result()\n  Ok(1)\n}",
            "`fail_to_result` expects 1 type arguments, found 0",
        );
    }
}
