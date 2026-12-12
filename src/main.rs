use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str =
    "usage:\n  tero build --target js <file.tero> [-o <output.js>]\n  tero run <file.tero>";

enum Request {
    Build {
        input: PathBuf,
        output: Option<PathBuf>,
    },
    Run {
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
        Some((command, rest)) if command == "run" => match rest {
            [input] => Ok(Request::Run {
                input: PathBuf::from(input),
            }),
            _ => Err("`run` takes exactly one file".to_string()),
        },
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
    let input = input.ok_or("`build` needs a file")?;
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
        Request::Run { input } => {
            let javascript = compile(&input)?;
            run_with_bun(&javascript)
        }
    }
}

fn compile(input: &Path) -> Result<String, String> {
    let file = input.display().to_string();
    let source = fs::read_to_string(input).map_err(|error| format!("{file}: {error}"))?;
    tero::compile_to_js(&source, &file)
        .map_err(|diagnostics| tero::diagnostic::render_all(&diagnostics, &file, &source))
}

fn run_with_bun(javascript: &str) -> Result<ExitCode, String> {
    let path = std::env::temp_dir().join(format!("tero-{}.js", std::process::id()));
    fs::write(&path, javascript).map_err(|error| format!("{}: {error}", path.display()))?;
    let status = Command::new("bun").arg(&path).status();
    let _ = fs::remove_file(&path);
    let status = status.map_err(|error| format!("cannot run bun: {error}"))?;
    let code = status.code().unwrap_or(1);
    Ok(ExitCode::from(u8::try_from(code).unwrap_or(1)))
}
