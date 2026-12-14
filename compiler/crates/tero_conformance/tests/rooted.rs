use tero_base::{BuildMode, Roots};
use tero_conformance::{Suite, conformance_root, reference_root};
use tero_driver::{Phase, Stop, compile_rooted};

type Producer = fn(usize) -> String;

fn core_of(source: &str, roots: Roots) -> tero_core::Program {
    let suite = Suite::load(&reference_root(), &conformance_root()).expect("suite loads");
    let mut project = suite.base_project();
    project.insert("app/example.tero", source);
    let compilation = compile_rooted(&project, BuildMode::Program, Stop::AfterLower, roots);
    let rendered: Vec<String> = compilation
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect();
    assert!(rendered.is_empty(), "{}\n{source}", rendered.join("\n"));
    assert_eq!(compilation.completed, Phase::Lowered);
    compilation.core.expect("Core IR")
}

fn function_names(core: &tero_core::Program) -> Vec<String> {
    core.functions
        .iter()
        .map(|function| function.name.clone())
        .collect()
}

const WORLD: &str = "effect Tick {\n  next() -> Int;\n}\n\nhandler fixed_tick() -> Tick {\n  next() {\n    return 7i;\n  }\n}\n\nhandler ticking() {\n  with fixed_tick();\n}\n\nlet max_attempts = 3i;\n\nfn unused() -> Int {\n  return max_attempts;\n}\n";

#[test]
fn a_normal_build_drops_what_main_does_not_reach() {
    let core = core_of(WORLD, Roots::Entry);
    assert_eq!(function_names(&core), ["main"]);
    assert!(core.handlers.is_empty());
    assert!(core.constants.is_empty());
}

#[test]
fn rooting_every_declaration_keeps_functions_handlers_groups_and_constants() {
    let core = core_of(WORLD, Roots::Every);
    let names = function_names(&core);
    assert!(names.contains(&"main".to_string()), "{names:?}");
    assert!(names.contains(&"unused".to_string()), "{names:?}");
    assert!(
        core.handlers
            .iter()
            .any(|handler| handler.name == "fixed_tick")
    );
    assert_eq!(core.constants.len(), 1);
    assert!(
        core.functions
            .iter()
            .any(|function| matches!(function.kind, tero_core::FunctionKind::Operation { .. }))
    );
}

#[test]
fn a_generic_function_nothing_instantiates_is_rooted_at_int() {
    let source = "fn first<T>(items: Array<T>) -> Option<T> {\n  return Array.get(items, 0i);\n}\n";
    let names = function_names(&core_of(source, Roots::Every));
    assert!(names.contains(&"first<Int>".to_string()), "{names:?}");
    assert_eq!(
        function_names(&core_of(source, Roots::Entry)),
        ["main"],
        "a normal build drops it"
    );
}

#[test]
fn a_type_parameter_of_a_fails_line_is_rooted_at_a_sum_type() {
    let source = "fails E\nfn unwrap<T, E>(result: Result<T, E>) -> T {\n  return match result {\n    Result.Ok { value } => value,\n    Result.Err { error } => fail error,\n  };\n}\n";
    let names = function_names(&core_of(source, Roots::Every));
    assert!(
        names.contains(&"unwrap<Int, Ordering>".to_string()),
        "{names:?}"
    );
}

#[test]
fn a_generic_function_the_example_instantiates_is_rooted_at_those_types_only() {
    let source = "fn first<T>(items: Array<T>) -> Option<T> {\n  return Array.get(items, 0i);\n}\n\nfn word() -> Option<String> {\n  return first([\"a\"]);\n}\n";
    let names = function_names(&core_of(source, Roots::Every));
    assert!(names.contains(&"first<String>".to_string()), "{names:?}");
    assert!(!names.contains(&"first<Int>".to_string()), "{names:?}");
    assert!(names.contains(&"word".to_string()), "{names:?}");
}

fn plain_functions(count: usize) -> String {
    (0..count)
        .map(|index| format!("fn plain_{index}() -> Int {{\n  return {index}i;\n}}\n"))
        .collect()
}

fn generic_functions(count: usize) -> String {
    (0..count)
        .map(|index| format!("fn generic_{index}<T>(value: T) -> T {{\n  return value;\n}}\n"))
        .collect()
}

fn handlers(count: usize) -> String {
    let mut source = String::from("effect Tick {\n  next() -> Int;\n}\n");
    for index in 0..count {
        source.push_str(&format!(
            "handler tick_{index}() -> Tick {{\n  next() {{\n    return {index}i;\n  }}\n}}\n"
        ));
    }
    source
}

fn constants(count: usize) -> String {
    (0..count)
        .map(|index| format!("let limit_{index} = {index}i;\n"))
        .collect()
}

#[test]
fn the_work_of_rooting_grows_with_the_number_of_declarations_and_no_faster() {
    let sizes = [8, 16, 32];
    let producers: [(&str, Producer); 4] = [
        ("functions", plain_functions),
        ("generic functions", generic_functions),
        ("handlers", handlers),
        ("constants", constants),
    ];
    for (label, make) in producers {
        let measure = |count: usize, roots: Roots| {
            let core = core_of(&make(count), roots);
            core.functions.len() + core.handlers.len() + core.constants.len()
        };
        let entry: Vec<usize> = sizes.iter().map(|n| measure(*n, Roots::Entry)).collect();
        assert_eq!(
            entry[0], entry[2],
            "{label}: a normal build's work does not depend on unreached declarations"
        );
        let every: Vec<usize> = sizes.iter().map(|n| measure(*n, Roots::Every)).collect();
        let step = every[1] - every[0];
        assert_eq!(every[2] - every[1], 2 * step, "{label}: {every:?}");
        assert!(step >= sizes[1] - sizes[0], "{label}: {every:?}");
        assert_eq!(step % (sizes[1] - sizes[0]), 0, "{label}: {every:?}");
    }
}
