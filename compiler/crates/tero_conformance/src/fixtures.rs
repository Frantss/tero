use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration {
    pub key: String,
    pub text: String,
}

const HEADER_STARTS: &[&str] = &[
    "type ", "opaque ", "fn ", "effect ", "handler ", "machine ", "let ", "from ",
];

pub fn declarations(code: &str) -> Vec<Declaration> {
    let mut found = Vec::new();
    let mut current = String::new();
    let mut current_key: Option<String> = None;
    let mut depth: i32 = 0;
    for line in code.lines() {
        let top = depth == 0 && !line.starts_with(' ') && !line.is_empty();
        let header = top && HEADER_STARTS.iter().any(|start| line.starts_with(start));
        let signature_line = top && (line.starts_with("needs ") || line.starts_with("fails "));
        if (header || signature_line) && current_key.is_some() {
            found.push(Declaration {
                key: current_key.take().unwrap(),
                text: std::mem::take(&mut current),
            });
        }
        if header {
            current_key = Some(key_of(line));
        }
        current.push_str(line);
        current.push('\n');
        depth += line.matches('{').count() as i32 - line.matches('}').count() as i32;
    }
    if let Some(key) = current_key {
        found.push(Declaration { key, text: current });
    }
    found.retain(|declaration| !declaration.key.is_empty());
    found
}

fn key_of(header: &str) -> String {
    let rest = header.strip_prefix("opaque ").unwrap_or(header);
    let mut words = rest.split_whitespace();
    let keyword = words.next().unwrap_or("");
    if keyword == "from" {
        return String::new();
    }
    let name = words.next().unwrap_or("");
    name.split(['<', '(', ' ', '='])
        .next()
        .unwrap_or("")
        .to_string()
}

pub fn declared_keys(code: &str) -> BTreeSet<String> {
    let mut keys: BTreeSet<String> = declarations(code)
        .into_iter()
        .map(|declaration| declaration.key)
        .collect();
    for line in code.lines().filter(|line| line.starts_with("from ")) {
        if let Some((_, names)) = line.split_once('{') {
            let names = names.trim_end_matches(['}', ';', ' ']);
            for item in names.split(',') {
                for name in item.split(" as ") {
                    let name = name.trim();
                    if !name.is_empty() {
                        keys.insert(name.to_string());
                    }
                }
            }
        }
    }
    keys
}

pub fn mentions(text: &str, key: &str) -> bool {
    let bytes = text.as_bytes();
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let mut from = 0;
    while let Some(found) = text[from..].find(key) {
        let start = from + found;
        let end = start + key.len();
        let before = start == 0 || !is_word(bytes[start - 1]);
        let after = end == bytes.len() || !is_word(bytes[end]);
        if before && after {
            return true;
        }
        from = start + 1;
    }
    false
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    pub module: String,
    pub name: String,
}

pub fn imports(code: &str) -> Vec<Import> {
    let mut found = Vec::new();
    for line in code.lines().filter(|line| line.starts_with("from \"")) {
        let Some((module, names)) = line["from \"".len()..].split_once("\" import {") else {
            continue;
        };
        let names = names.trim_end_matches([';', ' ']).trim_end_matches('}');
        for name in names.split(',') {
            let name = name.trim();
            if !name.is_empty() {
                found.push(Import {
                    module: module.to_string(),
                    name: name.to_string(),
                });
            }
        }
    }
    found
}

pub fn module_keys(code: &str) -> BTreeSet<String> {
    declarations(code)
        .into_iter()
        .map(|declaration| declaration.key)
        .collect()
}

pub struct Selection {
    pub declarations: Vec<Declaration>,
    pub imports: Vec<Import>,
}

pub fn select(
    code: &str,
    pools: &[&[Declaration]],
    pool_imports: &[Import],
    in_module: &BTreeSet<String>,
) -> Selection {
    let own = declared_keys(code);
    let mut taken_in_module: BTreeSet<String> = in_module.clone();
    taken_in_module.extend(module_keys(code));
    let mut chosen: Vec<Declaration> = Vec::new();
    let mut scan = vec![(code.to_string(), true)];
    while let Some((text, direct)) = scan.pop() {
        for pool in pools {
            for declaration in pool.iter() {
                let skipped = taken_in_module.contains(&declaration.key)
                    || (direct && own.contains(&declaration.key));
                if skipped || !mentions(&text, &declaration.key) {
                    continue;
                }
                taken_in_module.insert(declaration.key.clone());
                scan.push((declaration.text.clone(), false));
                chosen.push(declaration.clone());
            }
        }
    }
    let mut needed: Vec<Import> = Vec::new();
    for import in pool_imports {
        let used = chosen
            .iter()
            .any(|declaration| mentions(&declaration.text, &import.name));
        if used && !needed.contains(import) {
            needed.push(import.clone());
        }
    }
    Selection {
        declarations: chosen,
        imports: needed,
    }
}
