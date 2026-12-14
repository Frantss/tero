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
