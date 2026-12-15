use std::collections::{HashMap, HashSet};

use tero_ast::NodeId;
use tero_core::{
    Callee, CapabilityId, FailAction, Function, FunctionId, HandlerKind, LocalId, MachineOperation,
    Operand, Program, Stmt, SuiteId, TypeId, TypeKind, host_operation_waits,
};
use tero_library::HostCapability;

use crate::finish::{NodeVisit, walk_function};

pub struct ClosureFacts {
    pub node: NodeId,
    pub signature: String,
}

#[derive(Default)]
pub struct Facts {
    pub nodes: HashSet<NodeId>,
    pub signatures: HashSet<String>,
}

#[derive(Clone, Copy)]
enum Origin {
    Closure(FunctionId),
    Parameter(usize),
}

fn origins(function: &Function, types: &[tero_core::TypeDef]) -> HashMap<LocalId, Origin> {
    let mut map = HashMap::new();
    let mut position = 0;
    for param in &function.params {
        let ty = function.locals[param.0 as usize].ty;
        if matches!(types[ty.0 as usize].kind, TypeKind::Function { .. }) {
            map.insert(*param, Origin::Parameter(position));
            position += 1;
        }
    }
    fn walk(block: &tero_core::Block, map: &mut HashMap<LocalId, Origin>) {
        for statement in &block.statements {
            if let Stmt::Let { local, value, .. } = statement {
                if let tero_core::Expr::Closure { function, .. } = value {
                    map.insert(*local, Origin::Closure(*function));
                }
                nested(value, map);
            } else if let Stmt::Do { value, .. } = statement {
                nested(value, map);
            }
        }
        if let tero_core::BlockEnd::Yield(expr) = &block.end {
            nested(expr, map);
        }
    }
    fn nested(expr: &tero_core::Expr, map: &mut HashMap<LocalId, Origin>) {
        match expr {
            tero_core::Expr::Switch(switch) => {
                for case in &switch.cases {
                    walk(&case.body, map);
                }
                if let Some(default) = &switch.default {
                    walk(default, map);
                }
            }
            tero_core::Expr::If {
                then, otherwise, ..
            } => {
                walk(then, map);
                walk(otherwise, map);
            }
            tero_core::Expr::Block(block) => walk(block, map),
            tero_core::Expr::With(with) => walk(&with.body, map),
            tero_core::Expr::Catch(catch) => walk(&catch.body, map),
            tero_core::Expr::Undecided { operation, .. } => nested(operation, map),
            _ => {}
        }
    }
    walk(&function.body, &mut map);
    map
}

struct State<'p> {
    suspends: Vec<bool>,
    native_tasks: bool,
    signature_of_type: &'p HashMap<TypeId, String>,
    suspending_signatures: HashSet<String>,
    handler_suspends: Vec<bool>,
    suite_cases: Vec<Vec<FunctionId>>,
    operation_slots: HashMap<(CapabilityId, u32), Vec<FunctionId>>,
}

struct Evaluate<'s, 'p> {
    state: &'s State<'p>,
    function: &'s Function,
    origins: HashMap<LocalId, Origin>,
    types: &'s [tero_core::TypeDef],
    capabilities: &'s [tero_core::Capability],
    any: bool,
    apply: bool,
}

impl Evaluate<'_, '_> {
    fn operand_waits(&self, operand: &Operand) -> bool {
        let Operand::Local { local, .. } = operand else {
            return false;
        };
        match self.origins.get(local) {
            Some(Origin::Closure(function)) => self.state.suspends[function.0 as usize],
            Some(Origin::Parameter(position)) => self
                .function
                .instance
                .callback_suspends
                .get(*position)
                .copied()
                .unwrap_or(true),
            None => {
                let ty = self.function.locals[local.0 as usize].ty;
                self.state
                    .signature_of_type
                    .get(&ty)
                    .is_some_and(|signature| self.state.suspending_signatures.contains(signature))
            }
        }
    }

    fn call_waits(&self, call: &tero_core::Call) -> bool {
        match &call.callee {
            Callee::Function(function) => self.state.suspends[function.0 as usize],
            Callee::Intrinsic(_) => call.args.iter().any(|argument| {
                matches!(argument, Operand::Local { local, .. }
                    if matches!(self.types[self.function.locals[local.0 as usize].ty.0 as usize].kind, TypeKind::Function { .. }))
                    && self.operand_waits(argument)
            }),
            Callee::Closure(operand) => self.operand_waits(operand),
            Callee::Operation { .. } | Callee::Machine { .. } if self.state.native_tasks => true,
            Callee::Operation {
                capability,
                operation,
                ..
            } => {
                let capability_def = &self.capabilities[capability.0 as usize];
                if let Some(host) = capability_def.host
                    && host_operation_waits(host, &capability_def.operations[*operation as usize].name)
                {
                    return true;
                }
                self.state
                    .operation_slots
                    .get(&(*capability, *operation))
                    .is_some_and(|functions| {
                        functions
                            .iter()
                            .any(|function| self.state.suspends[function.0 as usize])
                    })
            }
            Callee::Machine { operation, .. } => matches!(
                operation,
                MachineOperation::Wait | MachineOperation::Snapshot | MachineOperation::Done
            ),
        }
    }
}

impl NodeVisit for Evaluate<'_, '_> {
    fn call(&mut self, call: &mut tero_core::Call) {
        let waits = self.call_waits(call);
        self.any |= waits;
        if self.apply {
            call.suspends = waits;
        }
    }

    fn with(&mut self, with: &mut tero_core::With) {
        let waits = self.state.handler_suspends[with.handler.0 as usize];
        self.any |= waits;
        if self.apply {
            with.suspends = waits;
        }
    }

    fn check(&mut self, suite: SuiteId) {
        self.any |= self.state.suite_cases[suite.0 as usize]
            .iter()
            .any(|case| self.state.suspends[case.0 as usize]);
    }

    fn map(&mut self, action: &mut FailAction) {
        if let FailAction::Map {
            mapper, suspends, ..
        } = action
        {
            let waits = self.state.suspends[mapper.0 as usize];
            self.any |= waits;
            if self.apply {
                *suspends = waits;
            }
        }
    }
}

pub fn apply(
    program: &mut Program,
    closures: &HashMap<FunctionId, ClosureFacts>,
    signature_of_type: &HashMap<TypeId, String>,
) -> Facts {
    let count = program.functions.len();
    let mut operation_slots: HashMap<(CapabilityId, u32), Vec<FunctionId>> = HashMap::new();
    for handler in &program.handlers {
        if let HandlerKind::Defined { operations, .. } = &handler.kind {
            for (slot, function) in operations.iter().enumerate() {
                operation_slots
                    .entry((handler.capability, slot as u32))
                    .or_default()
                    .push(*function);
            }
        }
    }
    let mut state = State {
        suspends: vec![false; count],
        native_tasks: program
            .handlers
            .iter()
            .any(|handler| matches!(handler.kind, HandlerKind::Host(HostCapability::Tasks))),
        signature_of_type,
        suspending_signatures: HashSet::new(),
        handler_suspends: vec![false; program.handlers.len()],
        suite_cases: program
            .suites
            .iter()
            .map(|suite| suite.cases.iter().map(|case| case.function).collect())
            .collect(),
        operation_slots,
    };
    let types = program.types.clone();
    let capabilities = program.capabilities.clone();
    loop {
        let mut changed = false;
        for (index, handler) in program.handlers.iter().enumerate() {
            let waits = match &handler.kind {
                HandlerKind::Defined { setup, cleanup, .. } => {
                    state.suspends[setup.0 as usize]
                        || cleanup.is_some_and(|c| state.suspends[c.0 as usize])
                }
                HandlerKind::Host(_) => false,
                HandlerKind::MachineRun(_) => true,
            };
            if waits && !state.handler_suspends[index] {
                state.handler_suspends[index] = true;
                changed = true;
            }
        }
        for index in 0..count {
            if state.suspends[index] {
                continue;
            }
            let mut function = program.functions[index].clone();
            let mut evaluate = Evaluate {
                state: &state,
                function: &program.functions[index],
                origins: origins(&program.functions[index], &types),
                types: &types,
                capabilities: &capabilities,
                any: false,
                apply: false,
            };
            walk_function(&mut function, &mut evaluate);
            if evaluate.any {
                state.suspends[index] = true;
                changed = true;
            }
        }
        for (function, facts) in closures {
            if state.suspends[function.0 as usize] {
                changed |= state.suspending_signatures.insert(facts.signature.clone());
            }
        }
        if !changed {
            break;
        }
    }
    for index in 0..count {
        let snapshot = program.functions[index].clone();
        let mut evaluate = Evaluate {
            state: &state,
            function: &snapshot,
            origins: origins(&snapshot, &types),
            types: &types,
            capabilities: &capabilities,
            any: false,
            apply: true,
        };
        walk_function(&mut program.functions[index], &mut evaluate);
        program.functions[index].suspends = state.suspends[index];
    }
    let mut facts = Facts::default();
    for (function, closure) in closures {
        if state.suspends[function.0 as usize] {
            facts.nodes.insert(closure.node);
            facts.signatures.insert(closure.signature.clone());
        }
    }
    facts
}
