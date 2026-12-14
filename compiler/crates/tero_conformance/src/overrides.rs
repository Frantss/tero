#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Skip(String),
    Wrap(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Override {
    pub key: String,
    pub hash: String,
    pub action: Action,
}

pub fn parse_overrides(text: &str) -> Result<Vec<Override>, String> {
    let mut overrides = Vec::new();
    for (number, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let mut parts = line.splitn(4, ' ');
        let (Some(key), Some(hash), Some(action)) = (parts.next(), parts.next(), parts.next())
        else {
            return Err(format!("overrides line {}: too few fields", number + 1));
        };
        let argument = parts.next().unwrap_or("").to_string();
        let action = match action {
            "skip" if !argument.is_empty() => Action::Skip(argument),
            "wrap" if !argument.is_empty() => Action::Wrap(argument),
            other => return Err(format!("overrides line {}: bad action {other}", number + 1)),
        };
        overrides.push(Override {
            key: key.to_string(),
            hash: hash.to_string(),
            action,
        });
    }
    Ok(overrides)
}
