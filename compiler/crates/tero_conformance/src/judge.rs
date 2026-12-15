use std::collections::BTreeSet;

use tero_base::{Code, Diagnostic, Origin};
use tero_driver::{Compilation, Phase};
use tero_rules::RuleId;

use crate::harvest::{ChapterHarvest, Example, Expectation};
use crate::metadata::Action;
use crate::place::Placed;
use crate::run::{CompileFn, Outcome, Suite};

impl Suite {
    pub fn run_with(
        &self,
        chapter: &ChapterHarvest,
        example: &Example,
        compiler: CompileFn,
    ) -> Outcome {
        for action in self.actions(&example.key) {
            match action {
                Action::Exclude { milestone, reason } => {
                    return Outcome::Excluded(format!("{milestone}: {reason}"));
                }
                Action::ReferenceError(reason) => {
                    return Outcome::Excluded(format!("Reference error: {reason}"));
                }
                _ => {}
            }
        }
        let expected = match &example.expectation {
            Expectation::Unmarked => return Outcome::Unmarked,
            Expectation::InvalidUnknownRule(id) => {
                return Outcome::Fail(format!("the example cites [{id}], which the index lacks"));
            }
            expected => expected.clone(),
        };
        let placed = match self.place(chapter, example) {
            Ok(placed) => placed,
            Err(reason) => return Outcome::Fail(reason),
        };
        let compilation = compiler(&placed.project, placed.mode);
        if let Err(reason) = example_was_compiled(&placed, &compilation) {
            return Outcome::Fail(reason);
        }
        if let Expectation::Invalid(rule) = expected
            && self.runtime_entry(&example.key).is_some()
        {
            return crate::runtime::check_defect(&compilation, rule);
        }
        self.judge(&expected, &placed, &compilation)
    }

    fn accepts(&self, expected: RuleId, diagnostic: &Diagnostic) -> bool {
        match diagnostic.code {
            Code::Rule(rule) => {
                rule == expected
                    || self
                        .equivalences
                        .iter()
                        .any(|class| class.contains(&expected) && class.contains(&rule))
            }
            _ => false,
        }
    }

    fn judge(&self, expected: &Expectation, placed: &Placed, compilation: &Compilation) -> Outcome {
        let codes: BTreeSet<String> = compilation
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code.to_string())
            .collect();
        let summary = || codes.iter().cloned().collect::<Vec<_>>().join(", ");
        match expected {
            Expectation::Valid if !codes.is_empty() => {
                Outcome::Fail(format!("rejected with {}", summary()))
            }
            Expectation::Valid if compilation.completed < Phase::Checked => Outcome::Fail(format!(
                "harness: the compiler stopped after {:?} with no diagnostic, so the example was not checked",
                compilation.completed
            )),
            Expectation::Valid => Outcome::Pass,
            Expectation::Invalid(rule) => {
                if compilation.diagnostics.is_empty() {
                    return Outcome::Fail(format!("accepted, expected {rule}"));
                }
                let all_expected = compilation
                    .diagnostics
                    .iter()
                    .all(|diagnostic| self.accepts(*rule, diagnostic));
                if !all_expected {
                    return Outcome::Fail(format!("expected {rule}, got {}", summary()));
                }
                if compilation
                    .diagnostics
                    .iter()
                    .any(|diagnostic| attributed_to_example(placed, compilation, diagnostic))
                {
                    Outcome::Pass
                } else {
                    Outcome::Fail(format!("{rule} was reported outside the example"))
                }
            }
            Expectation::Unmarked | Expectation::InvalidUnknownRule(_) => unreachable!(),
        }
    }
}

fn example_was_compiled(placed: &Placed, compilation: &Compilation) -> Result<(), String> {
    for region in &placed.regions {
        let Some(file) = compilation.sources.find(&region.path) else {
            return Err(format!(
                "harness: the compiler never saw {}, so the example was not checked",
                region.path
            ));
        };
        if file.origin != Origin::User {
            return Err(format!(
                "harness: the compiler left out {}, so the example was not checked",
                region.path
            ));
        }
        let sent = &placed.project.files[&region.path][region.start..region.end];
        if file.text.get(region.start..region.end) != Some(sent) {
            return Err(format!(
                "harness: the compiler saw other text than the example in {}",
                region.path
            ));
        }
    }
    Ok(())
}

fn attributed_to_example(
    placed: &Placed,
    compilation: &Compilation,
    diagnostic: &Diagnostic,
) -> bool {
    let file = compilation.sources.get(diagnostic.span.file);
    let start = diagnostic.span.start as usize;
    let at_project_start = diagnostic.span.file.0 == 0 && start == 0;
    at_project_start
        || placed
            .regions
            .iter()
            .any(|region| region.path == file.path && (region.start..=region.end).contains(&start))
}
