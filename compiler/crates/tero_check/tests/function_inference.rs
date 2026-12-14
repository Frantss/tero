mod app;

use app::*;

const UNDECIDED: &str = "[expressions.function.inference_fails] undecided";
const BOX: &str = "type Box = {\n  n: Int,\n};\n";

#[test]
fn a_let_bound_function_value_that_reads_a_field_of_its_parameter_is_undecided_even_when_a_later_call_would_give_it()
 {
    rejected(
        &pure_program(BOX, "let f = (x) => x.n;\n  let _ = f(Box { n: 1i });"),
        &[UNDECIDED],
    );
}

#[test]
fn a_function_value_whose_parameter_the_context_gives_reads_fields() {
    accepted(&pure_program(
        BOX,
        "let _ = Array.map([Box { n: 1i }], (x) => x.n);",
    ));
    accepted(&pure_program(
        &format!(
            "{BOX}fn apply(change: (Box) => Int, box: Box) -> Int {{\n  return change(box);\n}}\n"
        ),
        "let _ = apply((x) => x.n, Box { n: 1i });",
    ));
}
