mod app;

use app::*;

const RECURSIVE: &str = "[types.decl.recursive]";

#[test]
fn a_record_cannot_hold_itself_through_a_function_type() {
    rejected(
        &pure_program("type A = {\n  f: () => A,\n};\n", ""),
        &[RECURSIVE],
    );
    rejected(
        &pure_program("type A = {\n  f: (A) => Int,\n};\n", ""),
        &[RECURSIVE],
    );
    rejected(
        &pure_program(
            "type A = {\n  f: (Int) => Option<Int>,\n  g: () => (A) => Int,\n};\n",
            "",
        ),
        &[RECURSIVE],
    );
}

#[test]
fn a_record_cannot_reach_itself_through_another_record_and_a_function_type() {
    rejected(
        &pure_program(
            "type A = {\n  b: B,\n};\n\ntype B = {\n  f: () => A,\n};\n",
            "",
        ),
        &[RECURSIVE],
    );
}

#[test]
fn a_record_may_reach_itself_through_the_listed_types_even_beside_a_function_type() {
    accepted(&pure_program(
        "type Tree = {\n  children: Array<Tree>,\n  make: () => Int,\n};\n\ntype Folder = {\n  parent: Option<Folder>,\n  test: (Int) => Bool,\n};\n\ntype Expression =\n  | Number { value: Int }\n  | Call { run: () => Expression };\n\ntype Holder = {\n  next: Expression,\n};\n\ntype Pair = {\n  check: (Int) => Bool,\n  other: Folder,\n};\n",
        "",
    ));
}

#[test]
fn a_record_cannot_hold_itself_through_a_generic_record() {
    rejected(
        &pure_program(
            "type Box<T> = {\n  value: T,\n};\n\ntype A = {\n  inside: Box<A>,\n};\n",
            "",
        ),
        &[RECURSIVE],
    );
    accepted(&pure_program(
        "type Box<T> = {\n  value: T,\n};\n\ntype A = {\n  inside: Option<Box<A>>,\n  all: Box<Array<A>>,\n};\n",
        "",
    ));
}

#[test]
fn two_records_that_hold_each_other_get_one_diagnostic() {
    rejected(
        &pure_program("type A = {\n  b: B,\n};\n\ntype B = {\n  a: A,\n};\n", ""),
        &[RECURSIVE],
    );
}

#[test]
fn a_generic_record_whose_argument_grows_does_not_hang_the_check_of_the_record_that_holds_it() {
    rejected(
        &pure_program(
            "type L<T> = {\n  next: L<Option<T>>,\n  value: T,\n};\n\ntype C = {\n  list: L<Int>,\n};\n",
            "",
        ),
        &[RECURSIVE],
    );
}
