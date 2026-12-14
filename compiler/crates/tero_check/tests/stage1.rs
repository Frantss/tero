mod support;

use support::{check_files, check_source};
use tero_types::{CallTarget, Ty, WithSource};

fn hello() -> support::Outcome {
    check_files(&[
        (
            "project.tero",
            include_str!("../../../programs/hello/project.tero"),
        ),
        (
            "app/mod.tero",
            include_str!("../../../programs/hello/app/mod.tero"),
        ),
        (
            "app/main.tero",
            include_str!("../../../programs/hello/app/main.tero"),
        ),
    ])
}

#[test]
fn hello_breaks_no_type_rule() {
    let outcome = hello();
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
}

#[test]
fn hello_fills_the_side_tables() {
    let outcome = hello();
    let typed = &outcome.typed;
    let main = outcome.resolved.main.expect("main");
    assert!(typed.signatures.contains_key(&main));
    assert!(typed.bodies.contains_key(&main));
    assert_eq!(typed.withs.len(), 1);
    let with = typed.withs.values().next().unwrap();
    assert!(matches!(with.source, WithSource::Handler(_)));
    assert_eq!(with.provides.len(), 1);
    assert!(with.setup_fails.is_empty());
    let operation_calls = typed
        .calls
        .values()
        .filter(|call| matches!(call.target, CallTarget::Operation { .. }))
        .count();
    assert_eq!(operation_calls, 1);
    let exit_code = typed.builtins.unwrap().exit_code;
    assert!(typed.expr_types.values().any(|ty| matches!(
        typed.types.get(*ty),
        Ty::Named { def, .. } if *def == exit_code
    )));
    assert!(typed.type_defs.contains_key(&exit_code));
}

#[test]
fn literals_let_names_and_arithmetic() {
    let outcome = check_source(
        "fn total(count: Int) -> Int {\n  let doubled = count + count;\n  let more = doubled * 3i - 1i;\n  return more;\n}\n",
    );
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    assert!(!outcome.typed.local_types.is_empty());
}

#[test]
fn interpolation_of_an_int_and_a_string() {
    let outcome = check_source(
        "fn line(count: Int, name: String) -> String {\n  return \"{name} has {count}\";\n}\n",
    );
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
}

#[test]
fn records_and_field_reads() {
    let outcome = check_source(
        "type Point = {\n  x: Int,\n  y: Int,\n};\n\nfn Point.sum(point: Point) -> Int {\n  return point.x + point.y;\n}\n\nfn origin() -> Int {\n  let point = Point { x: 0i, y: 1i };\n  return Point.sum(point);\n}\n",
    );
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    assert!(!outcome.typed.fields.is_empty());
}

#[test]
fn a_wrong_return_type_is_rejected() {
    let outcome = check_source("fn bad() -> Int {\n  return \"x\";\n}\n");
    assert_eq!(
        outcome.rules(),
        ["[types.literal.type]"],
        "{}",
        outcome.render()
    );
}

#[test]
fn the_library_type_checks() {
    let outcome = check_source("fn one() -> Int {\n  return 1i;\n}\n");
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
}
