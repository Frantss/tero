use std::fmt::Write;

use tero_abi::RuntimeRule;
use tero_base::{SourceMap, Span};
use tero_rules::RuleId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub path: String,
    pub line: u32,
    pub column: u32,
}

impl Site {
    pub fn of(span: Span, sources: &SourceMap) -> Site {
        let file = sources.get(span.file);
        let (line, column) = file.line_col(span.start);
        Site {
            path: file.path.clone(),
            line,
            column,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkInfo {
    pub static_size: u32,
    pub table_size: u32,
    pub rules: Vec<String>,
    pub sites: Vec<Site>,
}

impl Default for LinkInfo {
    fn default() -> LinkInfo {
        LinkInfo {
            static_size: 0,
            table_size: 0,
            rules: RuntimeRule::ALL
                .iter()
                .map(|rule| rule.id().to_string())
                .collect(),
            sites: Vec::new(),
        }
    }
}

impl LinkInfo {
    pub fn rule(&mut self, rule: RuleId) -> i32 {
        let id = rule.as_str();
        let index = match self.rules.iter().position(|known| known == id) {
            Some(index) => index,
            None => {
                self.rules.push(id.to_string());
                self.rules.len() - 1
            }
        };
        index as i32
    }

    pub fn site(&mut self, site: Site) -> i32 {
        self.sites.push(site);
        (self.sites.len() - 1) as i32
    }

    pub fn to_json(&self) -> String {
        let mut json = String::new();
        let _ = write!(
            json,
            "{{\"abi\":{},\"static_size\":{},\"table_size\":{},\"rules\":[",
            tero_abi::ABI_VERSION,
            self.static_size,
            self.table_size
        );
        for (index, rule) in self.rules.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            push_string(&mut json, rule);
        }
        json.push_str("],\"sites\":[");
        for (index, site) in self.sites.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push_str("{\"path\":");
            push_string(&mut json, &site.path);
            let _ = write!(json, ",\"line\":{},\"column\":{}}}", site.line, site.column);
        }
        json.push_str("]}");
        json
    }
}

pub fn push_string(json: &mut String, text: &str) {
    json.push('"');
    for character in text.chars() {
        match character {
            '"' => json.push_str("\\\""),
            '\\' => json.push_str("\\\\"),
            '\n' => json.push_str("\\n"),
            '\r' => json.push_str("\\r"),
            '\t' => json.push_str("\\t"),
            control if (control as u32) < 0x20 => {
                let _ = write!(json, "\\u{:04x}", control as u32);
            }
            other => json.push(other),
        }
    }
    json.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_rules_come_first_and_exist_in_the_reference() {
        let mut link = LinkInfo::default();
        for (index, rule) in RuntimeRule::ALL.iter().enumerate() {
            assert_eq!(*rule as usize, index);
            let found = RuleId::find(rule.id()).expect("a rule of the Reference");
            assert_eq!(link.rule(found), index as i32);
        }
    }

    #[test]
    fn link_json_escapes_paths() {
        let mut link = LinkInfo::default();
        link.site(Site {
            path: "app/\"odd\".tero".to_string(),
            line: 3,
            column: 5,
        });
        let json = link.to_json();
        assert!(
            json.contains(r#"{"path":"app/\"odd\".tero","line":3,"column":5}"#),
            "{json}"
        );
        assert!(
            json.starts_with(&format!(
                r#"{{"abi":{},"static_size":0"#,
                tero_abi::ABI_VERSION
            )),
            "{json}"
        );
    }
}
