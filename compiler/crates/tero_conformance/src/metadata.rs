use tero_rules::RuleId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Place(String),
    Wrap(String),
    NoMain,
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
            "place" if !rest.is_empty() => Action::Place(rest),
            "wrap" if !rest.is_empty() => Action::Wrap(rest),
            "nomain" if rest.is_empty() => Action::NoMain,
            "import" => {
                let (module, names) = rest
                    .split_once(' ')
                    .ok_or_else(|| fail("import needs a module and names"))?;
                Action::Import {
                    module: module.to_string(),
                    names: names
                        .split(',')
                        .map(|name| name.trim().to_string())
                        .collect(),
                }
            }
            "exclude" => {
                let (milestone, reason) = rest
                    .split_once(' ')
                    .ok_or_else(|| fail("exclude needs a milestone and a reason"))?;
                Action::Exclude {
                    milestone: milestone.to_string(),
                    reason: reason.to_string(),
                }
            }
            "reference-error" if !rest.is_empty() => Action::ReferenceError(rest),
            other => return Err(fail(&format!("bad action {other}"))),
        };
        entries.push(Entry {
            key: key.to_string(),
            hash: hash.to_string(),
            action,
        });
    }
    Ok(entries)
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
