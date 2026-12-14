use std::process::ExitCode;

use tero_conformance::{
    Outcome, Suite, conformance_root, reference_root, render_depth, render_report, render_tracks,
};

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let suite = match Suite::load(&reference_root(), &conformance_root()) {
        Ok(suite) => suite,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(at) = arguments.iter().position(|argument| argument == "--show") {
        return match arguments.get(at + 1) {
            Some(key) => show(&suite, key),
            None => {
                eprintln!("--show needs an example key, such as 06-types#24");
                ExitCode::FAILURE
            }
        };
    }
    if let Some(at) = arguments
        .iter()
        .position(|argument| argument == "--diagnose")
    {
        return match arguments.get(at + 1) {
            Some(key) => diagnose(&suite, key),
            None => {
                eprintln!("--diagnose needs an example key, such as 06-types#24");
                ExitCode::FAILURE
            }
        };
    }
    let show_details = arguments.iter().any(|argument| argument == "--failures");
    let (reports, outcomes) = suite.report();
    print!("{}", render_report(&reports));
    println!();
    print!("{}", render_tracks(&suite.track_report(&outcomes)));
    let (by_chapter, by_track) = suite.depth_report(&outcomes);
    println!();
    println!("Every declaration a root: chapters");
    print!("{}", render_depth("Chapter", &by_chapter, "rooted total"));
    println!();
    println!("Every declaration a root: owning track of the chapter's rules");
    print!("{}", render_depth("Track", &by_track, "rooted total"));
    if show_details {
        for (key, outcome) in outcomes {
            match outcome {
                Outcome::Fail(reason) => println!("FAIL {key}: {reason}"),
                Outcome::Excluded(reason) => println!("EXCLUDED {key}: {reason}"),
                Outcome::Pass | Outcome::Unmarked => {}
            }
        }
    }
    ExitCode::SUCCESS
}

fn show(suite: &Suite, key: &str) -> ExitCode {
    let Some((chapter, example)) = suite.examples().find(|(_, example)| example.key == key) else {
        eprintln!("no example {key}");
        return ExitCode::FAILURE;
    };
    println!("{key} {} {:?}", example.hash, example.expectation);
    match suite.place(chapter, example) {
        Ok(placed) => {
            println!("mode {:?}", placed.mode);
            for (path, text) in &placed.project.files {
                println!("=== {path}");
                print!("{text}");
            }
            for region in &placed.regions {
                println!(
                    "--- example at {}:{}..{}",
                    region.path, region.start, region.end
                );
            }
            ExitCode::SUCCESS
        }
        Err(reason) => {
            println!("{reason}");
            ExitCode::FAILURE
        }
    }
}

fn diagnose(suite: &Suite, key: &str) -> ExitCode {
    let Some((chapter, example)) = suite.examples().find(|(_, example)| example.key == key) else {
        eprintln!("no example {key}");
        return ExitCode::FAILURE;
    };
    let placed = match suite.place(chapter, example) {
        Ok(placed) => placed,
        Err(reason) => {
            println!("{reason}");
            return ExitCode::FAILURE;
        }
    };
    let compilation =
        tero_driver::compile(&placed.project, placed.mode, tero_driver::Stop::AfterCheck);
    println!(
        "{key} {:?} completed {:?}",
        example.expectation, compilation.completed
    );
    for diagnostic in &compilation.diagnostics {
        println!("{}", diagnostic.render(&compilation.sources));
    }
    ExitCode::SUCCESS
}
