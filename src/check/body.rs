use std::collections::{HashMap, HashSet};

use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::syntax::ast::{NodeId, Parameter, Program};

use super::declarations::Declarations;
use super::inference::{Substitution, free_variables, replace_variables_with_never};
use super::naming::{Case, violation};
use super::types::{EffectKey, ProvideResolution, Type};

#[derive(Default)]
pub struct State {
    pub substitution: Substitution,
    pub diagnostics: Vec<Diagnostic>,
    pub types: HashMap<NodeId, Type>,
    pub resolved_names: HashMap<NodeId, NodeId>,
    pub operations: HashMap<NodeId, EffectKey>,
    pub provides: HashMap<NodeId, ProvideResolution>,
    pub handler_abort_types: HashMap<String, Option<Type>>,
    pub handlers_in_progress: HashSet<String>,
}

struct LocalVariable {
    name: String,
    binder: NodeId,
    value_type: Type,
}

pub enum Provider {
    Needs,
    Provide {
        span: Span,
        abort_type: Option<Type>,
        used: bool,
    },
}

pub struct AvailableEffect {
    pub key: EffectKey,
    pub provider: Provider,
}

pub struct BodyChecker<'a, 'b> {
    pub program: &'a Program,
    pub declarations: &'a Declarations,
    pub state: &'b mut State,
    pub effects: Vec<AvailableEffect>,
    pub handler_abort: Option<Option<Type>>,
    locals: Vec<LocalVariable>,
    recorded: Vec<(NodeId, Span)>,
}

impl<'a, 'b> BodyChecker<'a, 'b> {
    pub fn new(program: &'a Program, declarations: &'a Declarations, state: &'b mut State) -> Self {
        Self {
            program,
            declarations,
            state,
            effects: Vec::new(),
            handler_abort: None,
            locals: Vec::new(),
            recorded: Vec::new(),
        }
    }

    pub fn error(&mut self, message: impl Into<String>, span: Span) {
        self.state.diagnostics.push(Diagnostic::new(message, span));
    }

    pub fn fresh_variable(&mut self) -> Type {
        self.state.substitution.fresh()
    }

    pub fn resolve(&self, value_type: &Type) -> Type {
        self.state.substitution.resolve(value_type)
    }

    pub fn coerce(&mut self, expected: &Type, found: &Type, span: Span) {
        let found_resolved = self.resolve(found);
        if found_resolved == Type::Never {
            return;
        }
        let expected_resolved = self.resolve(expected);
        if !self.state.substitution.unify(expected, &found_resolved) {
            self.error(
                format!("type mismatch: expected {expected_resolved}, found {found_resolved}"),
                span,
            );
        }
    }

    pub fn record_type(&mut self, node: NodeId, span: Span, value_type: Type) {
        self.state.types.insert(node, value_type);
        self.recorded.push((node, span));
    }

    pub fn locals_mark(&self) -> usize {
        self.locals.len()
    }

    pub fn release_locals(&mut self, mark: usize) {
        self.locals.truncate(mark);
    }

    pub fn declare_local(
        &mut self,
        name: &str,
        span: Span,
        binder: NodeId,
        value_type: Type,
        kind: &str,
    ) {
        if let Some(message) = violation(kind, name, Case::Snake) {
            self.error(message, span);
        }
        if self.locals.iter().any(|local| local.name == name) {
            self.error(format!("`{name}` is already defined"), span);
            return;
        }
        self.locals.push(LocalVariable {
            name: name.to_string(),
            binder,
            value_type,
        });
    }

    pub fn declare_parameters(&mut self, parameters: &[Parameter], types: &[Type]) {
        for (parameter, parameter_type) in parameters.iter().zip(types) {
            self.record_type(parameter.id, parameter.span, parameter_type.clone());
            self.declare_local(
                &parameter.name.name,
                parameter.name.span,
                parameter.id,
                parameter_type.clone(),
                "parameter",
            );
        }
    }

    pub fn lookup_local(&self, name: &str) -> Option<(NodeId, Type)> {
        self.locals
            .iter()
            .rev()
            .find(|local| local.name == name)
            .map(|local| (local.binder, local.value_type.clone()))
    }

    pub fn finish(self, generalized: &HashSet<u32>) {
        let mut reported = false;
        for (node, span) in self.recorded {
            let resolved = self.state.substitution.resolve(&self.state.types[&node]);
            if free_variables(&resolved)
                .iter()
                .any(|variable| !generalized.contains(variable))
            {
                if !reported {
                    self.state.diagnostics.push(Diagnostic::new(
                        "cannot infer the type of this expression",
                        span,
                    ));
                    reported = true;
                }
                continue;
            }
            self.state
                .types
                .insert(node, replace_variables_with_never(&resolved, generalized));
        }
    }
}
