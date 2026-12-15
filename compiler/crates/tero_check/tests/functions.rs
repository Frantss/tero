mod support;

use support::{accepts, accepts_with_data, rejects, rejects_with_data};

#[test]
fn a_function_has_one_declaration_per_name() {
    rejects(
        "fn size(value: Int) -> Int {\n  return value;\n}\n\nfn size(value: Int, other: Int) -> Int {\n  return value;\n}\n",
        &["functions.declaration.no_overloading"],
    );
    rejects_with_data(
        "fn Stage.size(value: Int) -> Int {\n  return value;\n}\n\nfn Stage.size(value: Int, other: Int) -> Int {\n  return value;\n}\n",
        &["functions.declaration.no_overloading"],
    );
    accepts_with_data(
        "fn Stage.size(value: Int) -> Int {\n  return value;\n}\n\nfn Invoice.size(value: Int) -> Int {\n  return value;\n}\n\nfn size(value: Int) -> Int {\n  return value;\n}\n",
    );
}

#[test]
fn the_body_must_return_the_declared_type() {
    accepts("fn answer() -> Int {\n  return 1i;\n}\n");
    rejects(
        "fn answer(flag: Bool) -> Int {\n  return flag;\n}\n",
        &["types.subtype.none"],
    );
    rejects(
        "fn answer() -> Int {\n  let x = 1i;\n}\n",
        &["bindings.block.value"],
    );
}

#[test]
fn a_unit_function_ends_without_return() {
    accepts("fn nothing() -> Unit {\n  let x = 1i;\n}\n");
    rejects(
        "fn nothing() -> Unit {\n  return ();\n}\n",
        &["bindings.block.unit"],
    );
}

#[test]
fn generic_functions_infer_their_type_arguments() {
    accepts(
        "fn first<T>(items: Array<T>) -> Option<T> {\n  return Array.get(items, 0i);\n}\n\nfn use_it() -> Option<Int> {\n  return first([1i, 2i]);\n}\n",
    );
    accepts_with_data(
        "type Page<T> = { items: Array<T>, next: Option<String> };\n\nfn Page.first<T>(page: Page<T>) -> Option<T> {\n  return Array.get(page.items, 0i);\n}\n\nfn use_it(page: Page<Invoice>) -> Option<Invoice> {\n  return Page.first(page);\n}\n",
    );
}

#[test]
fn a_call_mismatch_reports_the_argument() {
    rejects(
        "fn first<T>(items: Array<T>, fallback: T) -> T {\n  return fallback;\n}\n\nfn use_it(flag: Bool) -> Int {\n  return first([1i], flag);\n}\n",
        &["types.subtype.none"],
    );
}

#[test]
fn needs_and_fails_lines_are_read_into_signatures() {
    let outcome = support::check_source(
        "type Failure =\n  | Broken;\n\neffect Log {\n  write(text: String) -> Unit;\n}\n\nneeds Log\nfails Failure\nfn run() -> Unit {\n  Log.write(\"x\");\n  fail Failure.Broken;\n}\n",
    );
    let main = outcome
        .resolved
        .defs
        .iter()
        .find(|def| def.name == "run")
        .expect("run")
        .id;
    let sig = outcome.typed.signatures.get(&main).expect("signature");
    assert_eq!(sig.needs.len(), 1);
    assert_eq!(sig.fails.len(), 1);
    assert_eq!(sig.type_params, 0);
}

#[test]
fn a_failing_call_records_its_failures_and_a_catch_gives_a_result() {
    let source = "type Failure =\n  | Broken\n  | Lost;\n\nfails Failure\nfn risky() -> Int {\n  fail Failure.Broken;\n}\n\nfn safe() -> Int {\n  let outcome = catch risky();\n  return match outcome {\n    Result.Ok { value } => value,\n    Result.Err { error: Failure.Broken } => 0i,\n    Result.Err { error: Failure.Lost } => 1i,\n  };\n}\n";
    let outcome = support::check_source(source);
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    assert_eq!(outcome.typed.catches.len(), 1);
    let info = outcome.typed.catches.values().next().unwrap();
    assert_eq!(info.handled.len(), 1);
    assert!(info.rest.is_empty());
}

#[test]
fn unnecessary_marks_point_to_the_mark_in_source() {
    for (mark, rule) in [
        ("try", "[failures.try.extra]"),
        ("catch", "[failures.catch.nothing]"),
    ] {
        let source = format!(
            "fn safe() -> Int {{ return 1i; }}\nfn run() -> Unit {{\n  let _ = {mark} safe();\n}}"
        );
        let outcome = support::check_source(&source);
        assert_eq!(outcome.rules(), [rule], "{}", outcome.render());
        assert!(
            outcome
                .render()
                .starts_with(&format!("app/example.tero:3:11: {rule}:")),
            "{}",
            outcome.render()
        );
    }
}

#[test]
fn unnecessary_marks_use_the_failures_left_at_the_call_site() {
    rejects(
        "type Fault = | Missing;\nfails Fault\nfn read() -> Int { fail Fault.Missing; }\nfails Fault\nfn run() -> Int { return try Int.abs(try read()); }",
        &["failures.try.extra"],
    );
    rejects(
        "type Fault = | Missing;\nfn run() -> Int { return try Int.abs(1i) else (_) => Fault.Missing; }",
        &["failures.try.extra"],
    );
    rejects(
        "type Fault = | Missing;\nfails Fault\nfn read() -> Int { fail Fault.Missing; }\nfn run() -> Unit { let _ = try catch<Fault> read(); }",
        &["failures.try.extra"],
    );
    rejects(
        "fn run(f: () => Int) -> Int { return try f(); }",
        &["failures.try.extra"],
    );
    rejects(
        "fn run() -> Unit { let _ = catch { return 1i; }; }",
        &["failures.catch.nothing"],
    );
    rejects(
        "fn run() -> Int { return 1i |> try Int.abs(%) |> Int.abs(%); }",
        &["failures.try.extra"],
    );
}

#[test]
fn a_catch_naming_an_unknown_failure_breaks_the_rule() {
    rejects(
        "type A =\n  | One;\n\ntype B =\n  | Two;\n\nfails A\nfn risky() -> Int {\n  fail A.One;\n}\n\nfails A\nfn run() -> Int {\n  let outcome = try catch<B> risky();\n  fail A.One;\n}\n",
        &["failures.catch.unknown"],
    );
}

#[test]
fn a_partial_catch_keeps_the_rest() {
    let source = "type A =\n  | One;\n\ntype B =\n  | Two;\n\nfails A, B\nfn risky(flag: Bool) -> Int {\n  return match flag {\n    true => fail A.One,\n    false => fail B.Two,\n  };\n}\n\nfails B\nfn run() -> Int {\n  let outcome = try catch<A> risky(true);\n  return 1i;\n}\n";
    let outcome = support::check_source(source);
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    let info = outcome.typed.catches.values().next().unwrap();
    assert_eq!(info.rest.len(), 1);
}

#[test]
fn a_catch_block_collects_the_failures_of_its_statements() {
    let source = "type A =\n  | One;\n\ntype B =\n  | Two;\n\nfails A\nfn first() -> Int {\n  fail A.One;\n}\n\nfails B\nfn second() -> Int {\n  fail B.Two;\n}\n\nfn run() -> Int {\n  let outcome = catch {\n    let one = try first();\n    let two = try second();\n    return one + two;\n  };\n  return match outcome {\n    Result.Ok { value } => value,\n    Result.Err { error: A.One } => 1i,\n    Result.Err { error: B.Two } => 2i,\n  };\n}\n";
    let outcome = support::check_source(source);
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    let info = outcome.typed.catches.values().next().unwrap();
    assert_eq!(info.handled.len(), 2);
}

#[test]
fn a_try_else_maps_the_failure() {
    accepts(
        "type Inner =\n  | Small;\n\ntype Outer =\n  | Big { cause: Inner };\n\nfails Inner\nfn risky() -> Int {\n  fail Inner.Small;\n}\n\nfails Outer\nfn run() -> Int {\n  return try risky() else (error) => Outer.Big { cause: error };\n}\n",
    );
}

#[test]
fn handlers_and_with_are_typed() {
    let source = "effect Log {\n  write(text: String) -> Unit;\n  size() -> Int;\n}\n\nhandler silent_log() -> Log {\n  write(text) {\n    let _ = text;\n  }\n\n  size() {\n    return 0i;\n  }\n}\n\nneeds Log\nfn run() -> Int {\n  Log.write(\"x\");\n  return Log.size();\n}\n\nfn run_all() -> Int {\n  with silent_log();\n  return run();\n}\n";
    let outcome = support::check_source(source);
    assert!(outcome.diagnostics.is_empty(), "{}", outcome.render());
    assert_eq!(outcome.typed.operation_impls.len(), 2);
    assert_eq!(outcome.typed.withs.len(), 1);
}

#[test]
fn a_handler_with_arguments_is_checked() {
    let source = "effect Log {\n  size() -> Int;\n}\n\nhandler fixed_log(size: Int) -> Log {\n  size() {\n    return size;\n  }\n}\n\nneeds Log\nfn run() -> Int {\n  return Log.size();\n}\n\nfn run_all(flag: Bool) -> Int {\n  with fixed_log(flag);\n  return run();\n}\n";
    rejects(source, &["types.subtype.none"]);
}
