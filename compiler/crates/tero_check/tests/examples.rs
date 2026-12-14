use std::collections::BTreeSet;

use tero_ast::{NodeIdGen, Program};
use tero_base::{BuildMode, Code, Diagnostics, Origin, VirtualProject};
use tero_check::{CheckInput, check};
use tero_conformance::{Outcome, Suite, conformance_root, reference_root};
use tero_driver::{Compilation, Phase, sources_for};

fn compile_to_check(project: &VirtualProject, mode: BuildMode) -> Compilation {
    let sources = sources_for(project, mode);
    let mut diagnostics = Diagnostics::new();
    let mut completed = Phase::Sources;
    let mut lexed = Vec::new();
    for file in sources.files() {
        if matches!(file.origin, Origin::Missing | Origin::Excluded) {
            continue;
        }
        lexed.push((file, tero_lexer::lex(file, &mut diagnostics)));
    }
    let mut ids = NodeIdGen::default();
    let mut files = Vec::new();
    if diagnostics.is_empty() {
        completed = Phase::Lexed;
        for (file, tokens) in &lexed {
            files.push(tero_parser::parse(file, tokens, &mut ids, &mut diagnostics));
        }
    }
    if diagnostics.is_empty() && completed == Phase::Lexed {
        completed = Phase::Parsed;
        let program = Program { files };
        let graph = tero_project::build_graph(&sources, &program, &mut diagnostics);
        if diagnostics.is_empty() {
            completed = Phase::Projected;
            let resolved = tero_resolve::resolve(&sources, &program, &graph, &mut diagnostics);
            if diagnostics.is_empty() {
                let input = CheckInput {
                    sources: &sources,
                    program: &program,
                    graph: &graph,
                    resolved: &resolved,
                    mode,
                    roots: tero_base::Roots::Entry,
                };
                check(&input, &mut diagnostics);
                completed = Phase::Checked;
            }
        }
    }
    Compilation {
        sources,
        diagnostics: diagnostics
            .into_vec()
            .into_iter()
            .filter(|diagnostic| !matches!(diagnostic.code, Code::NotImplemented(_)))
            .collect(),
        core: None,
        completed,
    }
}

fn recorded() -> BTreeSet<String> {
    include_str!("examples.txt")
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn passing_keys() -> BTreeSet<String> {
    let suite = Suite::load(&reference_root(), &conformance_root()).expect("suite loads");
    let mut passing = BTreeSet::new();
    for (chapter, example) in suite.examples() {
        if suite.run_with(chapter, example, &compile_to_check) == Outcome::Pass {
            passing.insert(example.key.clone());
        }
    }
    passing
}

#[test]
fn recorded_examples_keep_passing_up_to_the_check_phase() {
    let passing = passing_keys();
    let missing: Vec<String> = recorded().difference(&passing).cloned().collect();
    assert!(missing.is_empty(), "no longer passing: {missing:?}");
}

#[test]
fn every_passing_example_of_my_chapters_is_recorded() {
    let passing = passing_keys();
    let recorded = recorded();
    let unrecorded: Vec<String> = passing
        .iter()
        .filter(|key| {
            ["06-types", "07-expressions", "08-bindings", "10-functions"]
                .iter()
                .any(|chapter| key.starts_with(chapter))
        })
        .filter(|key| !recorded.contains(*key))
        .cloned()
        .collect();
    assert!(
        unrecorded.is_empty(),
        "record these in tests/examples.txt:\n{}",
        unrecorded.join("\n")
    );
}
