use tero_ast::{NodeIdGen, Program};
use tero_base::{BuildMode, Diagnostics, FileKind, Origin, SourceMap, VirtualProject};
use tero_check::CheckInput;
use tero_library::FILES;

const PROJECT: &str = "from \"@tero/build\" import { Project };\n\ntype Layer =\n  | App;\n\nfn project() -> Project<Layer> {\n  return Project { name: \"strict\", layers: [Layer.App], packages: [] };\n}\n";
const MODULE: &str = "from \"@tero/build\" import { Module };\nfrom \"project\" import { Layer };\n\nfn module() -> Module<Layer> {\n  return Module { layer: Layer.App, uses: [], exports: [] };\n}\n";
const MAIN: &str = "fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n";

fn sources(library_origin: Origin) -> SourceMap {
    let project = VirtualProject::new()
        .with_file("project.tero", PROJECT)
        .with_file("app/mod.tero", MODULE)
        .with_file("app/main.tero", MAIN);
    let mut sources = SourceMap::from_project(&project, BuildMode::Program);
    for file in FILES {
        sources.add(file.path, file.text, FileKind::Library, library_origin);
    }
    sources
}

#[test]
fn every_library_body_passes_the_checker_as_if_it_were_a_user_file() {
    let library = sources(Origin::Library);
    let strict = sources(Origin::User);
    let mut diagnostics = Diagnostics::new();
    let mut ids = NodeIdGen::default();
    let mut files = Vec::new();
    for file in library.files() {
        if matches!(file.origin, Origin::Missing | Origin::Excluded) {
            continue;
        }
        let tokens = tero_lexer::lex(file, &mut diagnostics);
        files.push(tero_parser::parse(
            file,
            &tokens,
            &mut ids,
            &mut diagnostics,
        ));
    }
    let program = Program { files };
    let graph = tero_project::build_graph(&library, &program, &mut diagnostics);
    let resolved = tero_resolve::resolve(&library, &program, &graph, &mut diagnostics);
    assert!(diagnostics.is_empty(), "{}", render(&diagnostics, &library));
    let input = CheckInput {
        sources: &strict,
        program: &program,
        graph: &graph,
        resolved: &resolved,
        mode: BuildMode::Program,
        roots: tero_base::Roots::Entry,
    };
    tero_check::check(&input, &mut diagnostics);
    assert!(diagnostics.is_empty(), "{}", render(&diagnostics, &strict));
}

fn render(diagnostics: &Diagnostics, sources: &SourceMap) -> String {
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(sources))
        .collect::<Vec<_>>()
        .join("\n")
}
