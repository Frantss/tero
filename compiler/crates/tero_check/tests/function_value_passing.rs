mod app;

use app::*;

const STORED: &str = "[capabilities.lambda.escape]";
const STORED_PARAMETER: &str = "[capabilities.lambda.escape_check]";
const DECLARATIONS: &str = "type Job = {\n  run: () => Unit,\n};\n\nfn same<T>(value: T) -> T {\n  return value;\n}\n\nfn wrap<T>(value: T) -> Option<T> {\n  return Option.Some { value };\n}\n\nfn call_twice(act: () => Unit) -> Unit {\n  act();\n  act();\n}\n\n";
const PRINT: &str = "() => Console.print(\"hi\")";

fn program(statements: &str) -> String {
    console_program(DECLARATIONS, statements)
}

#[test]
fn map_stores_the_function_returned_by_its_callback() {
    let source = console_program("", &format!("let _ = Array.map([1i], (_) => {PRINT});"));
    let outcome = compile_app(&source, tero_driver::Stop::AfterCheck);
    assert_eq!(outcome.findings, [STORED], "{}", outcome.rendered);
    assert!(
        outcome.rendered.contains("app/main.tero:5:34:"),
        "{}",
        outcome.rendered
    );
}

#[test]
fn map_tracks_callback_results_through_pipes_and_bindings() {
    for statements in [
        format!("let _ = [1i] |> Array.map(%, (_) => {PRINT}) |> Array.length(%);"),
        format!("let _ = Array.map([1i], (_) => {{ return same({PRINT}); }});"),
        format!("let make = () => {PRINT};\n  let _ = Array.map([1i], (_) => make());"),
        format!("let _ = Array.map_indexed([1i], (_, _) => {PRINT});"),
        format!("let _ = Array.zip_with([1i], [2i], (_, _) => {PRINT});"),
        "let make = (text) => () => Console.print(text);\n  let _ = Array.map([\"hi\"], make);".into(),
        "let make = (text) => () => Console.print(text);\n  let _ = make |> same(%) |> Array.map([\"hi\"], %);".into(),
        "let say = () => Console.print(\"hi\");\n  let _ = Array.map([1i], (_) => () => say());".into(),
        "let make = (text) => () => Console.print(text);\n  let _ = Array.map([\"hi\"], make);\n  let _ = Array.map([\"again\"], make);".into(),
        "let make = () => (text) => () => Console.print(text);\n  let _ = Array.map([\"hi\"], make());".into(),
        format!("let _ = Array.map([1i], (n) => match n {{ 0i => () => (), _ => {PRINT} }});"),
    ] {
        rejected(&program(&statements), &[STORED]);
    }
}

#[test]
fn map_cannot_store_a_function_parameter_returned_by_the_callback() {
    rejected(
        &pure_program(
            "fn jobs(act: () => Unit) -> Array<() => Unit> {\n  return Array.map([1i], (_) => act);\n}\n",
            "let _ = jobs(() => ());",
        ),
        &[STORED_PARAMETER],
    );
}

#[test]
fn map_can_run_effectful_callbacks_and_store_pure_results() {
    for statements in [
        "let _ = Array.map([1i], (n) => () => n);",
        "let _ = Array.map([1i], (n) => Console.print(\"{n}\"));",
        "let _ = Array.map([1i], (n) => { Console.print(\"hi\"); return () => n; });",
        "let make = (text) => () => Console.print(text);\n  let say = make(\"hi\");\n  say();",
        "let make = () => { Console.print(\"hi\"); return () => (); };\n  let _ = Array.map([1i], (_) => make());",
        "let make = () => (text) => Console.print(text);\n  let _ = Array.map([\"hi\"], make());",
    ] {
        accepted(&program(statements));
    }
    accepted(&pure_program(
        "from \"@tero/host\" import { Console };\n\nneeds Console, Tasks\nfn show(items: Array<Int>) -> Array<Unit> {\n  return Tasks.all(items, 2i, (n) => Console.print(\"{n}\"));\n}\n",
        "",
    ));
}

#[test]
fn a_function_value_that_uses_capabilities_may_pass_through_a_generic_identity_and_be_called() {
    accepted(&program(&format!("let say = same({PRINT});\n  say();")));
    accepted(&program(&format!(
        "let say = {PRINT} |> same(%) |> same(%);\n  say();"
    )));
    accepted(&program(&format!(
        "let say = Option.value_or(Option.None, {PRINT});\n  say();"
    )));
    accepted(&program(&format!(
        "let say = same({PRINT});\n  call_twice(say);\n  call_twice(same(say));"
    )));
}

#[test]
fn a_function_value_may_return_a_function_value_to_a_local_that_is_called_in_its_region() {
    accepted(&program(&format!(
        "let f = () => {PRINT};\n  let g = f();\n  g();"
    )));
}

#[test]
fn what_comes_back_from_a_generic_identity_is_still_not_stored_or_returned() {
    rejected(
        &program(&format!("let say = same({PRINT});\n  let _ = [say];")),
        &[STORED_PARAMETER],
    );
    rejected(&program(&format!("let _ = [same({PRINT})];")), &[STORED]);
    rejected(
        &program(&format!("let _ = Job {{ run: same({PRINT}) }};")),
        &[STORED],
    );
    rejected(
        &program(&format!(
            "let say = same({PRINT});\n  let _ = Array.append([], say);"
        )),
        &[STORED],
    );
    rejected(
        &program(&format!(
            "let _ = Array.append([], same({PRINT}) |> same(%) |> same(%));"
        )),
        &[STORED],
    );
    rejected(&program(&format!("let _ = wrap({PRINT});")), &[STORED]);
    rejected(
        &console_program(
            &format!(
                "{DECLARATIONS}needs Console\nfn make() -> () => Unit {{\n  return same({PRINT});\n}}\n"
            ),
            "let _ = make();",
        ),
        &[STORED],
    );
}

#[test]
fn what_a_function_value_hands_back_is_not_stored_either() {
    rejected(
        &program(&format!(
            "let f = () => {PRINT};\n  let g = f();\n  let _ = Job {{ run: g }};"
        )),
        &[STORED_PARAMETER],
    );
    rejected(
        &program(&format!(
            "let f = () => {PRINT};\n  let g = f();\n  let _ = Array.append([], g);"
        )),
        &[STORED],
    );
}

#[test]
fn a_function_parameter_that_comes_back_through_an_identity_is_not_stored() {
    accepted(&pure_program(
        &format!(
            "{DECLARATIONS}fn run(act: () => Unit) -> Unit {{\n  let again = same(act);\n  again();\n}}\n"
        ),
        "run(() => ());",
    ));
    rejected(
        &pure_program(
            &format!(
                "{DECLARATIONS}fn run(act: () => Unit) -> Job {{\n  return Job {{ run: same(act) }};\n}}\n"
            ),
            "let _ = run(() => ());",
        ),
        &[STORED_PARAMETER],
    );
}

#[test]
fn map_stores_function_results_from_parameter_callbacks() {
    for call in [
        "Array.map([1i], make)",
        "make |> same(%) |> Array.map([1i], %)",
        "Array.map([1i], (n) => make(n))",
        "Array.map([1i], match true { true => make, false => (_) => () => () })",
    ] {
        rejected(
            &pure_program(
                &format!(
                    "{DECLARATIONS}fn jobs(make: (Int) => () => Unit) -> Array<() => Unit> {{\n  return {call};\n}}\n"
                ),
                "",
            ),
            &[STORED_PARAMETER],
        );
    }
}

#[test]
fn map_runs_parameter_callbacks_without_storing_them() {
    accepted(&pure_program(
        "fn numbers(change: (Int) => Int) -> Array<Int> {\n  return Array.map([1i], change);\n}\n\nfn jobs(tick: () => Unit) -> Array<() => Unit> {\n  return Array.map([1i], (_) => { tick(); return () => (); });\n}\n",
        "",
    ));
}

const RUN: &str = "fn run<T>(f: () => T) -> T {\n  return f();\n}\n\n";

#[test]
fn callback_results_reach_storage_through_generic_returns() {
    for value in [
        format!("run(() => {PRINT})"),
        format!("Array.reduce([1i], () => (), (_, _) => {PRINT})"),
        format!("[1i] |> Array.reduce(%, () => (), (_, _) => {PRINT}) |> same(%)"),
        format!("run(() => run(() => {PRINT}))"),
    ] {
        rejected(
            &console_program(
                &format!("{DECLARATIONS}{RUN}"),
                &format!("let _ = Job {{ run: {value} }};"),
            ),
            &[STORED],
        );
    }
    rejected(
        &console_program(
            RUN,
            &format!("let _ = Array.map([1i], (_) => run(() => {PRINT}));"),
        ),
        &[STORED],
    );
    rejected(
        &console_program(
            &format!("{DECLARATIONS}{RUN}"),
            "let make = () => () => Console.print(\"hi\");\n  let _ = [make |> run(%) |> same(%)];",
        ),
        &[STORED],
    );
    rejected(
        &pure_program(
            "fn job(make: (() => Unit, Int) => () => Unit) -> () => Unit {\n  return Array.reduce([1i], () => (), make);\n}\n",
            "",
        ),
        &[STORED_PARAMETER],
    );
    rejected(
        &pure_program(
            &format!(
                "{RUN}fn job(make: () => () => Unit) -> () => Unit {{\n  return run(make);\n}}\n"
            ),
            "",
        ),
        &[STORED_PARAMETER],
    );
}

#[test]
fn callback_results_can_run_locally_and_pure_results_can_escape() {
    for statements in [
        format!("let act = run(() => {PRINT});\n  act();"),
        format!("let act = Array.reduce([1i], () => (), (_, _) => {PRINT});\n  act();"),
        "let _ = [run(() => { Console.print(\"hi\"); return () => (); })];".into(),
        "let _ = [Array.reduce([1i], () => (), (_, _) => () => ())];".into(),
    ] {
        accepted(&console_program(RUN, &statements));
    }
    accepted(&pure_program(
        &format!(
            "{RUN}fn job(tick: () => Unit) -> () => Unit {{\n  return run(() => {{ tick(); return () => (); }});\n}}\n"
        ),
        "",
    ));
}

fn timed(result: &str, body: &str) -> String {
    pure_program(
        &format!(
            "from \"@tero/host\" import {{ Clock, Console }};\n\n{DECLARATIONS}needs Clock, Console, Tasks\nfails TimedOut\nfn timed() -> {result} {{\n  {body}\n}}\n"
        ),
        "",
    )
}

#[test]
fn callback_results_from_within_only_escape_when_stored_or_returned() {
    let call = format!("try Tasks.within(Duration.seconds(1i), () => {PRINT})");
    rejected(&timed("() => Unit", &format!("return {call};")), &[STORED]);
    rejected(
        &timed("Job", &format!("return Job {{ run: {call} }};")),
        &[STORED],
    );
    rejected(
        &timed(
            "() => Unit",
            &format!(
                "return Duration.seconds(1i) |> try Tasks.within(%, () => {PRINT}) |> same(%);"
            ),
        ),
        &[STORED],
    );
    rejected(
        &pure_program(
            &format!(
                "from \"@tero/host\" import {{ Clock, Console }};\n\nneeds Clock, Console, Tasks\nfn timed() -> Result<() => Unit, TimedOut> {{\n  return catch Tasks.within(Duration.seconds(1i), () => {PRINT});\n}}\n"
            ),
            "",
        ),
        &[STORED],
    );
    accepted(&timed(
        "Unit",
        "try Tasks.within(Duration.seconds(1i), () => Console.print(\"hi\"));",
    ));
    accepted(&timed("Unit", &format!("let act = {call};\n  act();")));
    accepted(&timed(
        "() => Unit",
        "return try Tasks.within(Duration.seconds(1i), () => { Console.print(\"hi\"); return () => (); });",
    ));
}

#[test]
fn callback_results_can_be_callbacks_themselves() {
    rejected(
        &console_program(
            RUN,
            "let make = run(() => (text) => () => Console.print(text));\n  let _ = Array.map([\"hi\"], make);",
        ),
        &[STORED],
    );
    accepted(&console_program(
        RUN,
        "let show = run(() => (text) => Console.print(text));\n  let _ = Array.map([\"hi\"], show);",
    ));
}

#[test]
fn map_stores_variant_payloads_like_direct_construction() {
    for value in [
        format!("Option.Some {{ value: {PRINT} }}"),
        format!("Option.map(Option.Some {{ value: 1i }}, (_) => {PRINT})"),
        format!("Result.Ok<() => Unit, Int> {{ value: {PRINT} }}"),
        format!("Result.map(Result.Ok<Int, Int> {{ value: 1i }}, (_) => {PRINT})"),
        format!("Result.Err<Int, () => Unit> {{ error: {PRINT} }}"),
        format!(
            "Result.Err<Int, Int> {{ error: 1i }} |> Result.map_error(%, (_) => {PRINT}) |> Result.is_err(%)"
        ),
    ] {
        rejected(&program(&format!("let _ = {value};")), &[STORED]);
    }
    rejected(
        &console_program(
            RUN,
            &format!("let _ = Option.map(Option.Some {{ value: 1i }}, (_) => run(() => {PRINT}));"),
        ),
        &[STORED],
    );
    rejected(
        &pure_program(
            "fn job(make: (Int) => () => Unit) -> Option<() => Unit> {\n  return Option.map(Option.Some { value: 1i }, make);\n}\n",
            "",
        ),
        &[STORED_PARAMETER],
    );
    accepted(&program(
        "let _ = Option.map(Option.Some { value: 1i }, (n) => () => n);\n  let _ = Result.map(Result.Ok<Int, Int> { value: 1i }, (n) => Console.print(\"{n}\"));",
    ));
}

const CONTAINERS: &str = r#"type Parcel<T> = {
  value: T,
};

type Choice<T> =
  | Selected { value: T }
  | Empty;

fn pack<T>(value: T) -> Parcel<T> {
  return Parcel { value };
}

fn choose<T>(value: T) -> Choice<T> {
  return Choice.Selected { value };
}

fn build<T>(make: () => T) -> Parcel<Choice<T>> {
  return pack(choose(make()));
}
"#;

#[test]
fn callback_results_stored_in_user_containers_obey_the_direct_storage_rules() {
    let declarations = format!("{DECLARATIONS}{CONTAINERS}");
    for call in [
        "build(make)",
        "make |> same(%) |> build(%)",
        "pack(make())",
        "make() |> same(%) |> choose(%)",
        "Array.append([], make())",
    ] {
        rejected(
            &console_program(
                &declarations,
                &format!("let say = {PRINT};\n  let make = () => () => say();\n  let _ = {call};"),
            ),
            &[STORED],
        );
        rejected(
            &pure_program(
                &format!(
                    "{declarations}\nfn check_job(make: () => () => Unit) -> Unit {{\n  let _ = {call};\n}}\n"
                ),
                "",
            ),
            &[STORED_PARAMETER],
        );
    }
    for call in [
        "pack(act)",
        "act |> same(%) |> choose(%)",
        "build(() => act)",
    ] {
        rejected(
            &pure_program(
                &format!(
                    "{declarations}\nfn check_job(act: () => Unit) -> Unit {{\n  let _ = {call};\n}}\n"
                ),
                "",
            ),
            &[STORED_PARAMETER],
        );
    }
    lowers(&console_program(
        &declarations,
        "let _ = build(() => { Console.print(\"built\"); return () => (); });\n  let _ = choose(() => 1i);",
    ));
}

#[test]
fn callback_results_enter_the_task_array_but_the_task_itself_stays_local() {
    let program = |body: &str| {
        pure_program(
            &format!(
                "from \"@tero/host\" import {{ Console }};\n\nneeds Console, Tasks\nfn jobs() -> Unit {{\n  let _ = Tasks.all([1i], 1i, {body});\n}}\n"
            ),
            "",
        )
    };
    rejected(&program("(n) => () => Console.print(\"{n}\")"), &[STORED]);
    accepted(&program(
        "(n) => { Console.print(\"{n}\"); return () => n; }",
    ));
}

fn shadowed(before: &str, inside: &str) -> String {
    shadowed_with("", before, inside)
}

fn shadowed_with(extra: &str, before: &str, inside: &str) -> String {
    console_program(
        &format!(
            "{extra}{}",
            r#"fn same<T>(value: T) -> T {
  return value;
}

fn run_now<T>(make: () => T) -> T {
  return make();
}

effect Log {
  write(text: String) -> Unit;
}

needs Console
handler logger(prefix: String) -> Log {
  write(text) {
    Console.print("{prefix}{text}");
  }
}
"#
        ),
        &format!(
            "with logger(\"outer\");\n  {before}\n  let run = with logger(\"inner\") {{\n    Log.write(\"inside\");\n    {inside}\n  }};\n  run();"
        ),
    )
}

#[test]
fn callback_results_keep_the_handler_in_place_where_they_were_written() {
    let outer = "let say = () => Log.write(\"outside\");";
    for inside in [
        "return say;",
        "return match say, () => Log.write(\"inside\") { first, _ => first };",
        "return say |> same(%) |> same(%);",
        "let call = () => say();\n    return () => call();",
        "return run_now(() => say);",
    ] {
        lowers(&shadowed(outer, inside));
    }
    lowers(&shadowed(
        "Log.write(\"outside\");",
        "return () => { with logger(\"own\"); Log.write(\"inside\"); };",
    ));
    for inside in [
        "return () => Log.write(\"inside\");",
        "return match () => (), () => Log.write(\"inside\") { _, second => second };",
        "let say = () => Log.write(\"inside\");\n    let call = () => say();\n    return () => call();",
        "return (() => Log.write(\"inside\")) |> same(%) |> same(%);",
        "return run_now(() => () => Log.write(\"inside\"));",
    ] {
        rejected(
            &shadowed("Log.write(\"outside\");", inside),
            &["[capabilities.with.region]"],
        );
    }
}

const MEMO: &str = "fn memo<T>(make: () => T) -> () => T {
  let value = make();
  return () => value;
}

fn thunk<T>(value: T) -> () => T {
  return () => value;
}

";

fn thunk_findings(statements: &str) -> Vec<String> {
    let source = console_program(&format!("{DECLARATIONS}{MEMO}"), statements);
    compile_app(&source, tero_driver::Stop::AfterLower).findings
}

#[test]
fn a_callback_result_carried_by_a_returned_function_value_is_stored_like_an_argument() {
    for (through_callback, through_argument) in [
        (
            "let _ = [memo(() => {PRINT})];",
            "let _ = [thunk({PRINT})];",
        ),
        (
            "let again = memo(() => {PRINT});\n  let first = again();\n  first();",
            "let again = thunk({PRINT});\n  let first = again();\n  first();",
        ),
        (
            "let _ = (() => {PRINT}) |> memo(%) |> same(%);",
            "let _ = ({PRINT}) |> thunk(%) |> same(%);",
        ),
        (
            "let _ = same(memo(() => {PRINT}));",
            "let _ = same(thunk({PRINT}));",
        ),
        (
            "let build = () => {PRINT};\n  let _ = memo(build);",
            "let _ = thunk({PRINT});",
        ),
    ] {
        let through_callback = through_callback.replace("{PRINT}", PRINT);
        let through_argument = through_argument.replace("{PRINT}", PRINT);
        let callback = thunk_findings(&through_callback);
        let argument = thunk_findings(&through_argument);
        assert_eq!(callback, argument, "{through_callback}");
        assert_eq!(callback[..1], [STORED], "{through_callback}");
    }
    rejected(
        &console_program(
            &format!(
                "{DECLARATIONS}{MEMO}needs Console\nfn fresh() -> () => () => Unit {{\n  return memo(() => {PRINT});\n}}\n"
            ),
            "let _ = fresh();",
        ),
        &[STORED],
    );
    rejected(
        &pure_program(
            &format!(
                "{MEMO}fn job(make: () => () => Unit) -> () => () => Unit {{\n  return memo(make);\n}}\n"
            ),
            "",
        ),
        &[STORED_PARAMETER],
    );
}

#[test]
fn a_function_value_carried_by_a_returned_function_value_cannot_leave_an_inner_handler() {
    let before = "Log.write(\"outside\");";
    for inside in [
        "return memo(() => () => Log.write(\"inside\"));",
        "let again = memo(() => () => Log.write(\"inside\"));\n    return again;",
        "let again = memo(() => () => Log.write(\"inside\"));\n    return () => again();",
        "return thunk(() => Log.write(\"inside\"));",
    ] {
        rejected(
            &shadowed_with(MEMO, before, inside).replace("run();", "let _ = run();"),
            &[STORED],
        );
    }
}

#[test]
fn a_returned_function_value_may_carry_pure_callback_results_and_run_locally() {
    for statements in [
        "let _ = [memo(() => 1i)];",
        "let _ = [memo(() => () => 1i)];",
        "let _ = [memo(() => { Console.print(\"x\"); return () => 1i; })];",
        "let again = memo(() => Console.print(\"x\"));\n  again();",
        "let again = memo(() => 1i);\n  let _ = again();",
        "let again = memo(() => same(1i));\n  let _ = again();",
        "let _ = memo(() => same(() => 1i));",
    ] {
        accepted(&console_program(
            &format!("{DECLARATIONS}{MEMO}"),
            statements,
        ));
    }
    lowers(&shadowed_with(
        MEMO,
        "Log.write(\"outside\");",
        "let again = memo(() => Log.write(\"inside\"));\n    again();\n    return () => ();",
    ));
    lowers(&shadowed_with(
        MEMO,
        "Log.write(\"outside\");",
        "let _ = memo(() => 1i);\n    return same(() => ());",
    ));
}
