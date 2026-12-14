use std::path::{Path, PathBuf};

use tero_rules::{RULES, RuleId, Status, render_table};

fn spec_reference() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../spec/reference")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn generated_table_matches_the_reference() {
    let reference = spec_reference();
    let glossary = read(&reference.join("D-glossary.md"));
    let diagnostics = read(&reference.join("B-diagnostics.md"));
    let expected = render_table(&glossary, &diagnostics).expect("annexes parse");
    let generated_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/generated.rs");
    let actual = read(&generated_path);
    if actual != expected {
        if std::env::var_os("TERO_REGENERATE").is_some() {
            std::fs::write(&generated_path, expected).expect("write generated table");
            return;
        }
        panic!("src/generated.rs is stale: run TERO_REGENERATE=1 cargo test -p tero_rules");
    }
}

#[test]
fn table_counts_match_the_index_rows() {
    assert_eq!(RULES.len(), 991);
    let count = |status| RULES.iter().filter(|rule| rule.status == status).count();
    assert_eq!(count(Status::Approved), 529);
    assert_eq!(count(Status::Provisional), 237);
    assert_eq!(count(Status::Draft), 125);
    assert_eq!(count(Status::Open), 100);
}

#[test]
fn chapter_headers_match_the_index() {
    let reference = spec_reference();
    let mut chapter_rules = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(&reference)
        .expect("reference folder")
        .map(|entry| entry.expect("entry").path())
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if !name.as_bytes()[0].is_ascii_digit() {
            continue;
        }
        for line in read(&path).lines() {
            let Some(rest) = line.strip_prefix('[') else {
                continue;
            };
            let Some((id, after)) = rest.split_once("] **") else {
                continue;
            };
            let status_text = after
                .split_once(".**")
                .map(|(status, _)| status)
                .unwrap_or("");
            let status = Status::parse(status_text)
                .unwrap_or_else(|| panic!("{name}: [{id}] has no status"));
            chapter_rules.push((id.to_string(), status));
        }
    }
    let indexed: Vec<_> = RULES
        .iter()
        .map(|rule| (rule.id.to_string(), rule.status))
        .collect();
    assert_eq!(chapter_rules, indexed);
}

#[test]
fn constants_point_at_their_own_id() {
    assert_eq!(
        tero_rules::lexical::number::SUFFIX.as_str(),
        "lexical.number.suffix"
    );
    assert_eq!(
        RuleId::find("failures.try.marked"),
        Some(tero_rules::failures::r#try::MARKED)
    );
}
