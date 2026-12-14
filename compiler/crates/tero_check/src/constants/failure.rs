use tero_base::{Diagnostic, Span};
use tero_rules::RuleId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Reported,
    Value,
    CompileTime,
    Unsupported(RuleId),
    Undecided(RuleId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Failure {
    pub(super) kind: Kind,
    pub(super) message: String,
}

pub(super) type Outcome<T> = Result<T, Failure>;

impl Failure {
    pub(super) fn reported() -> Failure {
        Failure {
            kind: Kind::Reported,
            message: String::new(),
        }
    }

    pub(super) fn value(message: impl Into<String>) -> Failure {
        Failure {
            kind: Kind::Value,
            message: message.into(),
        }
    }

    pub(super) fn compile_time(message: impl Into<String>) -> Failure {
        Failure {
            kind: Kind::CompileTime,
            message: message.into(),
        }
    }

    pub(super) fn unsupported(message: impl Into<String>) -> Failure {
        Failure::unsupported_for(tero_rules::bindings::constant::COMPILE_TIME, message)
    }

    pub(super) fn unsupported_for(rule: RuleId, message: impl Into<String>) -> Failure {
        Failure {
            kind: Kind::Unsupported(rule),
            message: message.into(),
        }
    }

    pub(super) fn undecided(rule: RuleId, message: impl Into<String>) -> Failure {
        Failure {
            kind: Kind::Undecided(rule),
            message: message.into(),
        }
    }

    pub(super) fn into_diagnostic(self, span: Span) -> Option<Diagnostic> {
        match self.kind {
            Kind::Reported => None,
            Kind::Value => Some(Diagnostic::rule(
                tero_rules::bindings::constant::VALUE,
                span,
                self.message,
            )),
            Kind::CompileTime => Some(Diagnostic::rule(
                tero_rules::bindings::constant::COMPILE_TIME,
                span,
                self.message,
            )),
            Kind::Unsupported(rule) => Some(Diagnostic::unsupported(rule, span, &self.message)),
            Kind::Undecided(rule) => Some(Diagnostic::undecided(rule, span, &self.message)),
        }
    }
}
