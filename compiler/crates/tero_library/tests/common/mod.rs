#![allow(dead_code)]

use std::path::PathBuf;

use tero_library::{FILES, StdModule};

fn without_strings(line: &str) -> String {
    let mut kept = String::new();
    let mut inside = false;
    let mut escaped = false;
    for character in line.chars() {
        if inside {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                inside = false;
            }
        } else if character == '"' {
            inside = true;
        } else {
            kept.push(character);
        }
    }
    kept
}

pub fn declarations(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    for line in text.lines() {
        if depth == 0 && current.is_empty() && line.trim().is_empty() {
            continue;
        }
        current.push_str(line);
        current.push('\n');
        let code = without_strings(line);
        depth += code.matches('{').count() as i32 - code.matches('}').count() as i32;
        let trimmed = code.trim_end();
        if depth == 0 && (trimmed.ends_with(';') || trimmed == "}") {
            found.push(std::mem::take(&mut current));
        }
    }
    found
}

pub fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn bodiless_name(declaration: &str) -> Option<String> {
    let head = declaration.trim();
    if !head.ends_with(';') || head.contains('{') || head.contains('=') {
        return None;
    }
    let head = head.trim_start_matches("opaque ");
    let lines: Vec<&str> = head
        .lines()
        .filter(|line| !line.starts_with("needs ") && !line.starts_with("fails "))
        .collect();
    let head = lines.join(" ");
    for keyword in ["type ", "fn ", "handler "] {
        if let Some(rest) = head.strip_prefix(keyword) {
            return rest.split(['<', '(', ' ', ';']).next().map(str::to_string);
        }
    }
    None
}

pub fn module_text(module: StdModule) -> String {
    FILES
        .iter()
        .filter(|file| file.module == module)
        .map(|file| file.text)
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn module_declarations(module: StdModule) -> Vec<String> {
    declarations(&module_text(module))
}

pub fn function_signature(declaration: &str) -> Option<(String, String)> {
    let normal = normalize(declaration);
    let start = if normal.starts_with("fn ") {
        0
    } else {
        normal.find(" fn ").map(|at| at + 1)?
    };
    if !normal[..start]
        .split(' ')
        .all(|word| word.is_empty() || !word.contains('('))
    {
        return None;
    }
    if normal.starts_with("needs ") || normal.starts_with("type ") || normal.starts_with("effect ")
    {
        return None;
    }
    let cut = normal.find(" {").unwrap_or(normal.len());
    let signature = normal[..cut].trim_end_matches(';').trim().to_string();
    let name = normal[start + 3..]
        .split(['<', '('])
        .next()
        .map(str::to_string)?;
    Some((name, signature))
}

pub fn library_functions(module: StdModule) -> Vec<(String, String)> {
    module_declarations(module)
        .iter()
        .filter_map(|declaration| function_signature(declaration))
        .collect()
}

pub fn reference(chapter: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../spec/reference")
        .join(chapter);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

pub struct Row {
    pub signature: String,
    pub tier: String,
}

pub fn table_rows(chapter_text: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    for line in chapter_text.lines() {
        let Some(rest) = line.strip_prefix("| `") else {
            continue;
        };
        let Some(end) = rest.find("` | ") else {
            continue;
        };
        let tier = line
            .trim_end()
            .trim_end_matches('|')
            .rsplit('|')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        if matches!(tier.as_str(), "Core" | "Common" | "Nice") {
            rows.push(Row {
                signature: normalize(&rest[..end]),
                tier,
            });
        }
    }
    rows
}

pub fn fenced_blocks(chapter_text: &str) -> Vec<(String, String)> {
    let mut blocks = Vec::new();
    let mut language = String::new();
    let mut body = String::new();
    let mut inside = false;
    for line in chapter_text.lines() {
        if let Some(rest) = line.strip_prefix("```") {
            if inside {
                blocks.push((std::mem::take(&mut language), std::mem::take(&mut body)));
                inside = false;
            } else {
                language = rest.trim().to_string();
                inside = true;
            }
        } else if inside {
            body.push_str(line);
            body.push('\n');
        }
    }
    blocks
}

pub fn inline_code(chapter_text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in chapter_text.lines() {
        let mut parts = line.split('`');
        parts.next();
        for (index, part) in parts.enumerate() {
            if index % 2 == 0 {
                found.push(part.to_string());
            }
        }
    }
    found
}

pub fn qualified_name(signature: &str) -> Option<String> {
    let at = signature.find("fn ")?;
    signature[at + 3..]
        .split(['<', '('])
        .next()
        .map(str::to_string)
}
