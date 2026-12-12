use crate::span::Span;
use crate::syntax::ast::{Declaration, ProvideStatement};

use super::body::{AvailableEffect, BodyChecker, Provider};
use super::calls::Argument;
use super::declarations::{CONSOLE, FAIL, FAIL_TO_RESULT, TERMINAL_HANDLER};
use super::handlers::check_handler;
use super::types::{EffectKey, HandlerKind, ProvideResolution, Type};

struct ResolvedHandler {
    key: EffectKey,
    kind: HandlerKind,
    parameters: Vec<Type>,
    needs: Vec<EffectKey>,
    abort_type: Option<Type>,
}

impl BodyChecker<'_, '_> {
    pub fn push_needs(&mut self, keys: &[EffectKey]) {
        for key in keys {
            self.effects.push(AvailableEffect {
                key: key.clone(),
                provider: Provider::Needs,
            });
        }
    }

    pub fn require_effects(&mut self, keys: &[EffectKey], span: Span) {
        for key in keys {
            self.require_effect(key, span);
        }
    }

    pub fn require_effect(&mut self, key: &EffectKey, span: Span) {
        let key = EffectKey {
            effect: key.effect.clone(),
            argument: key.argument.as_ref().map(|argument| self.resolve(argument)),
        };
        let provider = self.effects.iter_mut().rev().find(|entry| entry.key == key);
        match provider {
            Some(entry) => {
                if let Provider::Provide { used, .. } = &mut entry.provider {
                    *used = true;
                }
            }
            None => self.error(
                format!(
                    "effect `{key}` is not available here; add it to `needs` or provide a handler"
                ),
                span,
            ),
        }
    }

    pub fn release_effects(&mut self, mark: usize, result_type: Type) -> Type {
        let mut block_type = result_type;
        for released in self.effects.split_off(mark) {
            let Provider::Provide {
                span,
                abort_type,
                used,
            } = released.provider
            else {
                continue;
            };
            if !used {
                self.error(
                    format!("unused provide: nothing below needs `{}`", released.key),
                    span,
                );
            }
            if let Some(abort_type) = abort_type {
                if self.resolve(&block_type) == Type::Never {
                    block_type = abort_type;
                } else {
                    self.coerce(&abort_type, &block_type, span);
                }
            }
        }
        block_type
    }

    pub fn check_provide(&mut self, statement: &ProvideStatement) {
        let arguments: Vec<Argument> = self.infer_arguments(&statement.arguments);
        let Some(handler) = self.resolve_handler(statement) else {
            return;
        };
        self.check_arguments(
            &statement.handler.name,
            &handler.parameters,
            &arguments,
            statement.span,
        );
        self.require_effects(&handler.needs, statement.span);
        self.state.provides.insert(
            statement.id,
            ProvideResolution {
                effect: handler.key.clone(),
                handler: handler.kind,
            },
        );
        self.effects.push(AvailableEffect {
            key: handler.key,
            provider: Provider::Provide {
                span: statement.span,
                abort_type: handler.abort_type,
                used: false,
            },
        });
    }

    fn resolve_handler(&mut self, statement: &ProvideStatement) -> Option<ResolvedHandler> {
        let declarations = self.declarations;
        let name = statement.handler.name.as_str();
        let type_argument_count = statement.type_arguments.len();
        if let Some(signature) = declarations.handlers.get(name) {
            self.reject_type_arguments(statement);
            return Some(ResolvedHandler {
                key: signature.effect.clone(),
                kind: HandlerKind::Declared,
                parameters: signature.parameters.clone(),
                needs: signature.needs.clone(),
                abort_type: self.handler_abort_type(name, statement.span),
            });
        }
        if name == FAIL_TO_RESULT {
            if type_argument_count != 1 {
                self.error(
                    format!("`{name}` expects 1 type arguments, found {type_argument_count}"),
                    statement.span,
                );
                return None;
            }
            let error_type = declarations
                .resolve_type(&statement.type_arguments[0], &mut self.state.diagnostics);
            let value_type = self.fresh_variable();
            return Some(ResolvedHandler {
                key: EffectKey {
                    effect: FAIL.to_string(),
                    argument: Some(error_type.clone()),
                },
                kind: HandlerKind::Builtin,
                parameters: Vec::new(),
                needs: Vec::new(),
                abort_type: Some(Type::Result(Box::new(value_type), Box::new(error_type))),
            });
        }
        if name == TERMINAL_HANDLER && declarations.imported_handlers.contains(name) {
            self.reject_type_arguments(statement);
            return Some(ResolvedHandler {
                key: EffectKey {
                    effect: CONSOLE.to_string(),
                    argument: None,
                },
                kind: HandlerKind::Builtin,
                parameters: Vec::new(),
                needs: Vec::new(),
                abort_type: None,
            });
        }
        self.error(format!("unknown handler `{name}`"), statement.handler.span);
        None
    }

    fn reject_type_arguments(&mut self, statement: &ProvideStatement) {
        if !statement.type_arguments.is_empty() {
            self.error(
                format!("`{}` takes no type arguments", statement.handler.name),
                statement.span,
            );
        }
    }

    fn handler_abort_type(&mut self, name: &str, span: Span) -> Option<Type> {
        if self.state.handlers_in_progress.contains(name) {
            self.error(
                format!("handler `{name}` provides itself, directly or through other handlers; recursive handlers are not supported"),
                span,
            );
            return None;
        }
        if !self.state.handler_abort_types.contains_key(name) {
            let program = self.program;
            let handler = program
                .declarations
                .iter()
                .find_map(|declaration| match declaration {
                    Declaration::Handler(handler) if handler.name.name == name => Some(handler),
                    _ => None,
                });
            if let Some(handler) = handler {
                check_handler(program, self.declarations, &mut *self.state, handler);
            }
        }
        let abort_type = self
            .state
            .handler_abort_types
            .get(name)
            .cloned()
            .flatten()?;
        Some(self.state.substitution.instantiate(&abort_type))
    }
}
