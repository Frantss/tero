mod common;

use std::collections::BTreeSet;

use common::*;
use tero_library::{INTERNAL_FUNCTIONS, StdModule, is_internal};

const INFERRED_FROM_NAMES: &[(&str, &str)] = &[
    (
        "Time.subtract",
        "[prelude.time_of_day.operations] names it; the signature follows Time.add",
    ),
    (
        "Time.since",
        "[prelude.time_of_day.operations] names it; the signature follows Time.until",
    ),
    (
        "DateTime.subtract",
        "[prelude.date_time.more] names it; the signature follows DateTime.add",
    ),
    (
        "DateTime.since",
        "[prelude.date_time.more] names it; the signature follows DateTime.until",
    ),
    (
        "ZonedDateTime.subtract",
        "[prelude.zoned.more] names it; the signature follows ZonedDateTime.add",
    ),
    (
        "ZonedDateTime.since",
        "[prelude.zoned.more] names it; the signature follows ZonedDateTime.until",
    ),
    (
        "Instant.subtract",
        "[prelude.instant.more] names it; the signature follows Instant.add",
    ),
    (
        "Instant.since",
        "[prelude.instant.more] names it; the signature follows Instant.until",
    ),
    (
        "YearMonth.from",
        "[prelude.year_month.operations] names it; the signature follows Date.from",
    ),
    (
        "YearMonth.add",
        "[prelude.year_month.operations] names it; the signature follows DateTime.add",
    ),
    (
        "YearMonth.subtract",
        "[prelude.year_month.operations] names it; the signature follows YearMonth.add",
    ),
    (
        "YearMonth.until",
        "[prelude.year_month.operations] names it; the signature follows Date.until",
    ),
    (
        "YearMonth.since",
        "[prelude.year_month.operations] names it; the signature follows Date.since",
    ),
    (
        "MonthDay.from",
        "[prelude.month_day.operations] names it; the signature follows Date.from",
    ),
];

const HOST_DEVIATIONS: &[(&str, &str, &str)] = &[
    (
        "NotADirectory",
        "NotDirectory",
        "[lexical.name.acronym] is Open and the lexer rejects a one-letter word before another word",
    ),
    (
        "IsADirectory",
        "IsDirectory",
        "[lexical.name.acronym] is Open and the lexer rejects a one-letter word before another word",
    ),
    (
        "rename(from: String, to: String)",
        "rename(from_path: String, to_path: String)",
        "`from` is a keyword ([names.keyword.list]) and a parameter can't be a keyword ([names.keyword.reserved])",
    ),
    (
        "copy(from: String, to: String)",
        "copy(from_path: String, to_path: String)",
        "`from` is a keyword ([names.keyword.list]) and a parameter can't be a keyword ([names.keyword.reserved])",
    ),
];

fn listed_function_signatures(chapter: &str) -> BTreeSet<String> {
    let mut listed = BTreeSet::new();
    for row in table_rows(chapter) {
        if row.signature.contains("fn ") {
            listed.insert(row.signature);
        }
    }
    for (_, body) in fenced_blocks(chapter) {
        let lines: Vec<&str> = body.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            if line.starts_with("fn ") && !line.ends_with('{') {
                let fails = index
                    .checked_sub(1)
                    .map(|before| lines[before])
                    .filter(|before| before.starts_with("fails "));
                let text = match fails {
                    Some(fails) => format!("{fails} {line}"),
                    None => line.to_string(),
                };
                listed.insert(normalize(&text));
            }
        }
    }
    for code in inline_code(chapter) {
        if code.starts_with("fn ") {
            listed.insert(normalize(&code));
        }
    }
    listed
}

fn mentioned_names(chapter: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for code in inline_code(chapter) {
        let mut word = String::new();
        for character in code.chars().chain(std::iter::once(' ')) {
            if character.is_alphanumeric() || character == '_' || character == '.' {
                word.push(character);
            } else {
                if word.contains('.') && word.chars().next().is_some_and(char::is_uppercase) {
                    names.insert(word.trim_end_matches('.').to_string());
                }
                word.clear();
            }
        }
    }
    names
}

#[test]
fn every_core_row_of_chapter_17_has_a_declaration_with_the_same_signature() {
    let chapter = reference("17-prelude-and-library.md");
    let declared: BTreeSet<String> = library_functions(StdModule::Prelude)
        .into_iter()
        .map(|(_, signature)| signature)
        .collect();
    let core: Vec<Row> = table_rows(&chapter)
        .into_iter()
        .filter(|row| row.tier == "Core")
        .collect();
    assert_eq!(core.len(), 141);
    let missing: Vec<&str> = core
        .iter()
        .filter(|row| !declared.contains(&row.signature))
        .map(|row| row.signature.as_str())
        .collect();
    assert!(
        missing.is_empty(),
        "Core rows without the same declaration: {missing:#?}"
    );
}

#[test]
fn every_core_row_of_chapter_19_that_the_host_module_declares_matches() {
    let chapter = reference("19-standard-modules.md");
    let declared: BTreeSet<String> = library_functions(StdModule::Host)
        .into_iter()
        .map(|(_, signature)| signature)
        .collect();
    let core: Vec<Row> = table_rows(&chapter)
        .into_iter()
        .filter(|row| row.tier == "Core" && row.signature.starts_with("fn "))
        .filter(|row| !row.signature.contains("Json."))
        .collect();
    assert_eq!(core.len(), 8);
    let missing: Vec<&str> = core
        .iter()
        .filter(|row| !declared.contains(&row.signature))
        .map(|row| row.signature.as_str())
        .collect();
    assert!(
        missing.is_empty(),
        "Core rows without the same declaration: {missing:#?}"
    );
}

#[test]
fn no_prelude_function_exists_that_the_reference_does_not_list() {
    let chapter = reference("17-prelude-and-library.md");
    let listed = listed_function_signatures(&chapter);
    let mentioned = mentioned_names(&chapter);
    let inferred: BTreeSet<&str> = INFERRED_FROM_NAMES.iter().map(|(name, _)| *name).collect();
    let mut unlisted = Vec::new();
    let mut seen_inferred = BTreeSet::new();
    let mut seen_internal = BTreeSet::new();
    for (name, signature) in library_functions(StdModule::Prelude) {
        if listed.contains(&signature) {
            continue;
        }
        if is_internal(StdModule::Prelude, &name) {
            seen_internal.insert(name);
            continue;
        }
        if inferred.contains(name.as_str()) && mentioned.contains(&name) {
            seen_inferred.insert(name);
            continue;
        }
        unlisted.push(signature);
    }
    assert!(
        unlisted.is_empty(),
        "declared but not listed: {unlisted:#?}"
    );
    assert_eq!(
        seen_inferred,
        inferred.iter().map(|name| name.to_string()).collect()
    );
    let internal: BTreeSet<String> = INTERNAL_FUNCTIONS
        .iter()
        .filter(|(module, _)| *module == StdModule::Prelude)
        .map(|(_, name)| name.to_string())
        .collect();
    assert_eq!(seen_internal, internal);
    for name in &internal {
        assert!(
            !chapter.contains(name.as_str()),
            "the Reference names the internal function {name}"
        );
    }
}

#[test]
fn no_host_function_exists_that_the_reference_does_not_list() {
    let chapter = reference("19-standard-modules.md");
    let listed = listed_function_signatures(&chapter);
    let unlisted: Vec<String> = library_functions(StdModule::Host)
        .into_iter()
        .map(|(_, signature)| signature)
        .filter(|signature| !listed.contains(signature))
        .collect();
    assert!(
        unlisted.is_empty(),
        "declared but not listed: {unlisted:#?}"
    );
}

fn declared_text(module: StdModule) -> String {
    normalize(&module_text(module))
}

fn reference_declarations(chapter: &str, keywords: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    for (language, body) in fenced_blocks(chapter) {
        if language != "tero" || body.starts_with("//") {
            continue;
        }
        for declaration in declarations(&body) {
            let head = declaration.trim_start();
            if keywords.iter().any(|keyword| head.starts_with(keyword)) {
                found.push(normalize(&declaration));
            }
        }
    }
    found
}

fn apply_deviations(text: &str) -> String {
    let mut changed = text.to_string();
    for (reference, library, _) in HOST_DEVIATIONS {
        changed = changed.replace(reference, library);
    }
    changed
}

#[test]
fn the_host_types_and_capabilities_are_declared_as_chapters_16_and_19_write_them() {
    let host = declared_text(StdModule::Host);
    let mut checked = 0;
    for chapter_name in ["16-host-interface.md", "19-standard-modules.md"] {
        let chapter = reference(chapter_name);
        for declaration in reference_declarations(&chapter, &["type ", "effect "]) {
            if declaration.contains("Json") || declaration.starts_with("type Json") {
                continue;
            }
            if declaration.starts_with("effect BusinessZone")
                || declaration.starts_with("effect LogLines")
            {
                continue;
            }
            let expected = apply_deviations(&declaration);
            assert!(
                host.contains(&expected),
                "not declared as written: {declaration}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 21);
}

#[test]
fn every_deviation_is_in_use() {
    let chapter = reference("19-standard-modules.md");
    let text = normalize(&chapter);
    let host = declared_text(StdModule::Host);
    for (reference, library, reason) in HOST_DEVIATIONS {
        assert!(text.contains(reference), "{reason}");
        assert!(host.contains(library), "{reason}");
    }
}

#[test]
fn the_prelude_types_are_declared_as_the_reference_writes_them() {
    let prelude = declared_text(StdModule::Prelude);
    let chapter = reference("17-prelude-and-library.md");
    let mut checked = 0;
    for declaration in reference_declarations(&chapter, &["type "]) {
        if declaration.contains("Project")
            || declaration.starts_with("type Package")
            || declaration.starts_with("type Module")
        {
            continue;
        }
        assert!(
            prelude.contains(&declaration),
            "not declared as written: {declaration}"
        );
        checked += 1;
    }
    assert_eq!(checked, 5);
}

fn find_declaration(chapter: &str, prefix: &str) -> String {
    for (language, body) in fenced_blocks(chapter) {
        if language != "tero" {
            continue;
        }
        let code: String = body
            .lines()
            .filter(|line| !line.starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        for declaration in declarations(&code) {
            let normal = normalize(&declaration);
            if normal.starts_with(prefix) {
                return normal;
            }
        }
    }
    panic!("the Reference has no declaration that starts with {prefix}");
}

#[test]
fn the_prelude_types_of_other_chapters_are_declared_as_those_chapters_write_them() {
    let prelude = declared_text(StdModule::Prelude);
    let cases = [
        ("06-types.md", "type Option<T> ="),
        ("06-types.md", "type Result<T, E> ="),
        ("12-failures.md", "type TimedOut ="),
        ("12-failures.md", "type MachineEnded ="),
        ("12-failures.md", "type TemporalFailure ="),
        ("14-concurrency.md", "effect Tasks {"),
    ];
    for (chapter, prefix) in cases {
        let declaration = find_declaration(&reference(chapter), prefix);
        assert!(
            prelude.contains(&declaration),
            "not declared as written: {declaration}"
        );
    }
    assert!(prelude.contains("type ExitCode = | Success | Failure { code: Int };"));
}

#[test]
fn the_build_types_are_declared_as_chapter_17_writes_them() {
    let build = declared_text(StdModule::Build);
    let chapter = reference("17-prelude-and-library.md");
    let mut checked = 0;
    for declaration in reference_declarations(&chapter, &["type "]) {
        if declaration.contains("Project")
            || declaration.starts_with("type Package")
            || declaration.starts_with("type Module")
        {
            assert!(
                build.contains(&declaration),
                "not declared as written: {declaration}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 3);
}
