use tero_base::{BuildMode, VirtualProject};
use tero_driver::{Stop, compile};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Outcome {
    Reuses,
    Copies,
}

struct Case {
    function: &'static str,
    element: &'static str,
    program: &'static str,
    instance: &'static str,
    outcome: Outcome,
}

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"reuse\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [], exports: [] };\n}\n";

fn printed_core(main: &str) -> String {
    let project = VirtualProject::new()
        .with_file("project.tero", PROJECT)
        .with_file("app/mod.tero", MODULE)
        .with_file("app/main.tero", main);
    let compilation = compile(&project, BuildMode::Program, Stop::AfterLower);
    let rendered: Vec<String> = compilation
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect();
    assert!(rendered.is_empty(), "{rendered:#?}");
    tero_core::print_program(compilation.core.as_ref().expect("a lowered program"))
}

fn instance_block<'a>(core: &'a str, instance: &str) -> &'a str {
    let marker = format!("  instance {instance} <");
    let at = core
        .find(&marker)
        .unwrap_or_else(|| panic!("no instance {instance}"));
    let start = core[..at].rfind("\nfn ").map_or(0, |found| found + 1);
    let end = core[at..]
        .find("\nfn ")
        .map_or(core.len(), |found| at + found);
    &core[start..end]
}

fn accumulator_is_reused(block: &str) -> Result<(), String> {
    if !block.contains("consumes true") {
        return Err("no grow consumes its base".to_string());
    }
    let tails: Vec<&str> = block
        .lines()
        .filter(|line| line.trim_start().starts_with("tailcall "))
        .collect();
    if !tails
        .iter()
        .any(|line| line.contains("reuses") || line.contains("owned_pass_through"))
    {
        return Err(format!(
            "no tail argument reuses the accumulator: {tails:?}"
        ));
    }
    if block.contains(" _copy: ") {
        return Err("the loop copies a value".to_string());
    }
    Ok(())
}

const CASES: &[Case] = &[
    Case {
        function: "map",
        element: "Int",
        program: "fn main() -> ExitCode {\n  let out = Array.map([1i, 2i], (n) => n * 2i);\n  return ExitCode.Failure { code: Array.length(out) };\n}\n",
        instance: "array_map_loop",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "map",
        element: "Item",
        program: "type Item = {\n  id: Int,\n  name: String,\n};\n\nfn main() -> ExitCode {\n  let out = Array.map([1i, 2i], (n) => Item { id: n, name: \"x\" });\n  return ExitCode.Failure { code: Array.length(out) };\n}\n",
        instance: "array_map_loop",
        outcome: Outcome::Copies,
    },
    Case {
        function: "map",
        element: "Item->Int",
        program: "type Item = {\n  id: Int,\n  name: String,\n};\n\nfn main() -> ExitCode {\n  let out = Array.map([Item { id: 1i, name: \"a\" }], (item) => item.id);\n  return ExitCode.Failure { code: Array.length(out) };\n}\n",
        instance: "array_map_loop",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "map_indexed",
        element: "Int",
        program: "fn main() -> ExitCode {\n  let out = Array.map_indexed([1i, 2i], (n, i) => n + i);\n  return ExitCode.Failure { code: Array.length(out) };\n}\n",
        instance: "array_map_indexed_loop",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "map_indexed",
        element: "Item",
        program: "type Item = {\n  id: Int,\n  name: String,\n};\n\nfn main() -> ExitCode {\n  let out = Array.map_indexed([1i, 2i], (n, i) => Item { id: n + i, name: \"x\" });\n  return ExitCode.Failure { code: Array.length(out) };\n}\n",
        instance: "array_map_indexed_loop",
        outcome: Outcome::Copies,
    },
    Case {
        function: "filter",
        element: "Int",
        program: "fn main() -> ExitCode {\n  let out = Array.filter([1i, 2i], (n) => n > 1i);\n  return ExitCode.Failure { code: Array.length(out) };\n}\n",
        instance: "array_filter_loop",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "filter",
        element: "Item",
        program: "type Item = {\n  id: Int,\n  name: String,\n};\n\nfn main() -> ExitCode {\n  let out = Array.filter([Item { id: 1i, name: \"a\" }], (item) => item.id > 0i);\n  return ExitCode.Failure { code: Array.length(out) };\n}\n",
        instance: "array_filter_loop",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "flatten",
        element: "Int",
        program: "fn main() -> ExitCode {\n  let out = Array.flatten([[1i], [2i, 3i]]);\n  return ExitCode.Failure { code: Array.length(out) };\n}\n",
        instance: "array_flatten_loop",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "flatten",
        element: "Item",
        program: "type Item = {\n  id: Int,\n  name: String,\n};\n\nfn main() -> ExitCode {\n  let out = Array.flatten([[Item { id: 1i, name: \"a\" }]]);\n  return ExitCode.Failure { code: Array.length(out) };\n}\n",
        instance: "array_flatten_loop",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "sort",
        element: "Int",
        program: "fn main() -> ExitCode {\n  let out = Array.sort([3i, 1i, 2i], (a, b) => Int.compare(a, b));\n  return ExitCode.Failure { code: Array.length(out) };\n}\n",
        instance: "array_sort_merge",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "sort",
        element: "Item",
        program: "type Item = {\n  id: Int,\n  name: String,\n};\n\nfn main() -> ExitCode {\n  let out = Array.sort([Item { id: 2i, name: \"a\" }, Item { id: 1i, name: \"b\" }], (a, b) => Int.compare(a.id, b.id));\n  return ExitCode.Failure { code: Array.length(out) };\n}\n",
        instance: "array_sort_merge",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "partition",
        element: "Int",
        program: "fn main() -> ExitCode {\n  let out = Array.partition([1i, 2i], (n) => n > 1i);\n  return ExitCode.Failure { code: Array.length(out.matching) };\n}\n",
        instance: "array_partition_loop",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "partition",
        element: "Item",
        program: "type Item = {\n  id: Int,\n  name: String,\n};\n\nfn main() -> ExitCode {\n  let out = Array.partition([Item { id: 1i, name: \"a\" }], (item) => item.id > 0i);\n  return ExitCode.Failure { code: Array.length(out.matching) };\n}\n",
        instance: "array_partition_loop",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "zip_with",
        element: "Int",
        program: "fn main() -> ExitCode {\n  let out = Array.zip_with([1i, 2i], [3i, 4i], (a, b) => a + b);\n  return ExitCode.Failure { code: Array.length(out) };\n}\n",
        instance: "array_zip_with_loop",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "zip_with",
        element: "Item",
        program: "type Item = {\n  id: Int,\n  name: String,\n};\n\nfn main() -> ExitCode {\n  let out = Array.zip_with([1i, 2i], [3i, 4i], (a, b) => Item { id: a + b, name: \"x\" });\n  return ExitCode.Failure { code: Array.length(out) };\n}\n",
        instance: "array_zip_with_loop",
        outcome: Outcome::Copies,
    },
    Case {
        function: "Result.all",
        element: "Int",
        program: "type Bad =\n  | Broken;\n\nfn main() -> ExitCode {\n  let out = catch Result.all([Result.Ok { value: 1i }, Result.Err { error: Bad.Broken }]);\n  return match out {\n    Result.Ok { value } => ExitCode.Failure { code: Array.length(value) },\n    Result.Err { error: Bad.Broken } => ExitCode.Failure { code: 2i },\n  };\n}\n",
        instance: "result_all_loop",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "Map.from_array",
        element: "Int",
        program: "fn main() -> ExitCode {\n  let out = Map.from_array([Entry { key: 1i, value: 2i }]);\n  return ExitCode.Failure { code: Map.size(out) };\n}\n",
        instance: "map_insert_all",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "Map.from_array",
        element: "Item",
        program: "type Item = {\n  id: Int,\n  name: String,\n};\n\nfn main() -> ExitCode {\n  let out = Map.from_array([Entry { key: 1i, value: Item { id: 1i, name: \"a\" } }]);\n  return ExitCode.Failure { code: Map.size(out) };\n}\n",
        instance: "map_insert_all",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "Map.filter",
        element: "Int",
        program: "fn main() -> ExitCode {\n  let out = Map.filter(#{ 1i: 2i }, (k, v) => v > k);\n  return ExitCode.Failure { code: Map.size(out) };\n}\n",
        instance: "map_filter_loop",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "Map.merge",
        element: "Int",
        program: "fn main() -> ExitCode {\n  let out = Map.merge(#{ 1i: 2i }, #{ 3i: 4i });\n  return ExitCode.Failure { code: Map.size(out) };\n}\n",
        instance: "map_insert_all",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "Set.from_array",
        element: "Int",
        program: "fn main() -> ExitCode {\n  let out = Set.from_array([1i, 2i]);\n  return ExitCode.Failure { code: Set.size(out) };\n}\n",
        instance: "set_insert_all",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "Set.union",
        element: "Int",
        program: "fn main() -> ExitCode {\n  let out = Set.union(#[1i], #[2i]);\n  return ExitCode.Failure { code: Set.size(out) };\n}\n",
        instance: "set_insert_all",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "Set.intersection",
        element: "Int",
        program: "fn main() -> ExitCode {\n  let out = Set.intersection(#[1i, 2i], #[2i]);\n  return ExitCode.Failure { code: Set.size(out) };\n}\n",
        instance: "set_select_loop",
        outcome: Outcome::Reuses,
    },
    Case {
        function: "Set.difference",
        element: "Int",
        program: "fn main() -> ExitCode {\n  let out = Set.difference(#[1i, 2i], #[2i]);\n  return ExitCode.Failure { code: Set.size(out) };\n}\n",
        instance: "set_select_loop",
        outcome: Outcome::Reuses,
    },
];

#[test]
fn every_loop_that_can_reuse_its_accumulator_does() {
    let mut failures = Vec::new();
    for case in CASES.iter().filter(|case| case.outcome == Outcome::Reuses) {
        let core = printed_core(case.program);
        let block = instance_block(&core, case.instance);
        if let Err(reason) = accumulator_is_reused(block) {
            failures.push(format!(
                "{} over {}: {reason}\n{block}",
                case.function, case.element
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_loops_the_analysis_cannot_yet_help_still_copy() {
    for case in CASES.iter().filter(|case| case.outcome == Outcome::Copies) {
        let core = printed_core(case.program);
        let block = instance_block(&core, case.instance);
        assert!(
            accumulator_is_reused(block).is_err(),
            "{} over {} now reuses its accumulator: move it to the reusing cases",
            case.function,
            case.element
        );
    }
}
