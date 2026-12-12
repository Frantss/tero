use crate::span::Span;
use crate::syntax::ast::{Callee, Expression, Identifier, NodeId};

use super::body::BodyChecker;
use super::declarations::{ERR, FAIL, is_result_constructor};
use super::inference::free_variables;
use super::types::{EffectKey, Type};

pub struct Argument {
    pub value_type: Type,
    pub span: Span,
}

impl BodyChecker<'_, '_> {
    pub fn infer_arguments(&mut self, arguments: &[Expression]) -> Vec<Argument> {
        arguments
            .iter()
            .map(|argument| Argument {
                value_type: self.infer_expression(argument),
                span: argument.span,
            })
            .collect()
    }

    pub fn check_arguments(
        &mut self,
        name: &str,
        parameters: &[Type],
        arguments: &[Argument],
        span: Span,
    ) {
        if parameters.len() != arguments.len() {
            self.error(
                format!(
                    "`{name}` expects {} arguments, found {}",
                    parameters.len(),
                    arguments.len()
                ),
                span,
            );
            return;
        }
        for (parameter, argument) in parameters.iter().zip(arguments) {
            self.coerce(parameter, &argument.value_type, argument.span);
        }
    }

    pub fn apply_callee(
        &mut self,
        callee: &Callee,
        node: NodeId,
        span: Span,
        arguments: Vec<Argument>,
    ) -> Type {
        match callee {
            Callee::Function(name) => self.apply_function(name, span, &arguments),
            Callee::Operation { effect, operation } => {
                self.apply_operation(effect, operation, node, span, &arguments)
            }
            Callee::Constructor(name) => self.apply_result_constructor(name, span, arguments),
        }
    }

    fn apply_function(&mut self, name: &Identifier, span: Span, arguments: &[Argument]) -> Type {
        let declarations = self.declarations;
        let Some(signature) = declarations.functions.get(&name.name) else {
            self.error(format!("unknown function `{}`", name.name), name.span);
            return Type::Never;
        };
        self.check_arguments(&name.name, &signature.parameters, arguments, span);
        self.require_effects(&signature.needs, span);
        signature.return_type.clone()
    }

    fn apply_operation(
        &mut self,
        effect: &Identifier,
        operation: &Identifier,
        node: NodeId,
        span: Span,
        arguments: &[Argument],
    ) -> Type {
        let declarations = self.declarations;
        if !declarations.effect_exists(&effect.name) {
            self.error(format!("unknown effect `{}`", effect.name), effect.span);
            return Type::Never;
        }
        let argument = if effect.name == FAIL {
            let Some(first) = arguments.first() else {
                self.error(
                    format!(
                        "`{}.{}` expects 1 arguments, found 0",
                        effect.name, operation.name
                    ),
                    span,
                );
                return Type::Never;
            };
            let error_type = first.value_type.clone();
            self.settle_fail_argument(&error_type);
            Some(self.resolve(&error_type))
        } else {
            None
        };
        let key = EffectKey {
            effect: effect.name.clone(),
            argument,
        };
        let Some(signature) = declarations.operation_signature(&key, &operation.name) else {
            self.error(
                format!(
                    "effect `{}` has no operation `{}`",
                    effect.name, operation.name
                ),
                operation.span,
            );
            return Type::Never;
        };
        let label = format!("{}.{}", effect.name, operation.name);
        self.check_arguments(&label, &signature.parameters, arguments, span);
        self.require_effect(&key, span);
        self.state.operations.insert(node, key);
        signature.return_type
    }

    fn settle_fail_argument(&mut self, error_type: &Type) {
        if free_variables(&self.resolve(error_type)).is_empty() {
            return;
        }
        let candidates: Vec<Type> = self
            .effects
            .iter()
            .rev()
            .filter(|available| available.key.effect == FAIL)
            .filter_map(|available| available.key.argument.clone())
            .collect();
        for candidate in candidates {
            if self
                .state
                .substitution
                .unify_or_restore(&candidate, error_type)
            {
                return;
            }
        }
    }

    fn apply_result_constructor(
        &mut self,
        name: &Identifier,
        span: Span,
        arguments: Vec<Argument>,
    ) -> Type {
        if !is_result_constructor(&name.name) {
            self.error(format!("unknown constructor `{}`", name.name), name.span);
            return Type::Never;
        }
        let [argument] = arguments.as_slice() else {
            self.error(
                format!(
                    "`{}` expects 1 arguments, found {}",
                    name.name,
                    arguments.len()
                ),
                span,
            );
            return Type::Never;
        };
        let other = self.fresh_variable();
        let (value, error) = if name.name == ERR {
            (other, argument.value_type.clone())
        } else {
            (argument.value_type.clone(), other)
        };
        Type::Result(Box::new(value), Box::new(error))
    }
}
