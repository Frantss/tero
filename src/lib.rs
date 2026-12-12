pub mod check;
pub mod core;
pub mod diagnostic;
pub mod js;
pub mod project;
pub mod resolve;
pub mod source;
pub mod span;
pub mod syntax;

use std::path::Path;

use diagnostic::Diagnostic;
use project::SourceSet;
use syntax::ast;

pub fn compile_path(entry: &Path) -> Result<String, String> {
    let sources = project::load_path(entry)
        .map_err(|failure| diagnostic::render_all(&failure.diagnostics, &failure.sources))?;
    compile_sources(sources)
}

pub fn compile_standalone(source: &str, file_name: &str) -> Result<String, String> {
    let sources = project::load_standalone(source, file_name)
        .map_err(|failure| diagnostic::render_all(&failure.diagnostics, &failure.sources))?;
    compile_sources(sources)
}

fn compile_sources(sources: SourceSet) -> Result<String, String> {
    let source_map = sources.sources.clone();
    compile_checked(sources)
        .map_err(|diagnostics| diagnostic::render_all(&diagnostics, &source_map))
}

fn compile_checked(sources: SourceSet) -> Result<String, Vec<Diagnostic>> {
    let files = parse_all(&sources)?;
    let (files, node_count) = files;
    let resolved = resolve::resolve(sources, files, node_count)?;
    let checked = check::check(resolved)?;
    let program = crate::core::lower::lower(&checked);
    Ok(js::emit(&program))
}

fn parse_all(sources: &SourceSet) -> Result<(Vec<ast::File>, u32), Vec<Diagnostic>> {
    let mut next_node_id = 0;
    let mut files = Vec::new();
    let mut diagnostics = Vec::new();
    for file in &sources.sources.files {
        match syntax::parse(file.id, &file.text, &mut next_node_id) {
            Ok(parsed) => files.push(parsed),
            Err(problems) => diagnostics.extend(problems),
        }
    }
    if diagnostics.is_empty() {
        Ok((files, next_node_id))
    } else {
        Err(diagnostics)
    }
}
