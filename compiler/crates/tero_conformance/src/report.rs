use std::collections::BTreeMap;
use std::fmt::Write;

use crate::harvest::{ChapterHarvest, Example, Expectation};
use crate::run::{CompileFn, Outcome, Suite};

#[derive(Clone, Debug, Default)]
pub struct ChapterReport {
    pub chapter: String,
    pub valid: usize,
    pub invalid: usize,
    pub unmarked: usize,
    pub passed: usize,
    pub failed: usize,
    pub excluded: usize,
}

#[derive(Clone, Debug, Default)]
pub struct TrackReport {
    pub track: String,
    pub examples: usize,
    pub passed: usize,
    pub failed: usize,
    pub excluded: usize,
}

impl Suite {
    pub fn report(&self) -> (Vec<ChapterReport>, Vec<(String, Outcome)>) {
        self.report_using(|chapter, example| self.run(chapter, example))
    }

    pub fn report_with(&self, compiler: CompileFn) -> (Vec<ChapterReport>, Vec<(String, Outcome)>) {
        self.report_using(|chapter, example| self.run_with(chapter, example, compiler))
    }

    fn report_using(
        &self,
        run: impl Fn(&ChapterHarvest, &Example) -> Outcome,
    ) -> (Vec<ChapterReport>, Vec<(String, Outcome)>) {
        let mut reports = Vec::new();
        let mut outcomes = Vec::new();
        for chapter in &self.chapters {
            let mut report = ChapterReport {
                chapter: chapter.chapter.clone(),
                ..ChapterReport::default()
            };
            for example in &chapter.examples {
                match example.expectation {
                    Expectation::Valid => report.valid += 1,
                    Expectation::Invalid(_) | Expectation::InvalidUnknownRule(_) => {
                        report.invalid += 1
                    }
                    Expectation::Unmarked => report.unmarked += 1,
                }
                let outcome = run(chapter, example);
                match outcome {
                    Outcome::Pass => report.passed += 1,
                    Outcome::Fail(_) => report.failed += 1,
                    Outcome::Excluded(_) => report.excluded += 1,
                    Outcome::Unmarked => {}
                }
                outcomes.push((example.key.clone(), outcome));
            }
            reports.push(report);
        }
        (reports, outcomes)
    }

    pub fn track_report(&self, outcomes: &[(String, Outcome)]) -> Vec<TrackReport> {
        let mut tracks: BTreeMap<String, TrackReport> = BTreeMap::new();
        for (_, example) in self.examples() {
            if example.expectation == Expectation::Unmarked {
                continue;
            }
            let track = self.owner_of(&example.expectation);
            let report = tracks.entry(track.clone()).or_insert_with(|| TrackReport {
                track,
                ..TrackReport::default()
            });
            report.examples += 1;
            match outcomes.iter().find(|(key, _)| *key == example.key) {
                Some((_, Outcome::Pass)) => report.passed += 1,
                Some((_, Outcome::Excluded(_))) => report.excluded += 1,
                _ => report.failed += 1,
            }
        }
        let mut list: Vec<TrackReport> = tracks.into_values().collect();
        list.sort_by_key(|report| track_order(&report.track));
        list
    }
}

fn track_order(track: &str) -> (u8, u32) {
    match track
        .strip_prefix('T')
        .and_then(|number| number.parse().ok())
    {
        Some(number) => (0, number),
        None if track == "valid" => (1, 0),
        None => (2, 0),
    }
}

pub fn render_report(reports: &[ChapterReport]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "| Chapter | Valid | Invalid | Unmarked | Pass | Fail | Excluded |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|---|");
    let mut total = ChapterReport::default();
    for report in reports {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} |",
            report.chapter,
            report.valid,
            report.invalid,
            report.unmarked,
            report.passed,
            report.failed,
            report.excluded
        );
        total.valid += report.valid;
        total.invalid += report.invalid;
        total.unmarked += report.unmarked;
        total.passed += report.passed;
        total.failed += report.failed;
        total.excluded += report.excluded;
    }
    let _ = writeln!(
        out,
        "| total | {} | {} | {} | {} | {} | {} |",
        total.valid, total.invalid, total.unmarked, total.passed, total.failed, total.excluded
    );
    out
}

pub fn render_tracks(reports: &[TrackReport]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "| Owner of the rule | Examples | Pass | Fail | Excluded |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|");
    for report in reports {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} |",
            report.track, report.examples, report.passed, report.failed, report.excluded
        );
    }
    out
}
