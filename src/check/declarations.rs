use std::collections::{HashMap, HashSet};

use crate::diagnostic::Diagnostic;
use crate::syntax::ast::{EffectReference, TypeExpression};

use super::types::{ConstructorInfo, EffectKey, Type};

pub const CONSOLE: &str = "Console";
pub const FAIL: &str = "Fail";
pub const FAIL_OPERATION: &str = "fail";
pub const FAIL_TO_RESULT: &str = "fail_to_result";
pub const TERMINAL_HANDLER: &str = "terminal";
pub const TERMINAL_LIBRARY: &str = "host/terminal";
pub const RESULT: &str = "Result";
pub const OK: &str = "Ok";
pub const ERR: &str = "Err";

pub const BUILTIN_TYPE_NAMES: [&str; 6] = ["Int", "Bool", "Text", "Unit", "Never", RESULT];

#[derive(Debug, Clone, PartialEq)]
pub enum TypeKind {
    Record,
    Sum(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct ConstructorDefinition {
    pub info: ConstructorInfo,
    pub field_types: Vec<Type>,
}

#[derive(Debug, Clone)]
pub struct OperationSignature {
    pub name: String,
    pub parameters: Vec<Type>,
    pub return_type: Type,
}

#[derive(Debug, Clone)]
pub struct FunctionSignature {
    pub parameters: Vec<Type>,
    pub needs: Vec<EffectKey>,
    pub return_type: Type,
}

#[derive(Debug, Clone)]
pub struct HandlerSignature {
    pub parameters: Vec<Type>,
    pub needs: Vec<EffectKey>,
    pub effect: EffectKey,
}

pub struct Declarations {
    pub types: HashMap<String, TypeKind>,
    pub constructors: HashMap<String, ConstructorDefinition>,
    pub effects: HashMap<String, Vec<OperationSignature>>,
    pub functions: HashMap<String, FunctionSignature>,
    pub handlers: HashMap<String, HandlerSignature>,
    pub imported_handlers: HashSet<String>,
}

pub fn is_result_constructor(name: &str) -> bool {
    name == OK || name == ERR
}

impl Declarations {
    pub fn with_builtins() -> Self {
        let result_constructor = |tag: &str| ConstructorDefinition {
            info: ConstructorInfo {
                type_name: RESULT.to_string(),
                tag: Some(tag.to_string()),
                fields: vec!["value".to_string()],
            },
            field_types: Vec::new(),
        };
        Self {
            types: HashMap::new(),
            constructors: HashMap::from([
                (OK.to_string(), result_constructor(OK)),
                (ERR.to_string(), result_constructor(ERR)),
            ]),
            effects: HashMap::from([(
                CONSOLE.to_string(),
                vec![OperationSignature {
                    name: "print".to_string(),
                    parameters: vec![Type::Text],
                    return_type: Type::Unit,
                }],
            )]),
            functions: HashMap::new(),
            handlers: HashMap::new(),
            imported_handlers: HashSet::new(),
        }
    }

    pub fn effect_exists(&self, name: &str) -> bool {
        name == FAIL || self.effects.contains_key(name)
    }

    pub fn operation_signature(
        &self,
        key: &EffectKey,
        operation: &str,
    ) -> Option<OperationSignature> {
        if key.effect == FAIL {
            return (operation == FAIL_OPERATION).then(|| OperationSignature {
                name: FAIL_OPERATION.to_string(),
                parameters: key.argument.iter().cloned().collect(),
                return_type: Type::Never,
            });
        }
        self.effects
            .get(&key.effect)?
            .iter()
            .find(|signature| signature.name == operation)
            .cloned()
    }

    pub fn operation_names(&self, key: &EffectKey) -> Vec<String> {
        if key.effect == FAIL {
            return vec![FAIL_OPERATION.to_string()];
        }
        self.effects
            .get(&key.effect)
            .map(|operations| {
                operations
                    .iter()
                    .map(|signature| signature.name.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn resolve_type(
        &self,
        expression: &TypeExpression,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Type {
        let name = expression.name.name.as_str();
        let expected_arguments = if name == RESULT { 2 } else { 0 };
        let known = BUILTIN_TYPE_NAMES.contains(&name) || self.types.contains_key(name);
        if !known {
            diagnostics.push(Diagnostic::new(
                format!("unknown type `{name}`"),
                expression.name.span,
            ));
            return Type::Never;
        }
        if expression.arguments.len() != expected_arguments {
            diagnostics.push(Diagnostic::new(
                format!(
                    "type `{name}` expects {expected_arguments} type arguments, found {}",
                    expression.arguments.len()
                ),
                expression.span,
            ));
            return Type::Never;
        }
        let mut arguments = expression
            .arguments
            .iter()
            .map(|argument| self.resolve_type(argument, diagnostics));
        match name {
            "Int" => Type::Int,
            "Bool" => Type::Bool,
            "Text" => Type::Text,
            "Unit" => Type::Unit,
            "Never" => Type::Never,
            RESULT => {
                let value = arguments.next().unwrap_or(Type::Never);
                let error = arguments.next().unwrap_or(Type::Never);
                Type::Result(Box::new(value), Box::new(error))
            }
            _ => Type::Named(name.to_string()),
        }
    }

    pub fn resolve_effect_reference(
        &self,
        reference: &EffectReference,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<EffectKey> {
        let name = reference.name.name.as_str();
        if !self.effect_exists(name) {
            diagnostics.push(Diagnostic::new(
                format!("unknown effect `{name}`"),
                reference.name.span,
            ));
            return None;
        }
        let expected_arguments = usize::from(name == FAIL);
        if reference.arguments.len() != expected_arguments {
            diagnostics.push(Diagnostic::new(
                format!(
                    "effect `{name}` expects {expected_arguments} type arguments, found {}",
                    reference.arguments.len()
                ),
                reference.span,
            ));
            return None;
        }
        let argument = reference
            .arguments
            .first()
            .map(|argument| self.resolve_type(argument, diagnostics));
        Some(EffectKey {
            effect: name.to_string(),
            argument,
        })
    }
}
