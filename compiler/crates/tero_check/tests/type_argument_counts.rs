mod app;

use app::*;

const COMPLETE: &str = "[types.generic.args.complete]";

#[test]
fn a_variant_with_the_wrong_number_of_type_arguments_gets_one_diagnostic() {
    rejected(
        &pure_program("", "let _ = Option.None<Int, Bool>;"),
        &[COMPLETE],
    );
    rejected(
        &pure_program("", "let _ = Option.Some<Int, Bool> { value: 1i };"),
        &[COMPLETE],
    );
    rejected(
        &pure_program("", "let _ = Result.Ok<Int> { value: 1i };"),
        &[COMPLETE],
    );
}

#[test]
fn a_call_with_the_wrong_number_of_type_arguments_gets_one_diagnostic() {
    rejected(
        &pure_program("", "let _ = Array.empty<Int, Bool>();"),
        &[COMPLETE],
    );
}

#[test]
fn a_call_with_the_wrong_number_of_arguments_or_type_arguments_gets_only_that_error() {
    rejected(&pure_program("", "let _ = Map.empty<Int>();"), &[COMPLETE]);
    rejected(
        &pure_program(
            "fn same<T>(value: T) -> T {\n  return value;\n}\n",
            "let _ = same(1i, 2i);",
        ),
        &["[expressions.call.positional]"],
    );
    rejected(
        &pure_program(
            "fn same<T>(value: T) -> T {\n  return value;\n}\n",
            "let _ = same();",
        ),
        &["[expressions.call.positional]"],
    );
}

#[test]
fn a_type_with_the_wrong_number_of_type_arguments_gets_one_diagnostic() {
    rejected(
        &pure_program(
            "fn first(items: Option<Int, Bool>) -> Unit {\n  let _ = items;\n}\n",
            "",
        ),
        &[COMPLETE],
    );
}

#[test]
fn a_variant_with_its_type_arguments_written_is_accepted() {
    accepted(&pure_program("", "let _ = Option.None<Int>;"));
}
