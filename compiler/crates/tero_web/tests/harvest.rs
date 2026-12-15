mod support;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{OnceLock, mpsc};
use std::time::Duration;

use support::*;
use tero_base::VirtualProject;
use tero_web::{CompileOutput, compile_project};

fn harvest_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../harvest")
}

fn names_in(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .map(|entry| entry.expect("entry").path())
        .filter(|path| {
            path.file_name().is_some_and(|name| name != "slow")
                && (path.is_dir()
                    || path
                        .extension()
                        .is_some_and(|extension| extension == "tero"))
        })
        .map(|path| path.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn leaves() -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(harvest_root()) else {
        return Vec::new();
    };
    let mut leaves: Vec<String> = entries
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.is_dir())
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    leaves.sort();
    leaves
}

fn ids(slow: bool) -> Vec<String> {
    let mut ids = Vec::new();
    for leaf in leaves() {
        let folder = harvest_root().join(&leaf);
        if slow {
            for name in names_in(&folder.join("slow")) {
                ids.push(format!("{leaf}/slow/{name}"));
            }
        } else {
            for name in names_in(&folder) {
                ids.push(format!("{leaf}/{name}"));
            }
        }
    }
    ids
}

fn selected_ids(mut ids: Vec<String>, selection: Option<&str>) -> Vec<String> {
    if let Some(list) = selection {
        let wanted: Vec<&str> = list.split(',').map(str::trim).collect();
        ids.retain(|id| wanted.contains(&id.as_str()));
    }
    ids
}

fn wanted(slow: bool) -> Vec<String> {
    selected_ids(ids(slow), std::env::var("TERO_HARVEST").ok().as_deref())
}

fn is_project(id: &str) -> bool {
    harvest_root().join(id).is_dir()
}

fn source_of(id: &str) -> PathBuf {
    if is_project(id) {
        harvest_root().join(id).join("app/main.tero")
    } else {
        harvest_root().join(format!("{id}.tero"))
    }
}

fn expectation(id: &str, extension: &str) -> String {
    let path = if is_project(id) {
        harvest_root()
            .join(id)
            .join(format!("expected.{extension}"))
    } else {
        harvest_root().join(format!("{id}.{extension}"))
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) if extension == "end" => "exit 0\n".to_string(),
        Err(_) => panic!("{id} lacks {extension}"),
    }
}

fn read_tree(root: &Path, folder: &Path, project: &mut VirtualProject) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .expect("folder")
        .map(|entry| entry.expect("entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            read_tree(root, &path, project);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "tero")
        {
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            project.insert(&relative, &std::fs::read_to_string(&path).expect("source"));
        }
    }
}

fn project_of(id: &str) -> VirtualProject {
    if is_project(id) {
        let root = harvest_root().join(id);
        let mut project = VirtualProject::new();
        read_tree(&root, &root, &mut project);
        return project;
    }
    let mut project = program("hello");
    let text = std::fs::read_to_string(source_of(id)).expect("source");
    project.insert("app/main.tero", &text);
    project
}

fn shipped_runtime() -> PathBuf {
    static BUILT: OnceLock<()> = OnceLock::new();
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("runtime-target-web");
    BUILT.get_or_init(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
        let status = Command::new(cargo)
            .args([
                "build",
                "-q",
                "-p",
                "tero_rt",
                "--profile",
                "web",
                "--target",
                "wasm32-unknown-unknown",
            ])
            .arg("--target-dir")
            .arg(&target)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .status()
            .expect("cargo runs");
        assert!(status.success(), "tero_rt builds for wasm32");
    });
    target.join("wasm32-unknown-unknown/web/tero_rt.wasm")
}

struct Job {
    id: String,
    module: PathBuf,
}

fn run_batch(ids: &[String], seconds: u32) -> Vec<String> {
    if ids.is_empty() {
        return Vec::new();
    }
    let folder =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("harvest-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("folder");
    let mut problems = Vec::new();
    let mut jobs = Vec::new();
    for (index, id) in ids.iter().enumerate() {
        let module = match compile_project(&project_of(id)) {
            CompileOutput::Module(bytes) => bytes,
            CompileOutput::Diagnostics(json) => {
                problems.push(format!("{id}: does not compile: {json}"));
                continue;
            }
        };
        let path = folder.join(format!("{index}.wasm"));
        std::fs::write(&path, module).expect("module");
        jobs.push(Job {
            id: id.clone(),
            module: path,
        });
    }
    let javascript = javascript_runtimes()[0];
    let runner = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/test/run-batch.ts");
    let finished = |job: &Job| Path::new(&format!("{}.end", job.module.display())).exists();
    loop {
        let remaining: Vec<&Job> = jobs.iter().filter(|job| !finished(job)).collect();
        if remaining.is_empty() {
            break;
        }
        let list = remaining
            .iter()
            .map(|job| {
                format!(
                    r#"{{"id":"{}","module":"{}"}}"#,
                    job.id,
                    job.module.display()
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let list_path = folder.join("jobs.json");
        std::fs::write(&list_path, format!("[{list}]")).expect("jobs");
        let mut host = Command::new(javascript)
            .arg(&runner)
            .arg(shipped_runtime())
            .arg(&list_path)
            .arg(seconds.to_string())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the host runs");
        let lines = BufReader::new(host.stdout.take().expect("the host output"));
        let (progress, heard) = mpsc::channel();
        std::thread::spawn(move || {
            for _ in lines.lines().map_while(Result::ok) {
                if progress.send(()).is_err() {
                    break;
                }
            }
        });
        let stall = Duration::from_secs(u64::from(seconds) + 15);
        let exited = loop {
            match heard.recv_timeout(stall) {
                Ok(()) => continue,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    host.kill().expect("the stalled host is stopped");
                    host.wait().expect("the host ends");
                    break None;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    break Some(host.wait().expect("the host ends"));
                }
            }
        };
        if let Some(job) = jobs.iter().find(|job| !finished(job)) {
            let reason = match exited {
                None => "hung",
                Some(status) if !status.success() => "host crashed",
                Some(_) => continue,
            };
            std::fs::write(
                format!("{}.end", job.module.display()),
                format!("{reason}\n"),
            )
            .expect("end");
        }
    }
    for job in &jobs {
        let read = |extension: &str| {
            std::fs::read_to_string(format!("{}.{extension}", job.module.display()))
                .unwrap_or_default()
        };
        let (stdout, end) = (read("stdout"), read("end"));
        let (want_stdout, want_end) = (expectation(&job.id, "stdout"), expectation(&job.id, "end"));
        if stdout != want_stdout || end != want_end {
            problems.push(format!(
                "{}: expected {:?} then {:?}, got {:?} then {:?}",
                job.id,
                want_stdout.trim_end(),
                want_end.trim_end(),
                stdout.trim_end(),
                end.trim_end()
            ));
        }
    }
    problems
}

#[test]
fn a_harvest_selection_keeps_only_the_named_programs() {
    let all = vec![
        "time/a".to_string(),
        "time/b".to_string(),
        "matching/c".to_string(),
    ];
    assert_eq!(selected_ids(all.clone(), None), all);
    assert_eq!(
        selected_ids(all, Some("matching/c, time/a,nothing")),
        ["time/a", "matching/c"]
    );
}

#[test]
fn every_harvested_program_states_its_output_and_how_it_ends() {
    for slow in [false, true] {
        for id in ids(slow) {
            let stdout = expectation(&id, "stdout");
            let end = expectation(&id, "end");
            assert!(
                stdout.is_empty() || stdout.ends_with('\n'),
                "{id}: stdout ends in a newline"
            );
            assert!(
                end.ends_with('\n')
                    && end.lines().count() == 1
                    && ["exit ", "defect ", "undecided "]
                        .iter()
                        .any(|start| end.starts_with(start)),
                "{id}: end is one line: exit N, defect RULE PLACE or undecided RULE PLACE"
            );
            let source = std::fs::read_to_string(source_of(&id)).expect("source");
            assert!(
                source.matches("fn main() -> ExitCode").count() == 1,
                "{id} must have exactly one main"
            );
        }
    }
}

#[test]
fn harvested_programs_print_and_end_as_expected() {
    let problems = run_batch(&wanted(false), 20);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
#[ignore = "slow"]
fn harvested_slow_programs_print_and_end_as_expected() {
    let problems = run_batch(&wanted(true), 600);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
