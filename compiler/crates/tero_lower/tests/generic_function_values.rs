mod support;

use support::*;
use tero_core::{FunctionKind, TypeKind};

const DECLARATIONS: &str = "type Holder<T> = {\n  value: T,\n};\n\ntype Pair<A, B> = {\n  first: A,\n  second: B,\n};\n\nfn ignore<T>(x: T) -> Unit {\n  let _ = x;\n}\n\nfn ignore_holder<T>(holder: Holder<T>) -> Unit {\n  let _ = holder;\n}\n\nfn ignore_option<T>(option: Option<T>) -> Unit {\n  let _ = option;\n}\n\nfn ignore_array<T>(items: Array<T>) -> Unit {\n  let _ = items;\n}\n\nfn ignore_two<A, B>(a: A, b: B) -> Unit {\n  let _ = a;\n  let _ = b;\n}\n\nfn ignore_mixed<T>(change: (Int) => Int, x: T) -> Int {\n  let _ = x;\n  return change(1i);\n}\n\nfn give<T>(x: T) -> T {\n  return x;\n}\n\nfn forward<T>(x: T) -> Unit {\n  ignore(x);\n}\n\nfn first_of<T>(items: Array<T>) -> Option<T> {\n  return Array.first(items);\n}\n\n";

fn lowers(statements: &str) -> tero_core::Program {
    lowered(&format!(
        "{DECLARATIONS}fn main() -> ExitCode {{\n  {statements}\n  return ExitCode.Success;\n}}\n"
    ))
}

fn function_typed_parameters(program: &tero_core::Program, name: &str) -> Vec<usize> {
    program
        .functions
        .iter()
        .filter(|function| {
            function.kind == FunctionKind::Declared && function.name.starts_with(name)
        })
        .map(|function| {
            let count = function
                .params
                .iter()
                .filter(|param| {
                    matches!(
                        program.types[function.locals[param.0 as usize].ty.0 as usize].kind,
                        TypeKind::Function { .. }
                    )
                })
                .count();
            assert_eq!(
                function.instance.callback_suspends.len(),
                count,
                "{}",
                function.name
            );
            count
        })
        .collect()
}

#[test]
fn a_type_parameter_filled_with_a_function_type_counts_as_a_function_parameter() {
    let program = lowers("ignore(() => 1i);");
    assert_eq!(function_typed_parameters(&program, "ignore<"), [1]);
}

#[test]
fn a_function_type_inside_a_generic_argument_is_not_a_function_parameter() {
    let program = lowers(
        "ignore_holder(Holder { value: () => 1i });\n  ignore_option(Option.Some { value: () => 1i });\n  ignore_array([() => 1i]);",
    );
    assert_eq!(function_typed_parameters(&program, "ignore_holder"), [0]);
    assert_eq!(function_typed_parameters(&program, "ignore_option"), [0]);
    assert_eq!(function_typed_parameters(&program, "ignore_array"), [0]);
}

#[test]
fn several_type_parameters_count_only_the_ones_filled_with_function_types() {
    let program = lowers(
        "ignore_two(() => 1i, 2i);\n  ignore_two(2i, () => 1i);\n  ignore_two(() => 1i, () => 2i);\n  ignore_two(1i, 2i);",
    );
    let mut counts = function_typed_parameters(&program, "ignore_two");
    counts.sort();
    assert_eq!(counts, [0, 1, 1, 2]);
}

#[test]
fn a_declared_function_type_and_a_filled_type_parameter_count_together() {
    let program = lowers("let _ = ignore_mixed((n) => n + 1i, () => 2i);");
    assert_eq!(function_typed_parameters(&program, "ignore_mixed"), [2]);
}

#[test]
fn a_function_type_comes_back_through_a_result() {
    lowers("let f = give(() => 1i);\n  let _ = f();");
    lowers("let f = give(give(() => 1i));\n  let _ = f();");
    lowers("let _ = first_of([() => 1i]);");
}

#[test]
fn a_generic_function_forwards_a_function_value_it_received() {
    let program = lowers("forward(() => 1i);");
    assert_eq!(function_typed_parameters(&program, "forward<"), [1]);
    assert_eq!(function_typed_parameters(&program, "ignore<"), [1]);
}

#[test]
fn a_handler_whose_setup_takes_a_function_value_counts_it() {
    let program = lowered(
        "effect Holder {\n  held() -> Int;\n}\n\nhandler keep(change: (Int) => Int) -> Holder {\n  let kept = change;\n\n  held() {\n    return kept(1i);\n  }\n}\n\nneeds Holder\nfn read() -> Int {\n  return Holder.held();\n}\n\nfn main() -> ExitCode {\n  with keep((n) => n + 1i);\n  let _ = read();\n  return ExitCode.Success;\n}\n",
    );
    let setup = program
        .functions
        .iter()
        .find(|function| function.name == "keep.setup")
        .expect("the handler setup");
    assert_eq!(setup.instance.callback_suspends.len(), 1);
}
