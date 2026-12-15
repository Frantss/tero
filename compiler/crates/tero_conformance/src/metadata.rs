use tero_rules::RuleId;

pub const MILESTONES: &[&str] = &["M3", "later"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Place(String),
    Wrap(String),
    NoMain,
    RuntimeDefect(String),
    Import { module: String, names: Vec<String> },
    Exclude { milestone: String, reason: String },
    ReferenceError(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub hash: String,
    pub action: Action,
}

pub fn parse_metadata(text: &str) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    for (number, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let fail = |what: &str| format!("examples.txt line {}: {what}", number + 1);
        let mut parts = line.splitn(4, ' ');
        let (Some(key), Some(hash), Some(action)) = (parts.next(), parts.next(), parts.next())
        else {
            return Err(fail("too few fields"));
        };
        let rest = parts.next().unwrap_or("").trim().to_string();
        let action = match action {
            "place" if is_tero_path(&rest) => Action::Place(rest),
            "place" => return Err(fail("place needs a relative .tero path")),
            "wrap" if is_name(&rest) => Action::Wrap(rest),
            "wrap" => return Err(fail("wrap needs one wrapper name")),
            "runtime-defect" if is_name(&rest) => Action::RuntimeDefect(rest),
            "runtime-defect" => return Err(fail("runtime-defect needs one function name")),
            "nomain" if rest.is_empty() => Action::NoMain,
            "nomain" => return Err(fail("nomain takes no argument")),
            "import" => {
                let (module, names) = rest
                    .split_once(' ')
                    .ok_or_else(|| fail("import needs a module and names"))?;
                let names: Vec<String> = names
                    .split(',')
                    .map(|name| name.trim().to_string())
                    .collect();
                if names.iter().any(|name| !is_name(name)) {
                    return Err(fail("import names must be plain names"));
                }
                Action::Import {
                    module: module.to_string(),
                    names,
                }
            }
            "exclude" => {
                let (milestone, reason) = rest
                    .split_once(' ')
                    .ok_or_else(|| fail("exclude needs a milestone and a reason"))?;
                if !MILESTONES.contains(&milestone) {
                    return Err(fail(&format!(
                        "exclude milestone must be one of {}",
                        MILESTONES.join(", ")
                    )));
                }
                if reason.trim().len() < 12 {
                    return Err(fail("exclude needs a reason"));
                }
                Action::Exclude {
                    milestone: milestone.to_string(),
                    reason: reason.trim().to_string(),
                }
            }
            "reference-error" => {
                check_reference_error(&rest).map_err(|what| fail(&what))?;
                Action::ReferenceError(rest)
            }
            other => return Err(fail(&format!("bad action {other}"))),
        };
        entries.push(Entry {
            key: key.to_string(),
            hash: hash.to_string(),
            action,
        });
    }
    check_combinations(&entries)?;
    Ok(entries)
}

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn is_tero_path(text: &str) -> bool {
    text.ends_with(".tero")
        && !text.starts_with('/')
        && !text.split('/').any(|part| part.is_empty() || part == "..")
}

pub fn rule_ids_in(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find(']') else {
            break;
        };
        found.push(&rest[open + 1..open + close]);
        rest = &rest[open + close + 1..];
    }
    found
}

fn check_reference_error(reason: &str) -> Result<(), String> {
    let ids = rule_ids_in(reason);
    if ids.is_empty() {
        return Err("reference-error must name the rules in [brackets]".to_string());
    }
    for id in ids {
        if RuleId::find(id).is_none() {
            return Err(format!("reference-error names unknown rule [{id}]"));
        }
    }
    Ok(())
}

fn check_combinations(entries: &[Entry]) -> Result<(), String> {
    let mut keys: Vec<&str> = entries.iter().map(|entry| entry.key.as_str()).collect();
    keys.dedup();
    for key in keys {
        let actions: Vec<&Action> = entries
            .iter()
            .filter(|entry| entry.key == key)
            .map(|entry| &entry.action)
            .collect();
        let count =
            |test: fn(&Action) -> bool| actions.iter().filter(|action| test(action)).count();
        let ends =
            count(|action| matches!(action, Action::Exclude { .. } | Action::ReferenceError(_)));
        let others = actions.len() - ends;
        if ends > 1 || (ends == 1 && others > 0) {
            return Err(format!("{key}: an exclusion stands alone"));
        }
        if count(|action| matches!(action, Action::Place(_))) > 1
            || count(|action| matches!(action, Action::Wrap(_))) > 1
            || count(|action| matches!(action, Action::NoMain)) > 1
            || count(|action| matches!(action, Action::RuntimeDefect(_))) > 1
        {
            return Err(format!("{key}: repeated action"));
        }
    }
    Ok(())
}

pub fn parse_equivalences(text: &str) -> Result<Vec<Vec<RuleId>>, String> {
    let mut classes = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let class: Option<Vec<RuleId>> = line.split_whitespace().map(RuleId::find).collect();
        let class = class.ok_or_else(|| format!("equivalent.txt: unknown rule in {line}"))?;
        if class.len() < 2 {
            return Err(format!("equivalent.txt: a class needs two rules: {line}"));
        }
        classes.push(class);
    }
    Ok(classes)
}
