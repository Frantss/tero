use std::fmt;

use tero_rules::{RuleId, Status};

use crate::source::SourceMap;
use crate::span::Span;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pass {
    Lex,
    Parse,
    Project,
    Resolve,
    Collect,
    Infer,
    Matching,
    Capabilities,
    Failures,
    Constants,
    Entry,
    Tests,
    Tasks,
    WholeProgram,
    Machines,
    Lower,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Code {
    Rule(RuleId),
    Undecided(RuleId),
    Unsupported(RuleId),
    NotImplemented(Pass),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub span: Span,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: Code,
    pub span: Span,
    pub message: String,
    pub labels: Vec<Label>,
}

impl Diagnostic {
    pub fn rule(rule: RuleId, span: Span, message: impl Into<String>) -> Diagnostic {
        assert!(
            rule.binds(),
            "{rule} is {:?} and binds nothing",
            rule.status()
        );
        Diagnostic {
            code: Code::Rule(rule),
            span,
            message: message.into(),
            labels: Vec::new(),
        }
    }

    pub fn undecided(rule: RuleId, span: Span, construct: &str) -> Diagnostic {
        assert_eq!(rule.status(), Status::Open, "{rule} is not Open");
        Diagnostic {
            code: Code::Undecided(rule),
            span,
            message: format!("{construct} is not accepted: the Reference leaves {rule} undecided"),
            labels: Vec::new(),
        }
    }

    pub fn syntax(form: Option<RuleId>, span: Span, message: impl Into<String>) -> Diagnostic {
        let rule = match form {
            Some(rule) if rule.binds() => rule,
            _ => tero_rules::notation::GRAMMAR,
        };
        Diagnostic {
            code: Code::Rule(rule),
            span,
            message: message.into(),
            labels: Vec::new(),
        }
    }

    pub fn unsupported(rule: RuleId, span: Span, what: &str) -> Diagnostic {
        Diagnostic {
            code: Code::Unsupported(rule),
            span,
            message: format!("{what} is beyond what this compiler can do for {rule}"),
            labels: Vec::new(),
        }
    }

    pub fn not_implemented(pass: Pass, span: Span) -> Diagnostic {
        Diagnostic {
            code: Code::NotImplemented(pass),
            span,
            message: format!("the {pass:?} pass is not implemented yet"),
            labels: Vec::new(),
        }
    }

    pub fn with_label(mut self, span: Span, message: impl Into<String>) -> Diagnostic {
        self.labels.push(Label {
            span,
            message: message.into(),
        });
        self
    }

    pub fn rule_id(&self) -> Option<RuleId> {
        match self.code {
            Code::Rule(rule) | Code::Undecided(rule) | Code::Unsupported(rule) => Some(rule),
            Code::NotImplemented(_) => None,
        }
    }

    pub fn render(&self, sources: &SourceMap) -> String {
        let file = sources.get(self.span.file);
        let (line, column) = file.line_col(self.span.start);
        format!(
            "{}:{line}:{column}: {}: {}",
            file.path, self.code, self.message
        )
    }
}

impl fmt::Display for Code {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Code::Rule(rule) => write!(formatter, "{rule}"),
            Code::Undecided(rule) => write!(formatter, "{rule} undecided"),
            Code::Unsupported(rule) => write!(formatter, "{rule} unsupported"),
            Code::NotImplemented(pass) => write!(formatter, "not implemented ({pass:?})"),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Diagnostics {
    list: Vec<Diagnostic>,
}

impl Diagnostics {
    pub fn new() -> Diagnostics {
        Diagnostics::default()
    }

    pub fn push(&mut self, diagnostic: Diagnostic) {
        self.list.push(diagnostic);
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Diagnostic> {
        self.list.iter()
    }

    pub fn into_vec(self) -> Vec<Diagnostic> {
        self.list
    }
}
