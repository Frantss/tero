mod app;

use app::*;

const PARAMETER: &str = "[capabilities.lambda.escape_check]";
const DECLARATIONS: &str = "type Oops =\n  | Broken;\n\ntype Job = {\n  run: () => Unit,\n};\n\ntype Counter = {\n  n: Int,\n};\n\nfn keep<T>(value: T) -> T {\n  return value;\n}\n\nfn wrap<T>(value: T) -> Option<T> {\n  return Option.Some { value };\n}\n\nfn pure_task() -> () => Unit {\n  return () => ();\n}\n\nfails Oops\nfn risky() -> () => Unit {\n  return match true {\n    true => () => (),\n    false => fail Oops.Broken,\n  };\n}\n\nfails Oops\nfn risky_count() -> Int {\n  return match true {\n    true => 1i,\n    false => fail Oops.Broken,\n  };\n}\n\neffect Greeter {\n  greet(name: String) -> Unit;\n}\n\nhandler quiet_greeter() -> Greeter {\n  greet(name) {\n    let _ = name;\n  }\n}\n\n";

fn printing(setup: &str, carrier: &str) -> String {
    console_program(
        &format!(
            "{DECLARATIONS}needs Console\nfn leak() -> Unit {{\n  {setup}\n  let _ = Array.append([], {carrier});\n}}\n"
        ),
        "leak();",
    )
}

fn parameter(setup: &str, carrier: &str) -> String {
    console_program(
        &format!(
            "{DECLARATIONS}fn leak(f: () => Unit) -> Unit {{\n  {setup}\n  let _ = Array.append([], {carrier});\n}}\n"
        ),
        "leak(() => ());",
    )
}

fn leaks_both(setup: &str, printing_carrier: &str, parameter_carrier: &str) {
    leaks_each(setup, setup, printing_carrier, parameter_carrier);
}

fn leaks_each(
    printing_setup: &str,
    parameter_setup: &str,
    printing_carrier: &str,
    parameter_carrier: &str,
) {
    rejected(&printing(printing_setup, printing_carrier), &[STORED]);
    rejected(&parameter(parameter_setup, parameter_carrier), &[PARAMETER]);
}

const STORED: &str = "[capabilities.lambda.escape]";
const PRINT: &str = "() => Console.print(\"x\")";

#[test]
fn a_match_carries_a_function_value() {
    leaks_both(
        "",
        &format!("match true {{ true => {PRINT}, false => {PRINT} }}"),
        "match true { true => f, false => f }",
    );
    leaks_both(
        "",
        &format!("match true {{ true => match false {{ _ => {PRINT} }}, false => pure_task() }}"),
        "match true { true => match false { _ => f }, false => pure_task() }",
    );
    rejected(&parameter("", "match f { g => g }"), &[PARAMETER]);
}

#[test]
fn a_block_value_carries_a_function_value() {
    leaks_both(
        "",
        &format!("match true {{ _ => {{ let h = {PRINT}; return h; }} }}"),
        "match true { _ => { let h = f; return h; } }",
    );
    leaks_each(
        &format!("let carried = {{ let h = {PRINT}; return h; }};"),
        "let carried = { let h = f; return h; };",
        "carried",
        "carried",
    );
}

#[test]
fn a_function_value_that_calls_one_carries_it() {
    rejected(
        &printing(&format!("let say = {PRINT};"), "() => say()"),
        &[STORED],
    );
}

#[test]
fn a_catch_block_carries_a_function_value() {
    rejected(
        &printing(
            "",
            &format!("catch {{ let _ = try risky_count(); return {PRINT}; }}"),
        ),
        &[STORED],
    );
    rejected(
        &parameter("", "catch { let _ = try risky_count(); return f; }"),
        &[PARAMETER],
    );
}

#[test]
fn a_pipe_carries_the_value_it_starts_with() {
    leaks_both(
        "",
        &format!("match true {{ _ => {PRINT} }} |> keep(%) |> keep(%)"),
        "match true { _ => f } |> keep(%) |> keep(%)",
    );
    leaks_both(
        "",
        &format!("match true {{ _ => {PRINT} }} |> keep(%) |> wrap(%)"),
        "match true { _ => f } |> keep(%) |> wrap(%)",
    );
}

#[test]
fn a_with_block_carries_a_function_value_out_of_its_region() {
    let carried = rejected_findings(&printing(
        "",
        "with quiet_greeter() { return () => Greeter.greet(\"x\"); }",
    ));
    assert!(
        carried.iter().any(|finding| finding == STORED
            || finding == "[capabilities.with.region] unsupported"),
        "{carried:?}"
    );
    rejected(
        &parameter(
            "",
            "with quiet_greeter() { Greeter.greet(\"x\"); return f; }",
        ),
        &[PARAMETER],
    );
}

#[test]
fn a_function_value_in_a_stored_form_is_rejected_where_it_is_written() {
    rejected(&printing("", &format!("Job {{ run: {PRINT} }}")), &[STORED]);
    rejected(
        &printing("", &format!("Option.Some {{ value: {PRINT} }}")),
        &[STORED],
    );
    rejected(&printing("", &format!("[{PRINT}]")), &[STORED]);
    rejected(
        &printing("let base = [pure_task()];", &format!("[...base, {PRINT}]")),
        &[STORED],
    );
    rejected(&printing("", &format!("Job {{ run: {PRINT} }}")), &[STORED]);
    rejected(&printing("", &format!("#{{1i: {PRINT}}}")), &[STORED]);
}

#[test]
fn a_function_value_that_uses_no_capabilities_can_be_carried_every_way() {
    let partial = r#"type Other = | Missing;

fails Oops, Other
fn riskier(found: Bool) -> () => Unit {
  return match found {
    true => try risky(),
    false => fail Other.Missing,
  };
}
"#;
    let carriers = [
        "match true { true => pure_task(), false => () => () }",
        "match true { _ => { let h = () => (); return h; } }",
        "catch { let _ = try risky_count(); return () => (); }",
        "match true { _ => pure_task() } |> keep(%) |> keep(%)",
        "pure_task()",
        "catch risky()",
        "catch<Oops> risky()",
        "catch { return try catch<Oops> riskier(true); }",
        "Job { run: pure_task() }.run",
        "Option.Some { value: pure_task() }",
    ];
    for carrier in carriers {
        accepted(&console_program(
            &format!(
                "{DECLARATIONS}{partial}needs Console\nfn leak() -> Unit {{\n  Console.print(\"x\");\n  let _ = Array.append([], {carrier});\n}}\n"
            ),
            "leak();",
        ));
    }
}

#[test]
fn a_try_else_function_that_uses_capabilities_is_called_in_place_and_not_stored() {
    accepted(&console_program(
        &format!(
            "{DECLARATIONS}needs Console\nfails Oops\nfn count() -> Counter {{\n  return Counter {{ n: try risky_count() else (_) => {{ Console.print(\"failed\"); return Oops.Broken; }} }};\n}}\n"
        ),
        "let _ = catch count();",
    ));
}
