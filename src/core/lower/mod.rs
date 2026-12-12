mod body;
mod callable;
mod expression;
mod patterns;
mod types;
mod witness;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet, VecDeque};

use crate::check::program::CheckedProgram;
use crate::check::types::{Type, TypeNames, TypeParameterId};
use crate::core::ir;
use crate::resolve::DefinitionId;
use crate::syntax::ast::NodeId;

pub fn lower(checked: &CheckedProgram) -> ir::Program {
    let mut lowerer = Lowerer::new(checked);
    let entry = lowerer.request_function(checked.program.main);
    lowerer.run();
    ir::Program {
        functions: collect(lowerer.functions),
        handlers: collect(lowerer.handlers),
        machines: collect(lowerer.machines),
        entry,
    }
}

fn collect<T>(slots: Vec<Option<T>>) -> Vec<T> {
    slots
        .into_iter()
        .map(|slot| slot.expect("every requested definition is built"))
        .collect()
}

pub(super) enum Work {
    Function(DefinitionId, ir::FunctionId),
    Handler(DefinitionId, ir::HandlerId),
    Machine(DefinitionId, ir::MachineId),
}

#[derive(Default, Clone)]
pub(super) struct WitnessLocals {
    pub type_name: Option<ir::Local>,
    pub printer: Option<ir::Local>,
    pub comparator: Option<ir::Local>,
    pub number: Option<ir::Local>,
}

#[derive(Default)]
pub(super) struct CallableState {
    pub evidence: Option<ir::LocalId>,
    pub witnesses: HashMap<TypeParameterId, WitnessLocals>,
    pub marker: Option<ir::LocalId>,
    pub tail_definition: Option<DefinitionId>,
    pub tail_witnesses: Vec<ir::Witness>,
    pub loops: bool,
}

pub(super) struct LambdaScope {
    pub defined: HashSet<ir::LocalId>,
    pub captures: Vec<ir::LocalId>,
}

pub(super) struct Lowerer<'a> {
    checked: &'a CheckedProgram,
    next_local: u32,
    functions: Vec<Option<ir::Function>>,
    handlers: Vec<Option<ir::Handler>>,
    machines: Vec<Option<ir::Machine>>,
    function_ids: HashMap<DefinitionId, ir::FunctionId>,
    handler_ids: HashMap<DefinitionId, ir::HandlerId>,
    machine_ids: HashMap<DefinitionId, ir::MachineId>,
    work: VecDeque<Work>,
    scopes: Vec<HashMap<NodeId, ir::Atom>>,
    callable: CallableState,
    lambdas: Vec<LambdaScope>,
}

impl<'a> Lowerer<'a> {
    fn new(checked: &'a CheckedProgram) -> Self {
        Self {
            checked,
            next_local: 0,
            functions: Vec::new(),
            handlers: Vec::new(),
            machines: Vec::new(),
            function_ids: HashMap::new(),
            handler_ids: HashMap::new(),
            machine_ids: HashMap::new(),
            work: VecDeque::new(),
            scopes: Vec::new(),
            callable: CallableState::default(),
            lambdas: Vec::new(),
        }
    }

    pub(super) fn names(&self) -> TypeNames<'a> {
        self.checked.names()
    }

    pub(super) fn new_local(&mut self, name: impl Into<String>, value_type: Type) -> ir::Local {
        let local = ir::Local {
            id: ir::LocalId(self.next_local),
            name: name.into(),
            value_type,
        };
        self.next_local += 1;
        if let Some(scope) = self.lambdas.last_mut() {
            scope.defined.insert(local.id);
        }
        local
    }

    pub(super) fn use_local(&mut self, id: ir::LocalId) {
        for scope in self.lambdas.iter_mut().rev() {
            if scope.defined.contains(&id) {
                break;
            }
            if !scope.captures.contains(&id) {
                scope.captures.push(id);
            }
        }
    }

    pub(super) fn let_temp(
        &mut self,
        out: &mut Vec<ir::Statement>,
        name: &str,
        value_type: Type,
        value: ir::Value,
    ) -> ir::Atom {
        let local = self.new_local(name, value_type);
        let id = local.id;
        out.push(ir::Statement::Let { local, value });
        ir::Atom::Local(id)
    }

    pub(super) fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub(super) fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub(super) fn bind_name(&mut self, binder: NodeId, atom: ir::Atom) {
        self.scopes
            .last_mut()
            .expect("every binding sits in a scope")
            .insert(binder, atom);
    }

    pub(super) fn binding_atom(&mut self, binder: NodeId) -> ir::Atom {
        let atom = self
            .scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(&binder).cloned())
            .expect("every binding is in scope at its uses");
        if let ir::Atom::Local(id) = &atom {
            self.use_local(*id);
        }
        atom
    }

    pub(super) fn request_function(&mut self, definition: DefinitionId) -> ir::FunctionId {
        if let Some(id) = self.function_ids.get(&definition) {
            return *id;
        }
        let id = ir::FunctionId(self.functions.len() as u32);
        self.function_ids.insert(definition, id);
        self.functions.push(None);
        self.work.push_back(Work::Function(definition, id));
        id
    }

    pub(super) fn request_handler(&mut self, definition: DefinitionId) -> ir::HandlerId {
        if let Some(id) = self.handler_ids.get(&definition) {
            return *id;
        }
        let id = ir::HandlerId(self.handlers.len() as u32);
        self.handler_ids.insert(definition, id);
        self.handlers.push(None);
        self.work.push_back(Work::Handler(definition, id));
        id
    }

    pub(super) fn request_machine(&mut self, definition: DefinitionId) -> ir::MachineId {
        if let Some(id) = self.machine_ids.get(&definition) {
            return *id;
        }
        let id = ir::MachineId(self.machines.len() as u32);
        self.machine_ids.insert(definition, id);
        self.machines.push(None);
        self.work.push_back(Work::Machine(definition, id));
        id
    }

    pub(super) fn take_callable(&mut self) -> CallableState {
        std::mem::take(&mut self.callable)
    }

    pub(super) fn restore_callable(&mut self, state: CallableState) {
        self.callable = state;
    }
}
