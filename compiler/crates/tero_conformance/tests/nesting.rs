use tero_base::{BuildMode, Code, Diagnostic, VirtualProject};
use tero_driver::{Compilation, Phase, Stop, compile};
use tero_parser::NESTING_LIMIT;

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"deep\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [\"@tero/host\"], exports: [] };\n}\n";
const MAIN: &str = "from \"@tero/host\" import { Console, native_console };\n\nfn main() -> ExitCode {\n  with native_console();\n  let value = deep();\n  Console.print(\"{value}\");\n  return ExitCode.Success;\n}\n";
const SMALL_STACK_BYTES: usize = 4 * 1024 * 1024;

struct Shape {
    name: &'static str,
    deep: fn(usize) -> String,
    parse_only: bool,
}

fn wrap(depth: usize, open: &str, middle: &str, close: &str) -> String {
    format!("{}{}{}", open.repeat(depth), middle, close.repeat(depth))
}

fn function(returns: &str, body: &str) -> String {
    format!("fn deep() -> {returns} {{\n  return {body};\n}}\n")
}

fn parentheses(depth: usize) -> String {
    function("Int", &wrap(depth, "(", "1i", ")"))
}

fn negations(depth: usize) -> String {
    function("Int", &wrap(depth, "-", "1i", ""))
}

fn nots(depth: usize) -> String {
    function(
        "Int",
        &format!(
            "match {} {{ true => 1i, false => 0i }}",
            wrap(depth, "not ", "true", "")
        ),
    )
}

fn arrays(depth: usize) -> String {
    function(
        "Int",
        &format!("Array.length({})", wrap(depth, "[", "1i", "]")),
    )
}

fn array_types(depth: usize) -> String {
    format!(
        "fn deep() -> Int {{\n  return Array.length(Array.empty<{}>());\n}}\n",
        wrap(depth, "Array<", "Int", ">")
    )
}

fn parameter_types(depth: usize) -> String {
    format!(
        "fn count(_: {}) -> Int {{\n  return 1i;\n}}\n\nfn deep() -> Int {{\n  return count([]);\n}}\n",
        wrap(depth, "Array<", "Int", ">")
    )
}

fn blocks(depth: usize) -> String {
    let mut text = String::from("fn deep() -> Int {\n");
    for level in 0..depth {
        text.push_str(&format!("{}let a{level} = {{\n", "  ".repeat(level + 1)));
    }
    text.push_str(&format!("{}return 1i;\n", "  ".repeat(depth + 1)));
    for level in (0..depth).rev() {
        text.push_str(&format!("{}}};\n", "  ".repeat(level + 1)));
        text.push_str(&format!("{}return a{level};\n", "  ".repeat(level + 1)));
    }
    text.push_str("}\n");
    text
}

fn patterns(depth: usize) -> String {
    let mut text = String::from("type T0 = { v: Int };\n");
    for level in 1..=depth {
        text.push_str(&format!("type T{level} = {{ v: T{} }};\n", level - 1));
    }
    let mut value = String::from("T0 { v: 1i }");
    let mut pattern = String::from("T0 { v: item }");
    for level in 1..=depth {
        value = format!("T{level} {{ v: {value} }}");
        pattern = format!("T{level} {{ v: {pattern} }}");
    }
    text.push_str(&format!(
        "\nfn deep() -> Int {{\n  return match ({value}) {{\n    {pattern} => item,\n  }};\n}}\n"
    ));
    text
}

fn array_patterns(depth: usize) -> String {
    function(
        "Int",
        &format!(
            "match {} {{ {} => item, _ => 0i }}",
            wrap(depth, "[", "1i", "]"),
            wrap(depth, "[", "item", "]")
        ),
    )
}

fn pipes_nested(depth: usize) -> String {
    function(
        "Int",
        &wrap(
            depth,
            "1i |> Int.max(%, ",
            "1i |> Int.abs(%) |> Int.abs(%)",
            ") |> Int.abs(%)",
        ),
    )
}

fn function_values(depth: usize) -> String {
    let mut text = String::new();
    for level in 0..depth {
        text.push_str(&format!(
            "Array.map([{}], (a{level}) => ",
            if level == 0 {
                "1i".to_string()
            } else {
                format!("a{}", level - 1)
            }
        ));
    }
    text.push_str(&format!("[a{}]", depth - 1));
    text.push_str(&")".repeat(depth));
    function("Int", &format!("Array.length({text})"))
}

fn additions(depth: usize) -> String {
    function("Int", &format!("1i{}", " + 1i".repeat(depth)))
}

fn logic(depth: usize) -> String {
    function(
        "Int",
        &format!(
            "match true{} {{ true => 1i, false => 0i }}",
            " and true".repeat(depth)
        ),
    )
}

fn match_arms(depth: usize) -> String {
    format!(
        "fn deep() -> Int {{\n  let x = 1i;\n  return {};\n}}\n",
        wrap(depth, "match x { 1i => ", "1i", ", _ => 0i }")
    )
}

fn calls(depth: usize) -> String {
    function("Int", &wrap(depth, "Int.abs(", "1i", ")"))
}

fn mixed(depth: usize) -> String {
    let mut text = String::from("1i");
    for level in (0..depth).rev() {
        text = match level % 5 {
            0 => format!("({text})"),
            1 => format!("Int.abs({text})"),
            2 => format!("match x {{ 1i => {text}, _ => 0i }}"),
            3 => format!(
                "match x {{ 1i => {{ let v{level} = {text}; return v{level}; }}, _ => 0i }}"
            ),
            _ => format!("Array.length(Array.map([1i], (b{level}) => Int.max(b{level}, {text})))"),
        };
    }
    format!("fn deep() -> Int {{\n  let x = 1i;\n  return {text};\n}}\n")
}

fn field_chain(depth: usize) -> String {
    function("Int", &format!("value{}", ".a".repeat(depth)))
}

fn angle_ladder(depth: usize) -> String {
    function("Int", &format!("f{}", "<A".repeat(depth)))
}

fn function_types(depth: usize) -> String {
    format!(
        "fn deep(items: {}) -> Int {{\n  return 1i;\n}}\n",
        wrap(depth, "(Int) => ", "Int", "")
    )
}

fn map_literals(depth: usize) -> String {
    function("Int", &wrap(depth, "#{1i: ", "1i", "}"))
}

fn fail_chain(depth: usize) -> String {
    function("Int", &wrap(depth, "fail ", "1i", ""))
}

fn try_chain(depth: usize) -> String {
    function("Int", &wrap(depth, "try ", "f()", ""))
}

fn match_scrutinees(depth: usize) -> String {
    function("Int", &wrap(depth, "match ", "x", " { _ => 1i }"))
}

fn statements(count: usize) -> String {
    format!(
        "fn deep() -> Int {{\n{}  return 1i;\n}}\n",
        "  let _ = Int.abs(1i);\n".repeat(count)
    )
}

fn array_items(count: usize) -> String {
    function(
        "Int",
        &format!("Array.length([1i{}])", ", 1i".repeat(count)),
    )
}

fn shapes() -> Vec<Shape> {
    let full = |name, deep: fn(usize) -> String| Shape {
        name,
        deep,
        parse_only: false,
    };
    let parse_only = |name, deep: fn(usize) -> String| Shape {
        name,
        deep,
        parse_only: true,
    };
    vec![
        full("parentheses", parentheses),
        full("negations", negations),
        full("nots", nots),
        full("arrays", arrays),
        full("array_types", array_types),
        full("parameter_types", parameter_types),
        full("blocks", blocks),
        full("patterns", patterns),
        full("array_patterns", array_patterns),
        full("pipes_nested", pipes_nested),
        full("function_values", function_values),
        full("additions", additions),
        full("logic", logic),
        full("match_arms", match_arms),
        full("calls", calls),
        full("mixed", mixed),
        parse_only("field_chain", field_chain),
        parse_only("function_types", function_types),
        parse_only("map_literals", map_literals),
        parse_only("fail_chain", fail_chain),
    ]
}

fn project_with(deep: &str) -> VirtualProject {
    let deep = format!("from \"@tero/host\" import {{ Console, native_console }};\n\n{deep}");
    VirtualProject::new()
        .with_file("project.tero", PROJECT)
        .with_file("app/mod.tero", MODULE)
        .with_file("app/main.tero", MAIN)
        .with_file("app/deep.tero", &deep)
}

struct Outcome {
    compilation: Compilation,
    backend: Option<String>,
}

fn run(project: VirtualProject, stop: Stop) -> Outcome {
    std::thread::Builder::new()
        .stack_size(SMALL_STACK_BYTES)
        .spawn(move || {
            let compilation = compile(&project, BuildMode::Program, stop);
            let backend = compilation.core.as_ref().map(|core| {
                tero_core::validate(core).expect("the Core IR is valid");
                match tero_wasm::emit(core, &compilation.sources) {
                    Ok(bytes) => format!("emitted {} bytes", bytes.len()),
                    Err(error) => error.to_string(),
                }
            });
            Outcome {
                compilation,
                backend,
            }
        })
        .expect("a thread")
        .join()
        .expect("the compiler overflowed its stack or panicked")
}

fn limit_diagnostics(compilation: &Compilation) -> Vec<&Diagnostic> {
    compilation
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == Code::Unsupported(tero_rules::notation::GRAMMAR))
        .collect()
}

fn explain(outcome: &Outcome) -> String {
    let compilation = &outcome.compilation;
    compilation
        .diagnostics
        .iter()
        .take(4)
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect::<Vec<_>>()
        .join("\n")
}

fn stop_for(shape: &Shape) -> Stop {
    if shape.parse_only {
        Stop::AfterParse
    } else {
        Stop::AfterLower
    }
}

fn exceeds_limit(shape: &Shape, depth: usize) -> bool {
    let outcome = run(project_with(&(shape.deep)(depth)), stop_for(shape));
    !limit_diagnostics(&outcome.compilation).is_empty()
}

fn deepest_accepted(shape: &Shape) -> usize {
    let mut accepted = 1;
    let mut rejected = 2 * NESTING_LIMIT;
    assert!(!exceeds_limit(shape, accepted), "{}", shape.name);
    assert!(exceeds_limit(shape, rejected), "{}", shape.name);
    while rejected - accepted > 1 {
        let middle = (accepted + rejected) / 2;
        if exceeds_limit(shape, middle) {
            rejected = middle;
        } else {
            accepted = middle;
        }
    }
    accepted
}

#[test]
fn every_nesting_kind_just_under_the_limit_passes_every_phase_without_overflow() {
    for shape in shapes() {
        let depth = deepest_accepted(&shape);
        assert!(
            depth >= NESTING_LIMIT / 3,
            "{} is cut off at {depth}, far below the limit {NESTING_LIMIT}",
            shape.name
        );
        let outcome = run(project_with(&(shape.deep)(depth)), stop_for(&shape));
        let reached = outcome.compilation.completed;
        if shape.parse_only {
            assert_eq!(
                reached,
                Phase::Parsed,
                "{} at {depth}\n{}",
                shape.name,
                explain(&outcome)
            );
        } else {
            assert_eq!(
                reached,
                Phase::Lowered,
                "{} at {depth}\n{}",
                shape.name,
                explain(&outcome)
            );
            let backend = outcome.backend.expect("Core IR");
            assert!(
                backend.starts_with("emitted") || backend.contains("does not implement"),
                "{} at {depth}: {backend}",
                shape.name
            );
        }
    }
}

#[test]
fn every_nesting_kind_just_over_the_limit_gives_one_diagnostic() {
    for shape in shapes() {
        let depth = deepest_accepted(&shape) + 1;
        let outcome = run(project_with(&(shape.deep)(depth)), stop_for(&shape));
        let compilation = &outcome.compilation;
        assert_eq!(
            compilation.diagnostics.len(),
            1,
            "{} at {depth}\n{}",
            shape.name,
            explain(&outcome)
        );
        let diagnostic = &compilation.diagnostics[0];
        assert_eq!(limit_diagnostics(compilation).len(), 1, "{}", shape.name);
        assert_eq!(
            compilation.sources.get(diagnostic.span.file).path,
            "app/deep.tero"
        );
        assert_eq!(compilation.completed, Phase::Lexed, "{}", shape.name);
        assert!(compilation.core.is_none());
    }
}

#[test]
fn nesting_far_beyond_the_limit_gives_one_diagnostic_and_no_overflow() {
    for shape in shapes() {
        let outcome = run(project_with(&(shape.deep)(20_000)), stop_for(&shape));
        let compilation = &outcome.compilation;
        assert_eq!(
            compilation.diagnostics.len(),
            1,
            "{}\n{}",
            shape.name,
            explain(&outcome)
        );
        assert_eq!(limit_diagnostics(compilation).len(), 1, "{}", shape.name);
    }
}

#[test]
fn the_deepest_parenthesised_value_leaves_room_for_the_function_body_and_the_literal() {
    let parentheses = shapes()
        .into_iter()
        .find(|shape| shape.name == "parentheses")
        .unwrap();
    assert_eq!(deepest_accepted(&parentheses), NESTING_LIMIT - 2);
}

#[test]
fn a_long_unclosed_angle_ladder_gives_one_diagnostic() {
    let outcome = run(project_with(&angle_ladder(20_000)), Stop::AfterParse);
    assert_eq!(
        outcome.compilation.diagnostics.len(),
        1,
        "{}",
        explain(&outcome)
    );
    assert_eq!(limit_diagnostics(&outcome.compilation).len(), 1);
}

#[test]
fn a_long_chain_of_try_marks_gives_one_diagnostic() {
    let outcome = run(project_with(&try_chain(20_000)), Stop::AfterParse);
    assert_eq!(
        outcome.compilation.diagnostics.len(),
        1,
        "{}",
        explain(&outcome)
    );
    assert_eq!(limit_diagnostics(&outcome.compilation).len(), 1);
}

#[test]
fn a_long_chain_of_nested_match_scrutinees_gives_one_diagnostic() {
    let outcome = run(project_with(&match_scrutinees(20_000)), Stop::AfterParse);
    assert_eq!(
        outcome.compilation.diagnostics.len(),
        1,
        "{}",
        explain(&outcome)
    );
    assert_eq!(limit_diagnostics(&outcome.compilation).len(), 1);
}

#[test]
fn a_hundred_thousand_statements_are_a_flat_sequence() {
    let outcome = run(project_with(&statements(100_000)), Stop::AfterLower);
    assert_eq!(
        outcome.compilation.completed,
        Phase::Lowered,
        "{}",
        explain(&outcome)
    );
}

#[test]
fn a_hundred_thousand_array_items_are_a_flat_sequence() {
    let outcome = run(project_with(&array_items(100_000)), Stop::AfterLower);
    assert_eq!(
        outcome.compilation.completed,
        Phase::Lowered,
        "{}",
        explain(&outcome)
    );
}

#[test]
fn a_hundred_thousand_step_operator_chain_gives_one_diagnostic() {
    for text in [additions(100_000), logic(100_000)] {
        let outcome = run(project_with(&text), Stop::AfterLower);
        assert_eq!(
            outcome.compilation.diagnostics.len(),
            1,
            "{}",
            explain(&outcome)
        );
        assert_eq!(limit_diagnostics(&outcome.compilation).len(), 1);
    }
}
