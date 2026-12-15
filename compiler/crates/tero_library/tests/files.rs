mod common;

use std::collections::BTreeSet;

use common::*;
use tero_base::{BuildMode, Diagnostics, FileKind, Origin, SourceMap, VirtualProject};
use tero_library::{FILES, StdModule};

#[test]
fn every_library_file_lexes_without_a_diagnostic() {
    let mut map = SourceMap::from_project(&VirtualProject::new(), BuildMode::Program);
    for file in FILES {
        let id = map.add(file.path, file.text, FileKind::Library, Origin::Library);
        let mut diagnostics = Diagnostics::default();
        tero_lexer::lex(map.get(id), &mut diagnostics);
        let reported: Vec<String> = diagnostics
            .iter()
            .map(|diagnostic| format!("{}: {}", file.path, diagnostic.message))
            .collect();
        assert!(reported.is_empty(), "{reported:#?}");
    }
}

#[test]
fn every_library_file_parses_without_a_diagnostic() {
    let mut map = SourceMap::from_project(&VirtualProject::new(), BuildMode::Program);
    let mut ids = tero_ast::NodeIdGen::default();
    for file in FILES {
        let id = map.add(file.path, file.text, FileKind::Library, Origin::Library);
        let source = map.get(id);
        let mut diagnostics = Diagnostics::default();
        let tokens = tero_lexer::lex(source, &mut diagnostics);
        tero_parser::parse(source, &tokens, &mut ids, &mut diagnostics);
        let reported: Vec<String> = diagnostics
            .iter()
            .map(|diagnostic| {
                let (line, column) = source.line_col(diagnostic.span.start);
                format!("{}:{line}:{column}: {}", file.path, diagnostic.message)
            })
            .collect();
        assert!(reported.is_empty(), "{reported:#?}");
    }
}

#[test]
fn library_paths_are_unique_and_inside_their_module() {
    let paths: BTreeSet<&str> = FILES.iter().map(|file| file.path).collect();
    assert_eq!(paths.len(), FILES.len());
    for file in FILES {
        assert!(
            file.path.starts_with(file.module.path()),
            "{} is not in {}",
            file.path,
            file.module.path()
        );
    }
}

#[test]
fn no_function_is_declared_twice() {
    for module in [StdModule::Prelude, StdModule::Host, StdModule::Test] {
        let names: Vec<String> = library_functions(module)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        let unique: BTreeSet<&String> = names.iter().collect();
        assert_eq!(unique.len(), names.len(), "{module:?}");
    }
}

#[test]
fn library_text_has_no_comments() {
    for file in FILES {
        assert!(!file.text.contains("//"), "{}", file.path);
    }
}
