mod exports;
mod typescript;
mod wire;

pub use typescript::render_typescript;
pub use wire::{OutputKind, WireError, decode_project, diagnostics_json, encode_project};

use tero_base::{BuildMode, Diagnostic, SourceMap, VirtualProject};
use tero_driver::Stop;
use tero_wasm::EmitError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompileOutput {
    Module(Vec<u8>),
    Diagnostics(String),
}

pub fn compile_project(project: &VirtualProject) -> CompileOutput {
    let mut compilation = tero_driver::compile(project, BuildMode::Program, Stop::AfterLower);
    if compilation
        .core
        .as_ref()
        .is_some_and(tero_wasm::missing_machine_wait)
    {
        drop(compilation);
        compilation = tero_driver::compile_rooted(
            project,
            BuildMode::Program,
            Stop::AfterLower,
            tero_base::Roots::Every,
        );
    }
    if !compilation.diagnostics.is_empty() {
        return CompileOutput::Diagnostics(diagnostics_json(
            &compilation.sources,
            &compilation.diagnostics,
            None,
        ));
    }
    let Some(core) = compilation.core else {
        return internal(
            &compilation.sources,
            "the front end gave neither Core IR nor a diagnostic",
        );
    };
    match tero_wasm::emit(&core, &compilation.sources) {
        Ok(bytes) => CompileOutput::Module(bytes),
        Err(error) => emit_failure(&compilation.sources, &error),
    }
}

fn internal(sources: &SourceMap, message: &str) -> CompileOutput {
    CompileOutput::Diagnostics(diagnostics_json(
        sources,
        &[],
        Some((None, message, "internal")),
    ))
}

fn emit_failure(sources: &SourceMap, error: &EmitError) -> CompileOutput {
    let message = error.to_string();
    let (span, kind) = match error {
        EmitError::NotImplemented { span, .. } => (*span, "not_implemented"),
        EmitError::Internal(_) => (None, "internal"),
    };
    CompileOutput::Diagnostics(diagnostics_json(
        sources,
        &[] as &[Diagnostic],
        Some((span, &message, kind)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_project_gives_diagnostics_not_a_panic() {
        let output = compile_project(&VirtualProject::new());
        let CompileOutput::Diagnostics(json) = output else {
            panic!("diagnostics");
        };
        assert!(json.starts_with('['), "{json}");
        assert!(json.contains("\"kind\":"), "{json}");
    }
}
