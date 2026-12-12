use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::check::program::Environment;
use crate::check::types::TypeNames;
use crate::resolve::{DefinitionId, DefinitionKind, ResolvedProgram};
use crate::span::Span;
use crate::syntax::ast::{Callee, NodeId};

use super::facts::{self, Facts};

#[derive(Debug, Clone)]
pub(crate) struct ApplicationSummary {
    pub name: String,
    pub arguments: String,
    pub group: bool,
}

impl ApplicationSummary {
    pub(crate) fn call_text(&self) -> String {
        format!("{}({})", self.name, self.arguments)
    }

    pub(crate) fn group_text(&self) -> String {
        format!("{}(...)", self.name)
    }
}

#[derive(Debug)]
pub(crate) struct Naming {
    program: ResolvedProgram,
    environment: Environment,
    applications: HashMap<NodeId, ApplicationSummary>,
    operations: HashMap<Span, String>,
}

thread_local! {
    static NAMING: RefCell<Option<Rc<Naming>>> = const { RefCell::new(None) };
}

pub(crate) fn publish(program: &ResolvedProgram, environment: &Environment, facts: &Facts<'_>) {
    let naming = Rc::new(Naming {
        program: program.clone(),
        environment: environment.clone(),
        applications: summaries(program, facts),
        operations: operation_names(facts),
    });
    NAMING.with(|slot| *slot.borrow_mut() = Some(naming));
}

fn summaries(program: &ResolvedProgram, facts: &Facts) -> HashMap<NodeId, ApplicationSummary> {
    let mut summaries = HashMap::new();
    for site in &facts.applications {
        let group = site
            .file
            .scope
            .values
            .get(&site.application.handler.name)
            .is_some_and(|definition| {
                matches!(
                    program.definition(*definition).kind,
                    DefinitionKind::HandlerGroup(_)
                )
            });
        summaries.insert(
            site.application.id,
            ApplicationSummary {
                name: site.application.handler.name.clone(),
                arguments: facts::application_arguments_text(program, site.application),
                group,
            },
        );
    }
    summaries
}

fn operation_names(facts: &Facts) -> HashMap<Span, String> {
    let mut operations = HashMap::new();
    for call in &facts.calls {
        if let Callee::Qualified { name, .. } = call.callee {
            for span in &call.spans {
                operations.insert(*span, name.name.clone());
            }
        }
    }
    operations
}

pub(crate) fn current() -> Option<Rc<Naming>> {
    NAMING.with(|slot| slot.borrow().clone())
}

impl Naming {
    pub(crate) fn names(&self) -> TypeNames<'_> {
        self.environment.names(&self.program)
    }

    pub(crate) fn application(&self, application: NodeId) -> Option<&ApplicationSummary> {
        self.applications.get(&application)
    }

    pub(crate) fn operation(&self, span: Span) -> Option<&String> {
        self.operations.get(&span)
    }

    pub(crate) fn definition_name(&self, definition: DefinitionId) -> String {
        self.program.definition(definition).name.clone()
    }

    pub(crate) fn type_parameter_count(&self, definition: DefinitionId) -> usize {
        self.environment
            .effects
            .get(&definition)
            .map(|info| info.type_parameters.len())
            .unwrap_or(0)
    }
}
