use std::collections::BTreeMap;

use tero_base::{BuildMode, Code};
use tero_conformance::{Expectation, Outcome, Suite, conformance_root, reference_root};
use tero_driver::{Stop, compile};
use tero_wasm::EmitError;
use wasmparser::{Validator, WasmFeatures};

const CHAPTERS: &[&str] = &[
    "03-", "04-", "05-", "06-", "07-", "08-", "09-", "10-", "11-", "12-",
];

fn features() -> WasmFeatures {
    WasmFeatures::WASM2
        .difference(WasmFeatures::SIMD)
        .union(WasmFeatures::TAIL_CALL)
        .union(WasmFeatures::EXTENDED_CONST)
}

fn main() {
    let suite = Suite::load(&reference_root(), &conformance_root()).expect("the suite loads");
    let (_, outcomes) = suite.report();
    let outcomes: BTreeMap<String, Outcome> = outcomes.into_iter().collect();
    let mut emitted = 0;
    let mut total = 0;
    let mut not_compiled = Vec::new();
    let mut only_stub = Vec::new();
    let mut causes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (chapter, example) in suite.examples() {
        if example.expectation != Expectation::Valid
            || !CHAPTERS
                .iter()
                .any(|prefix| example.chapter.starts_with(prefix))
        {
            continue;
        }
        total += 1;
        match outcomes.get(&example.key) {
            Some(Outcome::Pass) => {}
            other => {
                not_compiled.push(format!("{} {other:?}", example.key));
                continue;
            }
        }
        let placed = suite
            .place(chapter, example)
            .expect("a passing example is placed");
        if placed.mode != BuildMode::Program {
            causes
                .entry("tests build mode (not emitted)".to_string())
                .or_default()
                .push(example.key.clone());
            continue;
        }
        let compilation = compile(&placed.project, placed.mode, Stop::AfterLower);
        if !compilation.diagnostics.is_empty() || compilation.core.is_none() {
            let mut keys: Vec<String> = compilation
                .diagnostics
                .iter()
                .map(|diagnostic| match diagnostic.code {
                    Code::NotImplemented(pass) => format!(
                        "not implemented ({pass:?}): {}",
                        diagnostic
                            .labels
                            .first()
                            .map_or(diagnostic.message.as_str(), |label| label.message.as_str())
                    ),
                    Code::Unsupported(rule) => {
                        format!(
                            "lowering unsupported [{}]: {}",
                            rule.as_str(),
                            diagnostic.message
                        )
                    }
                    Code::Undecided(rule) => format!("undecided [{}]", rule.as_str()),
                    Code::Rule(rule) => format!("rule [{}] after check", rule.as_str()),
                })
                .collect();
            keys.dedup();
            if keys.is_empty() {
                keys.push("no Core IR and no diagnostic".to_string());
            }
            for key in keys {
                causes.entry(key).or_default().push(example.key.clone());
            }
            continue;
        }
        let core = compilation.core.as_ref().expect("Core IR");
        match tero_wasm::emit(core, &compilation.sources) {
            Ok(bytes) => match Validator::new_with_features(features()).validate_all(&bytes) {
                Ok(_) => {
                    emitted += 1;
                    let example_paths: Vec<&str> = placed
                        .regions
                        .iter()
                        .map(|region| region.path.as_str())
                        .collect();
                    let own = core
                        .functions
                        .iter()
                        .filter(|function| {
                            example_paths.contains(
                                &compilation.sources.get(function.span.file).path.as_str(),
                            )
                        })
                        .count();
                    if own == 0 {
                        only_stub.push(example.key.clone());
                    }
                }
                Err(error) => causes
                    .entry(format!("invalid module: {error}"))
                    .or_default()
                    .push(example.key.clone()),
            },
            Err(EmitError::NotImplemented { feature, .. }) => causes
                .entry(format!("emitter not implemented: {feature}"))
                .or_default()
                .push(example.key.clone()),
            Err(EmitError::Internal(message)) => causes
                .entry(format!("emitter internal error: {message}"))
                .or_default()
                .push(example.key.clone()),
        }
    }
    println!("Valid examples of chapters 3 to 12: {total}");
    println!("emit a valid module: {emitted}");
    println!(
        "  of which none of the example's own functions is reachable from main, so only the harness entry is emitted: {}",
        only_stub.len()
    );
    println!("    {}", only_stub.join(", "));
    println!("do not pass the front end: {}", not_compiled.len());
    for line in &not_compiled {
        println!("  {line}");
    }
    let mut grouped: Vec<(&String, &Vec<String>)> = causes.iter().collect();
    grouped.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
    println!("pass the front end but emit no module, by cause:");
    for (cause, keys) in grouped {
        println!("  {} × {cause}: {}", keys.len(), keys.join(", "));
    }
}
