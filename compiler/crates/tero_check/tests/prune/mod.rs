#![allow(dead_code)]

/// Drops the names of a `from "..." import { ... };` line that the rest of the source never writes, and the line when none is left. A fixture header lists every name some test may need, and [modules.import.unused] makes an unused one an error.
pub fn prune_imports(source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut kept = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let Some((head, items)) = line
            .strip_prefix("from \"")
            .and_then(|rest| rest.split_once("import { "))
            .and_then(|(head, rest)| Some((head, rest.strip_suffix(" };")?)))
        else {
            kept.push(line.to_string());
            continue;
        };
        let others: String = lines
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != index)
            .map(|(_, other)| *other)
            .collect::<Vec<_>>()
            .join("\n");
        let used: Vec<&str> = items
            .split(", ")
            .filter(|item| {
                let name = item.split(" as ").last().unwrap_or(item);
                contains_word(&others, name)
            })
            .collect();
        if !used.is_empty() {
            kept.push(format!("from \"{head}import {{ {} }};", used.join(", ")));
        }
    }
    let mut text = kept.join("\n");
    if source.ends_with('\n') {
        text.push('\n');
    }
    text
}

fn contains_word(text: &str, word: &str) -> bool {
    let bytes = text.as_bytes();
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    text.match_indices(word).any(|(at, _)| {
        let before = at == 0 || !is_word(bytes[at - 1]);
        let after = bytes
            .get(at + word.len())
            .is_none_or(|byte| !is_word(*byte));
        before && after
    })
}
