mod app;

use app::*;

const ARGS: &str = "[types.nonzero.args]";

const KEEP: &str = "fn keep<T>(x: T) -> Unit {\n  let _ = NonZero.from(x);\n}\n\n";

#[test]
fn a_generic_function_that_makes_a_nonzero_of_its_type_parameter_is_checked_at_each_use() {
    rejected(
        &pure_program(
            &format!("{KEEP}fn bad() -> Unit {{\n  keep(true);\n}}\n"),
            "",
        ),
        &[ARGS],
    );
    rejected(&pure_program(KEEP, "keep(\"text\");"), &[ARGS]);
    accepted(&pure_program(KEEP, "keep(1i);\n  keep(1.5d);"));
    rejected(&pure_program(KEEP, "keep(1.5f);"), &[ARGS]);
}

#[test]
fn the_obligation_moves_through_generic_callers_to_the_concrete_use() {
    let declarations = format!(
        "{KEEP}fn middle<U>(y: U) -> Unit {{\n  keep(y);\n}}\n\nfn outer<V>(z: Array<V>) -> Unit {{\n  let _ = z;\n}}\n\nfn top<W>(w: W) -> Unit {{\n  middle(w);\n}}\n"
    );
    rejected(&pure_program(&declarations, "top(true);"), &[ARGS]);
    accepted(&pure_program(&declarations, "top(1i);\n  outer([true]);"));
}

#[test]
fn a_generic_function_whose_signature_demands_a_nonzero_argument_is_checked_through_callers() {
    let declarations = "fn divide<T>(value: NonZero<T>) -> Unit {\n  let _ = value;\n}\n\nfn pass_on<U>(value: NonZero<U>) -> Unit {\n  divide(value);\n}\n\nfn make<U>(value: U) -> Unit {\n  let _ = Option.map(NonZero.from(value), (n) => divide(n));\n}\n";
    rejected(&pure_program(declarations, "make(true);"), &[ARGS]);
    accepted(&pure_program(declarations, "make(2i);"));
}

#[test]
fn a_function_nobody_calls_with_a_bad_type_is_accepted() {
    accepted(&pure_program(KEEP, ""));
}
