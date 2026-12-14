mod app;

use app::*;

const EFFECTS: &str = "[matching.guard.effects]";

const CHECK: &str = "type Check = {\n  applies: (Int) => Bool,\n};\n\nfn make_check() -> Check {\n  return Check { applies: (n) => n > 3i };\n}\n\nfn make_applies() -> (Int) => Bool {\n  return (n) => n > 3i;\n}\n";

fn in_guard(declarations: &str, statements: &str) -> String {
    console_program(&format!("{CHECK}{declarations}"), statements)
}

#[test]
fn a_guard_cannot_call_a_local_function_value_that_prints() {
    rejected(
        &console_program(
            "",
            "let g = () => { Console.print(\"x\"); return true; };\n  match true { _ when g() => (), _ => () };",
        ),
        &[EFFECTS],
    );
}

#[test]
fn a_guard_cannot_call_a_function_parameter() {
    rejected(
        &in_guard(
            "fn pick(g: () => Bool) -> Int {\n  return match 1i { _ when g() => 1i, _ => 2i };\n}\n",
            "let _ = pick(() => true);",
        ),
        &[EFFECTS],
    );
}

#[test]
fn a_guard_cannot_call_the_parameter_of_a_function_value() {
    rejected(
        &in_guard(
            "",
            "let pick = (g) => match 1i { _ when g() => 1i, _ => 2i };\n  let _ = pick(() => true);",
        ),
        &[EFFECTS],
    );
}

#[test]
fn a_guard_cannot_call_a_local_that_aliases_a_parameter() {
    rejected(
        &in_guard(
            "fn pick(g: () => Bool) -> Int {\n  let h = g;\n  return match 1i { _ when h() => 1i, _ => 2i };\n}\n",
            "let _ = pick(() => true);",
        ),
        &[EFFECTS],
    );
}

#[test]
fn a_guard_cannot_call_a_name_that_a_pattern_binds_to_a_parameter() {
    rejected(
        &in_guard(
            "fn pick(g: () => Bool) -> Int {\n  return match g {\n    h => match 1i { _ when h() => 1i, _ => 2i },\n  };\n}\n",
            "let _ = pick(() => true);",
        ),
        &[EFFECTS],
    );
}

#[test]
fn a_guard_cannot_call_a_function_value_that_calls_a_parameter_or_a_printer() {
    rejected(
        &in_guard(
            "fn pick(g: () => Bool) -> Int {\n  let h = () => g();\n  return match 1i { _ when h() => 1i, _ => 2i };\n}\n",
            "let _ = pick(() => true);",
        ),
        &[EFFECTS],
    );
    rejected(
        &in_guard(
            "",
            "let say = () => Console.print(\"x\");\n  let h = () => { say(); return true; };\n  let _ = match 1i { _ when h() => 1i, _ => 2i };",
        ),
        &[EFFECTS],
    );
}

#[test]
fn a_guard_cannot_pass_an_unknown_function_value_to_a_library_function() {
    rejected(
        &in_guard(
            "fn pick(g: (Int) => Bool) -> Int {\n  return match 1i { _ when Array.any([1i], g) => 1i, _ => 2i };\n}\n",
            "let _ = pick((_) => true);",
        ),
        &[EFFECTS],
    );
}

#[test]
fn a_guard_cannot_write_a_function_value_that_uses_capabilities() {
    rejected(
        &in_guard(
            "",
            "let _ = match 1i { _ when Array.any([1i], (_) => { Console.print(\"x\"); return true; }) => 1i, _ => 2i };",
        ),
        &[EFFECTS],
    );
}

#[test]
fn a_guard_may_call_function_values_that_use_no_capabilities() {
    accepted(&in_guard(
        "",
        "let big = (n) => n > 3i;\n  let _ = match 5i { n when big(n) => 1i, _ => 2i };",
    ));
    accepted(&in_guard(
        "",
        "let _ = match 5i { n when Array.any([n], (m) => m > 3i) => 1i, _ => 2i };",
    ));
    accepted(&in_guard(
        "",
        "let applies = make_check().applies;\n  let _ = match 5i { n when applies(n) => 1i, _ => 2i };",
    ));
    accepted(&in_guard(
        "",
        "let applies = make_applies();\n  let _ = match 5i { n when applies(n) => 1i, _ => 2i };",
    ));
    accepted(&in_guard(
        "fn pick(check: Check, n: Int) -> Int {\n  let applies = check.applies;\n  return match n { _ when applies(n) => 1i, _ => 2i };\n}\n",
        "let _ = pick(make_check(), 1i);",
    ));
}
