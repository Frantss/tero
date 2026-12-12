use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "usage:\n  tero build --target js <path> [-o <output.js>]\n  tero run <path>\n  tero check <path>\n<path> is a .tero file or an entry module directory";

enum Request {
    Build {
        input: PathBuf,
        output: Option<PathBuf>,
    },
    Run {
        input: PathBuf,
    },
    Check {
        input: PathBuf,
    },
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let request = match parse_request(&arguments) {
        Ok(request) => request,
        Err(message) => {
            eprintln!("{message}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match execute(request) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn parse_request(arguments: &[String]) -> Result<Request, String> {
    match arguments.split_first() {
        Some((command, rest)) if command == "build" => parse_build(rest),
        Some((command, [input])) if command == "run" => Ok(Request::Run {
            input: PathBuf::from(input),
        }),
        Some((command, [input])) if command == "check" => Ok(Request::Check {
            input: PathBuf::from(input),
        }),
        Some((command, _)) if command == "run" || command == "check" => {
            Err(format!("`{command}` takes exactly one path"))
        }
        Some((command, _)) => Err(format!("unknown command `{command}`")),
        None => Err("missing command".to_string()),
    }
}

fn parse_build(arguments: &[String]) -> Result<Request, String> {
    let mut target = None;
    let mut output = None;
    let mut input = None;
    let mut remaining = arguments.iter();
    while let Some(argument) = remaining.next() {
        match argument.as_str() {
            "--target" => target = remaining.next().cloned(),
            "-o" => {
                let path = remaining.next().ok_or("`-o` needs a file")?;
                output = Some(PathBuf::from(path));
            }
            _ if input.is_none() => input = Some(PathBuf::from(argument)),
            _ => return Err(format!("unexpected argument `{argument}`")),
        }
    }
    if target.as_deref() != Some("js") {
        return Err("`build` needs `--target js`".to_string());
    }
    let input = input.ok_or("`build` needs a path")?;
    Ok(Request::Build { input, output })
}

fn execute(request: Request) -> Result<ExitCode, String> {
    match request {
        Request::Build { input, output } => {
            let javascript = compile(&input)?;
            match output {
                Some(path) => fs::write(&path, javascript)
                    .map_err(|error| format!("{}: {error}", path.display()))?,
                None => print!("{javascript}"),
            }
            Ok(ExitCode::SUCCESS)
        }
        Request::Check { input } => {
            compile(&input)?;
            Ok(ExitCode::SUCCESS)
        }
        Request::Run { input } => {
            let javascript = compile(&input)?;
            run_javascript(&javascript)
        }
    }
}

fn compile(input: &Path) -> Result<String, String> {
    let path = input.to_path_buf();
    std::thread::Builder::new()
        .name("tero-compiler".to_string())
        .stack_size(64 * 1024 * 1024)
        .spawn(move || tero::compile_path(&path))
        .map_err(|error| format!("cannot start the compiler: {error}"))?
        .join()
        .map_err(|_| "the compiler panicked".to_string())?
}

fn run_javascript(javascript: &str) -> Result<ExitCode, String> {
    let path = std::env::temp_dir().join(format!("tero-{}.js", std::process::id()));
    fs::write(&path, javascript).map_err(|error| format!("{}: {error}", path.display()))?;
    let status = javascript_engines()
        .into_iter()
        .find_map(|engine| Command::new(engine).arg(&path).status().ok());
    let _ = fs::remove_file(&path);
    let status = status.ok_or("cannot run the program: install bun or node")?;
    let code = status.code().unwrap_or(1);
    Ok(ExitCode::from(u8::try_from(code).unwrap_or(1)))
}

fn javascript_engines() -> Vec<String> {
    match std::env::var("TERO_JS") {
        Ok(engine) => vec![engine],
        Err(_) => vec!["bun".to_string(), "node".to_string()],
    }
}
