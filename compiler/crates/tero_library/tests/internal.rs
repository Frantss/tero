use tero_base::{BuildMode, Code, VirtualProject};
use tero_driver::{Stop, compile};
use tero_library::{INTERNAL_FUNCTIONS, StdModule};

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"internal\", layers: [Layer.App], packages: [] };\n}\n";
const UNKNOWN: &str = "unknown_function_xyz";

fn module_file(uses: &str) -> String {
    format!(
        "from \"@tero/build\" import {{ Module }};\nfrom \"project\" import {{ Layer }};\n\nfn module() -> Module<Layer> {{\n  return Module {{ layer: Layer.App, uses: [{uses}], exports: [] }};\n}}\n"
    )
}

fn diagnostics_of(main: &str, uses: &str) -> Vec<String> {
    let project = VirtualProject::new()
        .with_file("project.tero", PROJECT)
        .with_file("app/mod.tero", &module_file(uses))
        .with_file("app/main.tero", main);
    let compilation = compile(&project, BuildMode::Program, Stop::AfterCheck);
    compilation
        .diagnostics
        .iter()
        .filter(|diagnostic| !matches!(diagnostic.code, Code::NotImplemented(_)))
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect()
}

fn user_names() -> Vec<&'static str> {
    INTERNAL_FUNCTIONS
        .iter()
        .filter(|(module, _)| *module == StdModule::Prelude)
        .map(|(_, name)| *name)
        .collect()
}

fn reaches_like_an_unknown_name(template: &str, uses: &str) {
    let unknown = diagnostics_of(&template.replace("NAME", UNKNOWN), uses);
    assert!(
        !unknown.is_empty(),
        "an unknown name must be reported: {template}"
    );
    for name in user_names() {
        let reported = diagnostics_of(&template.replace("NAME", name), uses);
        let expected: Vec<String> = unknown
            .iter()
            .map(|line| line.replace(UNKNOWN, name))
            .collect();
        assert_eq!(reported, expected, "{template} with {name}");
        for line in &reported {
            assert!(!line.contains("internal"), "{line}");
        }
    }
}

#[test]
fn a_direct_call_is_an_unknown_name() {
    reaches_like_an_unknown_name(
        "fn main() -> ExitCode {\n  let out = NAME([1i], 2i);\n  return ExitCode.Success;\n}\n",
        "",
    );
}

#[test]
fn a_function_value_reference_is_an_unknown_name() {
    reaches_like_an_unknown_name(
        "fn main() -> ExitCode {\n  let out = NAME;\n  return ExitCode.Success;\n}\n",
        "",
    );
}

#[test]
fn a_qualified_call_in_each_prelude_namespace_is_an_unknown_function() {
    for namespace in ["Array", "Map", "Set", "Result", "Option", "Int"] {
        let template = format!(
            "fn main() -> ExitCode {{\n  let out = {namespace}.NAME([1i], 2i);\n  return ExitCode.Success;\n}}\n"
        );
        reaches_like_an_unknown_name(&template, "");
    }
}

#[test]
fn an_import_from_each_standard_module_is_an_unknown_name() {
    for module in ["@tero/host", "@tero/build"] {
        let template = format!(
            "from \"{module}\" import {{ NAME }};\n\nfn main() -> ExitCode {{\n  return ExitCode.Success;\n}}\n"
        );
        reaches_like_an_unknown_name(&template, &format!("\"{module}\""));
    }
}

#[test]
fn a_user_may_declare_a_function_with_the_same_name() {
    for name in user_names() {
        let main = format!(
            "fn {name}(items: Array<Int>) -> Int {{\n  return Array.length(items);\n}}\n\nfn main() -> ExitCode {{\n  return ExitCode.Failure {{ code: {name}([1i]) }};\n}}\n"
        );
        assert_eq!(diagnostics_of(&main, ""), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn a_user_declaration_does_not_change_the_public_function() {
    let main = "fn array_map_loop(items: Array<Int>) -> Int {\n  return Array.length(items);\n}\n\nfn main() -> ExitCode {\n  let doubled = Array.map([1i, 2i], (n) => n * 2i);\n  return ExitCode.Failure { code: array_map_loop(doubled) };\n}\n";
    assert_eq!(diagnostics_of(main, ""), Vec::<String>::new());
}
