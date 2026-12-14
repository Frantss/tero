use std::collections::BTreeMap;
use std::fmt::Write;

use crate::{Kind, Status};

struct Row {
    id: String,
    status: Status,
    kind: Kind,
    section: String,
}

pub fn render_table(glossary: &str, diagnostics: &str) -> Result<String, String> {
    let kinds = diagnostic_kinds(diagnostics)?;
    let rows = index_rows(glossary, &kinds)?;
    let mut out = String::new();
    out.push_str("use crate::{Kind, RuleInfo, Status};\n\n");
    let _ = writeln!(out, "pub const RULE_COUNT: usize = {};\n", rows.len());
    let _ = writeln!(out, "pub static RULES: [RuleInfo; RULE_COUNT] = [");
    for row in &rows {
        let _ = writeln!(
            out,
            "    RuleInfo {{ id: {:?}, status: Status::{:?}, kind: Kind::{:?}, section: {:?} }},",
            row.id, row.status, row.kind, row.section
        );
    }
    out.push_str("];\n");
    let mut tree = Tree::default();
    for (index, row) in rows.iter().enumerate() {
        let segments: Vec<&str> = row.id.split('.').collect();
        tree.insert(&segments, index);
    }
    tree.render(&mut out, 0);
    Ok(out)
}

#[derive(Default)]
struct Tree {
    modules: BTreeMap<String, Tree>,
    constants: BTreeMap<String, usize>,
}

impl Tree {
    fn insert(&mut self, segments: &[&str], index: usize) {
        if segments.len() == 1 {
            self.constants.insert(segments[0].to_uppercase(), index);
        } else {
            self.modules
                .entry(segments[0].to_string())
                .or_default()
                .insert(&segments[1..], index);
        }
    }

    fn render(&self, out: &mut String, depth: usize) {
        let indent = "    ".repeat(depth);
        for (name, index) in &self.constants {
            let _ = writeln!(
                out,
                "{indent}pub const {name}: crate::RuleId = crate::RuleId::from_index({index});"
            );
        }
        for (name, tree) in &self.modules {
            let _ = writeln!(out, "{indent}pub mod {} {{", module_ident(name));
            tree.render(out, depth + 1);
            let _ = writeln!(out, "{indent}}}");
        }
    }
}

fn module_ident(name: &str) -> String {
    const RUST_KEYWORDS: &[&str] = &[
        "as", "async", "await", "break", "const", "continue", "dyn", "else", "enum", "extern",
        "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move",
        "mut", "pub", "ref", "return", "static", "struct", "trait", "true", "try", "type",
        "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
        "override", "priv", "typeof", "unsized", "virtual", "yield",
    ];
    if RUST_KEYWORDS.contains(&name) {
        format!("r#{name}")
    } else {
        name.to_string()
    }
}

fn table_cells(line: &str) -> Option<Vec<&str>> {
    let line = line.trim();
    if !line.starts_with("| [") {
        return None;
    }
    Some(
        line.trim_matches('|')
            .split(" | ")
            .map(|cell| cell.trim())
            .collect(),
    )
}

fn rule_id_cell(cell: &str) -> Result<String, String> {
    let id = cell
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .ok_or_else(|| format!("not a rule ID cell: {cell}"))?;
    if !is_rule_id(id) {
        return Err(format!("malformed rule ID: {id}"));
    }
    Ok(id.to_string())
}

pub fn is_rule_id(text: &str) -> bool {
    let mut segments = 0;
    for segment in text.split('.') {
        let mut chars = segment.chars();
        match chars.next() {
            Some(first) if first.is_ascii_lowercase() => {}
            _ => return false,
        }
        if !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
            return false;
        }
        segments += 1;
    }
    segments >= 2
}

fn diagnostic_kinds(diagnostics: &str) -> Result<BTreeMap<String, Kind>, String> {
    let mut kinds = BTreeMap::new();
    for line in diagnostics.lines() {
        let Some(cells) = table_cells(line) else {
            continue;
        };
        if cells.len() < 3 {
            return Err(format!("short Annex B row: {line}"));
        }
        let kind = match cells[2] {
            "compile error" => Kind::CompileError,
            "defect" => Kind::Defect,
            other => return Err(format!("unknown kind {other:?} in Annex B")),
        };
        kinds.insert(rule_id_cell(cells[0])?, kind);
    }
    Ok(kinds)
}

fn index_rows(glossary: &str, kinds: &BTreeMap<String, Kind>) -> Result<Vec<Row>, String> {
    let index = glossary
        .split_once("## D.2")
        .map(|(_, rest)| rest)
        .ok_or("Annex D has no D.2 rule index")?;
    let mut rows = Vec::new();
    for line in index.lines() {
        let Some(cells) = table_cells(line) else {
            continue;
        };
        if cells.len() != 3 {
            return Err(format!("D.2 row without three cells: {line}"));
        }
        let id = rule_id_cell(cells[0])?;
        let status =
            Status::parse(cells[1]).ok_or_else(|| format!("unknown status in row: {line}"))?;
        let kind = kinds.get(&id).copied().unwrap_or(Kind::Uncatalogued);
        rows.push(Row {
            id,
            status,
            kind,
            section: cells[2].to_string(),
        });
    }
    let mut seen = std::collections::BTreeSet::new();
    for row in &rows {
        if !seen.insert(row.id.as_str()) {
            return Err(format!("duplicate rule ID in D.2: {}", row.id));
        }
    }
    for id in kinds.keys() {
        if !seen.contains(id.as_str()) {
            return Err(format!("Annex B lists {id}, which D.2 lacks"));
        }
    }
    if rows.len() > u16::MAX as usize {
        return Err("too many rules for RuleId".to_string());
    }
    Ok(rows)
}
