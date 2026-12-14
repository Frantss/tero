mod support;

use support::check_source;

#[test]
fn every_library_body_type_checks() {
    let outcome = check_source("fn anchor() -> Int {\n  return 1i;\n}\n");
    let library_failures: Vec<String> = outcome
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(&outcome.sources))
        .collect();
    assert!(
        library_failures.is_empty(),
        "{}",
        library_failures.join("\n")
    );
    let bodies = tero_library::FILES.len();
    assert!(bodies > 10);
    assert!(outcome.typed.expr_types.len() > 500);
}

#[test]
fn library_bodies_have_facts_and_signatures() {
    let outcome = check_source("fn anchor() -> Int {\n  return 1i;\n}\n");
    let reduce = outcome
        .resolved
        .defs
        .iter()
        .find(|def| def.name == "reduce")
        .expect("Array.reduce")
        .id;
    assert!(outcome.typed.bodies.contains_key(&reduce));
    assert_eq!(outcome.typed.signatures[&reduce].type_params, 2);
}
