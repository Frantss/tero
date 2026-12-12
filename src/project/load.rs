use std::path::Path;

use crate::diagnostic::Diagnostic;
use crate::project::SourceSet;

pub fn load_path(entry: &Path) -> Result<SourceSet, Vec<Diagnostic>> {
    let _ = entry;
    todo!("load a standalone file or an entry module directory with every module it imports")
}

pub fn load_standalone(source: &str, file_name: &str) -> Result<SourceSet, Vec<Diagnostic>> {
    let _ = (source, file_name);
    todo!("load one in-memory file as a standalone program")
}
