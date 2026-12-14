use std::process::ExitCode;

use tero_conformance::{Outcome, Suite, conformance_root, reference_root, render_report};

fn main() -> ExitCode {
    let show_details = std::env::args().any(|argument| argument == "--failures");
    let suite = match Suite::load(&reference_root(), &conformance_root()) {
        Ok(suite) => suite,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let (reports, outcomes) = suite.report();
    print!("{}", render_report(&reports));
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
