use std::fs;
use std::path::Path;
use std::time::Instant;

use tero_base::VirtualProject;
use tero_web::{CompileOutput, compile_project};

fn add(project: &mut VirtualProject, base: &Path, folder: &Path) -> usize {
    let mut bytes = 0;
    let mut entries: Vec<_> = fs::read_dir(folder)
        .expect("folder")
        .map(|entry| entry.expect("entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            bytes += add(project, base, &path);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "tero")
        {
            let text = fs::read_to_string(&path).expect("source");
            bytes += text.len();
            let relative = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            project.insert(&relative, &text);
        }
    }
    bytes
}

fn main() {
    for argument in std::env::args().skip(1) {
        let folder = Path::new(&argument);
        let name = folder.file_name().unwrap().to_string_lossy();
        let mut project = VirtualProject::new();
        let source_bytes = add(&mut project, folder, folder);
        let mut times = Vec::new();
        let mut module_bytes = 0;
        for _ in 0..5 {
            let started = Instant::now();
            match compile_project(&project) {
                CompileOutput::Module(module) => module_bytes = module.len(),
                CompileOutput::Diagnostics(json) => panic!("{name} does not compile: {json}"),
            }
            times.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(|a, b| a.total_cmp(b));
        println!(
            "{name}\t{source_bytes}\t{:.2}\t{module_bytes}",
            times[times.len() / 2]
        );
    }
}
