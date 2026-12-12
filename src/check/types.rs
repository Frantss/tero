use std::collections::HashMap;
use std::fmt;

use crate::syntax::ast::{NodeId, Program};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    Int,
    Bool,
    Text,
    Unit,
    Never,
    Result(Box<Type>, Box<Type>),
    Named(String),
    Variable(u32),
}

impl fmt::Display for Type {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Type::Int => write!(formatter, "Int"),
            Type::Bool => write!(formatter, "Bool"),
            Type::Text => write!(formatter, "Text"),
            Type::Unit => write!(formatter, "Unit"),
            Type::Never => write!(formatter, "Never"),
            Type::Result(value, error) => write!(formatter, "Result<{value}, {error}>"),
            Type::Named(name) => write!(formatter, "{name}"),
            Type::Variable(_) => write!(formatter, "_"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EffectKey {
    pub effect: String,
    pub argument: Option<Type>,
}

impl fmt::Display for EffectKey {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match &self.argument {
            Some(argument) => write!(formatter, "{}<{argument}>", self.effect),
            None => write!(formatter, "{}", self.effect),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandlerKind {
    Declared,
    Builtin,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProvideResolution {
    pub effect: EffectKey,
    pub handler: HandlerKind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConstructorInfo {
    pub type_name: String,
    pub tag: Option<String>,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CheckedProgram {
    pub program: Program,
    pub types: HashMap<NodeId, Type>,
    pub resolved_names: HashMap<NodeId, NodeId>,
    pub operations: HashMap<NodeId, EffectKey>,
    pub provides: HashMap<NodeId, ProvideResolution>,
    pub constructors: HashMap<String, ConstructorInfo>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_keys_display_their_type_argument() {
        let key = EffectKey {
            effect: "Fail".to_string(),
            argument: Some(Type::Result(
                Box::new(Type::Int),
                Box::new(Type::Named("ApiError".to_string())),
            )),
        };
        assert_eq!(key.to_string(), "Fail<Result<Int, ApiError>>");
    }
}
