use std::fmt;

use tero_base::Span;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmitError {
    NotImplemented {
        feature: &'static str,
        span: Option<Span>,
    },
    Internal(String),
}

impl fmt::Display for EmitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EmitError::NotImplemented { feature, .. } => {
                write!(
                    formatter,
                    "the wasm backend does not implement {feature} yet"
                )
            }
            EmitError::Internal(message) => write!(formatter, "wasm backend bug: {message}"),
        }
    }
}
