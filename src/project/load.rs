use std::fs;
use std::path::{Path, PathBuf};

use crate::diagnostic::Diagnostic;
use crate::project::{
    EntryModule, LIBRARY, ModuleOrigin, ModulePath, ProjectFile, SourceModule, SourceSet,
};
use crate::source::SourceMap;
use crate::span::Span;

#[derive(Debug)]
pub struct LoadFailure {
    pub sources: SourceMap,
    pub diagnostics: Vec<Diagnostic>,
}

impl From<Vec<Diagnostic>> for LoadFailure {
    fn from(diagnostics: Vec<Diagnostic>) -> Self {
        Self {
            sources: SourceMap::default(),
            diagnostics,
        }
    }
}

pub fn load_path(entry: &Path) -> Result<SourceSet, LoadFailure> {
    match fs::metadata(entry) {
        Ok(metadata) if metadata.is_dir() => load_project(entry),
        Ok(_) => load_file(entry),
        Err(error) => Err(vec![read_error(entry, &error)].into()),
    }
}

pub fn load_standalone(source: &str, file_name: &str) -> Result<SourceSet, LoadFailure> {
    Ok(standalone_source(source.to_string(), file_name.to_string()))
}

fn load_file(path: &Path) -> Result<SourceSet, LoadFailure> {
    let text = fs::read_to_string(path)
        .map_err(|error| LoadFailure::from(vec![read_error(path, &error)]))?;
    Ok(standalone_source(text, path.display().to_string()))
}

fn standalone_source(text: String, path: String) -> SourceSet {
    let mut sources = SourceMap::default();
    let file = sources.add(path, text);
    let mut modules = vec![SourceModule {
        path: ModulePath(String::new()),
        origin: ModuleOrigin::Standalone,
        module_file: None,
        files: vec![file],
    }];
    add_library(&mut sources, &mut modules);
    SourceSet {
        sources,
        project: None,
        modules,
        entry: EntryModule::Standalone,
    }
}

fn load_project(entry: &Path) -> Result<SourceSet, LoadFailure> {
    let root = find_project_root(entry)?;
    let project_path = root.join("project.tero");
    let project_text = fs::read_to_string(&project_path)
        .map_err(|error| LoadFailure::from(vec![read_error(&project_path, &error)]))?;

    let mut sources = SourceMap::default();
    let project_file = sources.add(project_path.display().to_string(), project_text);
    let mut diagnostics = Vec::new();
    check_project_root(&root, &mut sources, &mut diagnostics);
    let directories = discover_modules(&root, &mut diagnostics);
    let entry_module = match directories
        .iter()
        .find(|(_, directory)| is_same_directory(directory, entry))
    {
        Some((path, _)) => path.clone(),
        None => {
            diagnostics.push(Diagnostic::without_location(format!(
                "`{}` is not a module: it has no mod.tero",
                entry.display()
            )));
            return Err(LoadFailure {
                sources,
                diagnostics,
            });
        }
    };
    if !diagnostics.is_empty() {
        return Err(LoadFailure {
            sources,
            diagnostics,
        });
    }

    let mut modules = Vec::new();
    let mut read_failures = Vec::new();
    for (path, directory) in &directories {
        let module_path = directory.join("mod.tero");
        let module_text = match fs::read_to_string(&module_path) {
            Ok(text) => text,
            Err(error) => {
                read_failures.push(read_error(&module_path, &error));
                continue;
            }
        };
        let module_file = sources.add(module_path.display().to_string(), module_text);
        let mut files = vec![module_file];
        for file in code_files(directory) {
            match fs::read_to_string(&file) {
                Ok(text) => files.push(sources.add(file.display().to_string(), text)),
                Err(error) => read_failures.push(read_error(&file, &error)),
            }
        }
        modules.push(SourceModule {
            path: path.clone(),
            origin: ModuleOrigin::Project,
            module_file: Some(module_file),
            files,
        });
    }
    if !read_failures.is_empty() {
        return Err(LoadFailure {
            sources,
            diagnostics: read_failures,
        });
    }
    add_library(&mut sources, &mut modules);
    Ok(SourceSet {
        sources,
        project: Some(ProjectFile {
            root,
            file: project_file,
        }),
        modules,
        entry: EntryModule::Project(entry_module),
    })
}

fn add_library(sources: &mut SourceMap, modules: &mut Vec<SourceModule>) {
    let mut current: Option<usize> = None;
    for (path, text) in LIBRARY {
        let (directory, name) = path.rsplit_once('/').unwrap();
        let file = sources.add(format!("<library>/{path}"), *text);
        let module_file = if name == "mod.tero" { Some(file) } else { None };
        match current {
            Some(index) if modules[index].path.0 == directory => {
                if module_file.is_some() {
                    modules[index].module_file = module_file;
                }
                modules[index].files.push(file);
            }
            _ => {
                let origin = if directory.starts_with("host/") {
                    ModuleOrigin::Host
                } else {
                    ModuleOrigin::Std
                };
                modules.push(SourceModule {
                    path: ModulePath(directory.to_string()),
                    origin,
                    module_file,
                    files: vec![file],
                });
                current = Some(modules.len() - 1);
            }
        }
    }
}

fn find_project_root(entry: &Path) -> Result<PathBuf, LoadFailure> {
    let mut candidate = entry;
    loop {
        if candidate.join("project.tero").is_file() {
            return Ok(if candidate.as_os_str().is_empty() {
                PathBuf::from(".")
            } else {
                candidate.to_path_buf()
            });
        }
        match candidate.parent() {
            Some(parent) => candidate = parent,
            None => {
                return Err(LoadFailure::from(vec![Diagnostic::without_location(
                    format!(
                        "cannot find project.tero in {} or any parent directory",
                        entry.display()
                    ),
                )]));
            }
        }
    }
}

fn discover_modules(root: &Path, diagnostics: &mut Vec<Diagnostic>) -> Vec<(ModulePath, PathBuf)> {
    let mut found = Vec::new();
    for directory in child_directories(root, diagnostics) {
        visit_directory(root, &directory, &mut found, diagnostics);
    }
    found.sort_by(|left, right| left.0.cmp(&right.0));
    found
}

fn visit_directory(
    root: &Path,
    directory: &Path,
    found: &mut Vec<(ModulePath, PathBuf)>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let files = tero_files(directory);
    if !files.is_empty() {
        let relative = directory.strip_prefix(root).unwrap_or(directory);
        let segments: Vec<String> = relative
            .components()
            .filter_map(|component| component.as_os_str().to_str().map(str::to_string))
            .collect();
        for segment in &segments {
            if !is_snake_case(segment) {
                diagnostics.push(Diagnostic::without_location(format!(
                    "module directory `{segment}` must be snake_case"
                )));
            }
        }
        let module_path = module_path_text(&segments);
        if files
            .iter()
            .any(|file| file.file_name().is_some_and(|name| name == "mod.tero"))
        {
            found.push((ModulePath(module_path), directory.to_path_buf()));
        } else {
            diagnostics.push(Diagnostic::without_location(format!(
                "directory `{module_path}` holds .tero files but no mod.tero"
            )));
        }
    }
    for child in child_directories(directory, diagnostics) {
        visit_directory(root, &child, found, diagnostics);
    }
}

fn check_project_root(root: &Path, sources: &mut SourceMap, diagnostics: &mut Vec<Diagnostic>) {
    for file in tero_files(root)
        .into_iter()
        .filter(|file| file.file_name().is_some_and(|name| name != "project.tero"))
    {
        match fs::read_to_string(&file) {
            Ok(text) => {
                let length = text.len();
                let id = sources.add(file.display().to_string(), text);
                diagnostics.push(Diagnostic::new(
                    "the project root holds only project.tero; put code in a module directory",
                    Span::new(id, 0, length),
                ));
            }
            Err(error) => diagnostics.push(read_error(&file, &error)),
        }
    }
}

fn child_directories(directory: &Path, diagnostics: &mut Vec<Diagnostic>) -> Vec<PathBuf> {
    let mut directories = Vec::new();
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) => {
            diagnostics.push(read_error(directory, &error));
            return directories;
        }
    };
    for entry in entries.flatten() {
        if is_hidden(&entry) {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            directories.push(path);
        }
    }
    directories.sort();
    directories
}

fn tero_files(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| !is_hidden(entry))
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && is_tero(path))
        .collect();
    files.sort();
    files
}

fn code_files(directory: &Path) -> Vec<PathBuf> {
    tero_files(directory)
        .into_iter()
        .filter(|file| file.file_name().is_some_and(|name| name != "mod.tero"))
        .collect()
}

fn is_hidden(entry: &fs::DirEntry) -> bool {
    entry.file_name().to_string_lossy().starts_with('.')
}

fn is_tero(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == "tero")
}

fn is_same_directory(left: &Path, right: &Path) -> bool {
    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => left == right,
    }
}

fn is_snake_case(name: &str) -> bool {
    let mut characters = name.chars();
    match characters.next() {
        Some(first) if first.is_ascii_lowercase() => {}
        _ => return false,
    }
    let mut previous_underscore = false;
    for character in characters {
        if character == '_' {
            if previous_underscore {
                return false;
            }
            previous_underscore = true;
        } else if character.is_ascii_lowercase() || character.is_ascii_digit() {
            previous_underscore = false;
        } else {
            return false;
        }
    }
    !previous_underscore
}

fn module_path_text(segments: &[String]) -> String {
    format!("/{}", segments.join("/"))
}

fn read_error(path: &Path, error: &std::io::Error) -> Diagnostic {
    Diagnostic::without_location(format!("cannot read {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;
    use crate::source::FileId;

    static NEXT_DIRECTORY: AtomicU32 = AtomicU32::new(0);

    struct TemporaryDirectory {
        path: PathBuf,
    }

    impl TemporaryDirectory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "tero-load-{}-{}",
                std::process::id(),
                NEXT_DIRECTORY.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            TemporaryDirectory { path }
        }

        fn write(&self, relative: &str, text: &str) -> PathBuf {
            let path = self.path.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for TemporaryDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn message_text(diagnostics: &[Diagnostic]) -> String {
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.clone())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn project_errors(directory: &TemporaryDirectory, entry: &str) -> String {
        match load_path(&directory.path.join(entry)) {
            Ok(_) => panic!("expected diagnostics"),
            Err(failure) => message_text(&failure.diagnostics),
        }
    }

    #[test]
    fn loads_a_standalone_file() {
        let directory = TemporaryDirectory::new();
        let file = directory.write("main.tero", "fn main() -> Unit {}");
        let sources = load_path(&file).unwrap();
        assert_eq!(sources.entry, EntryModule::Standalone);
        assert!(sources.project.is_none());
        assert_eq!(sources.modules[0].path, ModulePath(String::new()));
        assert_eq!(sources.modules[0].origin, ModuleOrigin::Standalone);
        assert_eq!(sources.modules[0].module_file, None);
        assert_eq!(sources.modules[0].files, vec![FileId(0)]);
        assert_eq!(
            sources.sources.file(FileId(0)).path,
            file.display().to_string()
        );
        assert_eq!(sources.sources.file(FileId(0)).text, "fn main() -> Unit {}");
    }

    #[test]
    fn loads_a_standalone_source_from_memory() {
        let sources = load_standalone("fn main() -> Unit {}", "example.tero").unwrap();
        assert_eq!(sources.entry, EntryModule::Standalone);
        assert_eq!(sources.sources.file(FileId(0)).path, "example.tero");
        assert_eq!(sources.sources.file(FileId(0)).text, "fn main() -> Unit {}");
        assert_eq!(sources.modules[0].files, vec![FileId(0)]);
    }

    #[test]
    fn adds_every_library_module_after_the_program() {
        let sources = load_standalone("fn main() -> Unit {}", "example.tero").unwrap();
        let core = sources
            .modules
            .iter()
            .find(|module| module.path.0 == "std/core")
            .unwrap();
        assert_eq!(core.origin, ModuleOrigin::Std);
        assert_eq!(
            sources.sources.file(core.module_file.unwrap()).path,
            "<library>/std/core/mod.tero"
        );
        let files: Vec<&str> = core
            .files
            .iter()
            .map(|file| sources.sources.file(*file).path.as_str())
            .collect();
        assert_eq!(files[0], "<library>/std/core/mod.tero");
        assert_eq!(files[1], "<library>/std/core/types.tero");
        let host = sources
            .modules
            .iter()
            .find(|module| module.path.0 == "host/http")
            .unwrap();
        assert_eq!(host.origin, ModuleOrigin::Host);
        assert_eq!(
            sources.sources.file(FileId(1)).path,
            "<library>/std/core/mod.tero"
        );
    }

    #[test]
    fn discovers_project_modules_in_source_order() {
        let directory = TemporaryDirectory::new();
        directory.write("project.tero", "layers [domain];");
        directory.write("app/mod.tero", "layer domain;");
        directory.write("app/zeta.tero", "");
        directory.write("app/alpha.tero", "");
        directory.write("app/db/mod.tero", "layer domain;");
        directory.write("app/db/invoices.tero", "");
        directory.write(".hidden/ignored.tero", "");
        let sources = load_path(&directory.path.join("app")).unwrap();
        assert_eq!(
            sources.entry,
            EntryModule::Project(ModulePath("/app".to_string()))
        );
        assert_eq!(sources.project.as_ref().unwrap().file, FileId(0));
        assert_eq!(
            std::path::Path::new(&sources.project.as_ref().unwrap().root.display().to_string()),
            std::path::Path::new(&directory.path.display().to_string())
        );
        let paths: Vec<String> = sources
            .sources
            .files
            .iter()
            .map(
                |file| match std::path::Path::new(&file.path).strip_prefix(&directory.path) {
                    Ok(relative) => relative.display().to_string(),
                    Err(_) => file.path.clone(),
                },
            )
            .collect();
        assert_eq!(
            &paths[..5],
            [
                "project.tero",
                "app/mod.tero",
                "app/alpha.tero",
                "app/zeta.tero",
                "app/db/mod.tero"
            ]
        );
        assert_eq!(paths.len(), 1 + 3 + 2 + LIBRARY.len());
        let app = sources
            .modules
            .iter()
            .find(|module| module.path.0 == "/app")
            .unwrap();
        assert_eq!(app.files.len(), 3);
        assert!(
            sources
                .sources
                .file(app.module_file.unwrap())
                .path
                .ends_with("app/mod.tero")
        );
        assert_eq!(
            sources
                .modules
                .iter()
                .map(|module| module.path.0.as_str())
                .collect::<Vec<_>>(),
            [
                "/app",
                "/app/db",
                "std/core",
                "std/task",
                "std/machine",
                "std/generator",
                "std/order",
                "std/time",
                "host/console",
                "host/clock",
                "host/fs",
                "host/http"
            ]
        );
    }

    #[test]
    fn reports_a_missing_project_file() {
        let directory = TemporaryDirectory::new();
        directory.write("app/main.tero", "");
        let errors = project_errors(&directory, "app");
        assert!(
            errors.contains("cannot find project.tero in")
                && errors.contains("or any parent directory"),
            "{errors}"
        );
    }

    #[test]
    fn reports_code_in_the_project_root() {
        let directory = TemporaryDirectory::new();
        directory.write("project.tero", "layers [domain];");
        directory.write("loose.tero", "");
        directory.write("app/mod.tero", "layer domain;");
        let errors = project_errors(&directory, "app");
        assert!(
            errors.contains(
                "the project root holds only project.tero; put code in a module directory"
            ),
            "{errors}"
        );
    }

    #[test]
    fn reports_a_directory_without_mod_tero() {
        let directory = TemporaryDirectory::new();
        directory.write("project.tero", "layers [domain];");
        directory.write("app/mod.tero", "layer domain;");
        directory.write("app/extra/values.tero", "");
        let errors = project_errors(&directory, "app");
        assert!(
            errors.contains("directory `/app/extra` holds .tero files but no mod.tero"),
            "{errors}"
        );
    }

    #[test]
    fn reports_an_entry_directory_that_is_not_a_module() {
        let directory = TemporaryDirectory::new();
        directory.write("project.tero", "layers [domain];");
        directory.write("app/mod.tero", "layer domain;");
        fs::create_dir_all(directory.path.join("empty")).unwrap();
        let errors = project_errors(&directory, "empty");
        assert!(
            errors.contains("is not a module: it has no mod.tero"),
            "{errors}"
        );
    }

    #[test]
    fn reports_module_directories_that_are_not_snake_case() {
        let directory = TemporaryDirectory::new();
        directory.write("project.tero", "layers [domain];");
        directory.write("Billing/mod.tero", "layer domain;");
        let errors = project_errors(&directory, "Billing");
        assert!(
            errors.contains("module directory `Billing` must be snake_case"),
            "{errors}"
        );
    }

    #[test]
    fn reports_an_unreadable_path() {
        let directory = TemporaryDirectory::new();
        let errors = project_errors(&directory, "missing.tero");
        assert!(errors.contains("cannot read"), "{errors}");
    }

    #[test]
    fn loads_a_project_from_a_bare_relative_directory_name() {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = LOCK.lock().unwrap();
        let directory = TemporaryDirectory::new();
        directory.write("project.tero", "layers [app];");
        directory.write("tools/mod.tero", "layer app;");
        let original = std::env::current_dir().unwrap();
        std::env::set_current_dir(&directory.path).unwrap();
        let loaded = load_path(Path::new("tools"));
        std::env::set_current_dir(original).unwrap();
        let sources = loaded.unwrap();
        assert_eq!(
            sources.entry,
            EntryModule::Project(ModulePath("/tools".to_string()))
        );
    }

    #[test]
    fn reports_code_in_the_project_root_at_its_file() {
        let directory = TemporaryDirectory::new();
        directory.write("project.tero", "layers [app];");
        directory.write("app/mod.tero", "layer app;");
        directory.write("stray.tero", "fn stray() -> Unit {}\n");
        let failure = load_path(&directory.path.join("app")).expect_err("a load failure");
        assert_eq!(failure.diagnostics.len(), 1);
        assert!(
            failure.diagnostics[0]
                .render(&failure.sources)
                .contains("stray.tero:1:1: error: the project root holds only project.tero"),
            "{}",
            failure.diagnostics[0].render(&failure.sources)
        );
    }
}
