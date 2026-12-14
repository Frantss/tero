use tero_ast::{NodeIdGen, Program};
use tero_base::{
    BuildMode, Diagnostic, Diagnostics, FileKind, Origin, Roots, SourceMap, VirtualProject,
};
use tero_check::CheckInput;
use tero_lower::LowerInput;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stop {
    AfterParse,
    AfterCheck,
    AfterLower,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Phase {
    Sources,
    Lexed,
    Parsed,
    Projected,
    Resolved,
    Checked,
    Lowered,
}

#[derive(Debug)]
pub struct Compilation {
    pub sources: SourceMap,
    pub diagnostics: Vec<Diagnostic>,
    pub core: Option<tero_core::Program>,
    pub completed: Phase,
}

pub fn sources_for(project: &VirtualProject, mode: BuildMode) -> SourceMap {
    let mut sources = SourceMap::from_project(project, mode);
    for file in tero_library::FILES {
        sources.add(file.path, file.text, FileKind::Library, Origin::Library);
    }
    sources
}

pub fn compile(project: &VirtualProject, mode: BuildMode, stop: Stop) -> Compilation {
    compile_rooted(project, mode, stop, Roots::Entry)
}

pub fn compile_rooted(
    project: &VirtualProject,
    mode: BuildMode,
    stop: Stop,
    roots: Roots,
) -> Compilation {
    let sources = sources_for(project, mode);
    let mut diagnostics = Diagnostics::new();
    let mut completed = Phase::Sources;
    let core = run(
        &sources,
        mode,
        stop,
        roots,
        &mut diagnostics,
        &mut completed,
    );
    Compilation {
        sources,
        diagnostics: diagnostics.into_vec(),
        core,
        completed,
    }
}

fn run(
    sources: &SourceMap,
    mode: BuildMode,
    stop: Stop,
    roots: Roots,
    diagnostics: &mut Diagnostics,
    completed: &mut Phase,
) -> Option<tero_core::Program> {
    let mut ids = NodeIdGen::default();
    let mut lexed = Vec::new();
    for file in sources.files() {
        if matches!(file.origin, Origin::Missing | Origin::Excluded) {
            continue;
        }
        lexed.push((file, tero_lexer::lex(file, diagnostics)));
    }
    if !diagnostics.is_empty() {
        return None;
    }
    *completed = Phase::Lexed;
    let mut files = Vec::new();
    for (file, tokens) in &lexed {
        files.push(tero_parser::parse(file, tokens, &mut ids, diagnostics));
    }
    if !diagnostics.is_empty() {
        return None;
    }
    *completed = Phase::Parsed;
    if stop == Stop::AfterParse {
        return None;
    }
    let program = Program { files };
    let graph = tero_project::build_graph(sources, &program, diagnostics);
    if !diagnostics.is_empty() {
        return None;
    }
    *completed = Phase::Projected;
    let resolved = tero_resolve::resolve(sources, &program, &graph, diagnostics);
    if !diagnostics.is_empty() {
        return None;
    }
    *completed = Phase::Resolved;
    let check_input = CheckInput {
        sources,
        program: &program,
        graph: &graph,
        resolved: &resolved,
        mode,
        roots,
    };
    let typed = tero_check::check(&check_input, diagnostics);
    if !diagnostics.is_empty() {
        return None;
    }
    *completed = Phase::Checked;
    if stop == Stop::AfterCheck {
        return None;
    }
    let lower_input = LowerInput {
        sources,
        program: &program,
        graph: &graph,
        resolved: &resolved,
        typed: &typed,
        mode,
        roots,
    };
    let core = tero_lower::lower(&lower_input, diagnostics);
    if diagnostics.is_empty() && core.is_some() {
        *completed = Phase::Lowered;
    }
    core
}
