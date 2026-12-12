use std::collections::HashSet;

use crate::core::ir;
use crate::resolve::{DefinitionId, DefinitionKind};
use crate::syntax::ast::{self, NodeId};

use super::types::{effects_present, function_waits, lambda_waits};
use super::{LambdaScope, Lowerer, Work};

impl<'a> Lowerer<'a> {
    pub(super) fn run(&mut self) {
        while let Some(work) = self.work.pop_front() {
            match work {
                Work::Function(definition, id) => self.build_function(definition, id),
                Work::Handler(definition, id) => self.build_handler(definition, id),
                Work::Machine(definition, id) => self.build_machine(definition, id),
            }
        }
    }

    fn build_function(&mut self, definition: DefinitionId, id: ir::FunctionId) {
        let checked = self.checked;
        let declaration = function_declaration(checked, definition);
        let signature = checked
            .environment
            .functions
            .get(&definition)
            .expect("every function is in the environment");
        let waits = function_waits(checked, definition);
        let saved = self.take_callable();
        self.push_scope();
        let evidence = if waits {
            Some(self.new_local("evidence", crate::check::types::Type::Unit))
        } else {
            None
        };
        self.callable.evidence = evidence.as_ref().map(|local| local.id);
        let (witnesses, witness_values, map) = self.build_witnesses(&signature.type_parameters);
        self.callable.witnesses = map;
        self.callable.tail_definition = Some(definition);
        self.callable.tail_witnesses = witness_values;
        let mut preamble = Vec::new();
        let parameters = self.bind_parameters(&declaration.parameters, &mut preamble);
        let body = declaration
            .body
            .as_ref()
            .expect("only functions with a body are requested");
        let mut body = self.lower_block(body, true);
        if !preamble.is_empty() {
            preamble.append(&mut body.statements);
            body.statements = preamble;
        }
        let loops = self.callable.loops;
        self.functions[id.0 as usize] = Some(ir::Function {
            id,
            name: checked.program.definition(definition).name.clone(),
            waits,
            evidence,
            witnesses,
            parameters,
            body,
            loops,
        });
        self.pop_scope();
        self.restore_callable(saved);
    }

    fn build_handler(&mut self, definition: DefinitionId, id: ir::HandlerId) {
        let checked = self.checked;
        let declaration = handler_declaration(checked, definition);
        let body = declaration
            .body
            .as_ref()
            .expect("only handlers with a body are requested");
        let signature = checked
            .environment
            .handlers
            .get(&definition)
            .expect("every handler is in the environment");
        let saved = self.take_callable();
        self.push_scope();
        let evidence = self.new_local("evidence", crate::check::types::Type::Unit);
        self.callable.evidence = Some(evidence.id);
        let (witnesses, _values, map) = self.build_witnesses(&signature.type_parameters);
        self.callable.witnesses = map;
        let marker = signature
            .aborts
            .then(|| self.new_local("abort_marker", crate::check::types::Type::Unit));
        self.callable.marker = marker.as_ref().map(|local| local.id);
        let mut setup = Vec::new();
        let parameters = self.bind_parameters(&declaration.parameters, &mut setup);
        for statement in &body.setup {
            self.lower_let(statement, &mut setup);
        }
        let operations = self.lower_operations(signature.provides.effect, &body.operations);
        let finally = body
            .finally
            .as_ref()
            .map(|finally| self.lower_block(&finally.body, false));
        self.handlers[id.0 as usize] = Some(ir::Handler {
            id,
            name: checked.program.definition(definition).name.clone(),
            evidence,
            marker,
            witnesses,
            parameters,
            setup,
            operations,
            finally,
        });
        self.pop_scope();
        self.restore_callable(saved);
    }

    fn lower_operations(
        &mut self,
        effect: DefinitionId,
        implementations: &'a [ast::OperationImplementation],
    ) -> Vec<ir::Operation> {
        let signatures = self
            .checked
            .environment
            .effects
            .get(&effect)
            .expect("every effect is in the environment")
            .operations
            .clone();
        signatures
            .iter()
            .map(|signature| {
                let implementation = implementations
                    .iter()
                    .find(|implementation| implementation.name.name == signature.name)
                    .expect("the checker requires every operation");
                self.push_scope();
                let mut preamble = Vec::new();
                let parameters = self.bind_patterns(&implementation.parameters, &mut preamble);
                let mut body = self.lower_block(&implementation.body, false);
                if !preamble.is_empty() {
                    preamble.append(&mut body.statements);
                    body.statements = preamble;
                }
                self.pop_scope();
                ir::Operation {
                    name: signature.name.clone(),
                    parameters,
                    body,
                }
            })
            .collect()
    }

    fn build_machine(&mut self, definition: DefinitionId, id: ir::MachineId) {
        let checked = self.checked;
        let declaration = machine_declaration(checked, definition);
        let signature = checked
            .environment
            .machines
            .get(&definition)
            .expect("every machine is in the environment");
        let saved = self.take_callable();
        self.push_scope();
        let evidence = self.new_local("evidence", crate::check::types::Type::Unit);
        self.callable.evidence = Some(evidence.id);
        let (witnesses, _values, map) = self.build_witnesses(&signature.type_parameters);
        self.callable.witnesses = map;
        let parameters = declaration
            .parameters
            .iter()
            .map(|parameter| match &parameter.pattern.kind {
                ast::PatternKind::Binding(identifier) => {
                    self.new_local(identifier.name.clone(), self.type_of(parameter.id))
                }
                _ => self.new_local("value", self.type_of(parameter.id)),
            })
            .collect::<Vec<_>>();

        self.push_scope();
        let mut initial_statements = Vec::new();
        for (parameter, local) in declaration.parameters.iter().zip(parameters.iter()) {
            self.bind_pattern_atom(
                &parameter.pattern,
                ir::Atom::Local(local.id),
                &mut initial_statements,
            );
        }
        self.bind_patterns(&declaration.initial.parameters, &mut initial_statements);
        let initial = self.lower_block_with(&declaration.initial.body, false, initial_statements);
        self.pop_scope();

        self.push_scope();
        let mut transition_statements = Vec::new();
        for (parameter, local) in declaration.parameters.iter().zip(parameters.iter()) {
            self.bind_pattern_atom(
                &parameter.pattern,
                ir::Atom::Local(local.id),
                &mut transition_statements,
            );
        }
        let transition_parameters = self.bind_patterns(
            &declaration.transition.parameters,
            &mut transition_statements,
        );
        let transition =
            self.lower_block_with(&declaration.transition.body, false, transition_statements);
        let state = transition_parameters
            .first()
            .cloned()
            .expect("a transition takes the state");
        let event = transition_parameters
            .get(1)
            .cloned()
            .expect("a transition takes the event");
        self.pop_scope();

        self.machines[id.0 as usize] = Some(ir::Machine {
            id,
            name: checked.program.definition(definition).name.clone(),
            evidence,
            witnesses,
            parameters,
            initial,
            state,
            event,
            transition,
        });
        self.pop_scope();
        self.restore_callable(saved);
    }

    fn lower_block_with(
        &mut self,
        block: &'a ast::Block,
        tail: bool,
        preamble: Vec<ir::Statement>,
    ) -> ir::Block {
        let mut lowered = self.lower_block(block, tail);
        if !preamble.is_empty() {
            let mut statements = preamble;
            statements.append(&mut lowered.statements);
            lowered.statements = statements;
        }
        lowered
    }

    pub(super) fn bind_parameters(
        &mut self,
        parameters: &'a [ast::Parameter],
        preamble: &mut Vec<ir::Statement>,
    ) -> Vec<ir::Local> {
        let mut locals = Vec::new();
        for parameter in parameters {
            match &parameter.pattern.kind {
                ast::PatternKind::Binding(identifier) => {
                    let local = self.new_local(identifier.name.clone(), self.type_of(parameter.id));
                    self.bind_name(parameter.pattern.id, ir::Atom::Local(local.id));
                    locals.push(local);
                }
                _ => {
                    let local = self.new_local("value", self.type_of(parameter.id));
                    self.bind_irrefutable(&parameter.pattern, ir::Atom::Local(local.id), preamble);
                    locals.push(local);
                }
            }
        }
        locals
    }

    pub(super) fn bind_patterns(
        &mut self,
        patterns: &'a [ast::Pattern],
        preamble: &mut Vec<ir::Statement>,
    ) -> Vec<ir::Local> {
        let mut locals = Vec::new();
        for pattern in patterns {
            match &pattern.kind {
                ast::PatternKind::Binding(identifier) => {
                    let local = self.new_local(identifier.name.clone(), self.type_of(pattern.id));
                    self.bind_name(pattern.id, ir::Atom::Local(local.id));
                    locals.push(local);
                }
                _ => {
                    let local = self.new_local("value", self.type_of(pattern.id));
                    self.bind_irrefutable(pattern, ir::Atom::Local(local.id), preamble);
                    locals.push(local);
                }
            }
        }
        locals
    }

    pub(super) fn lower_lambda(
        &mut self,
        expression: &'a ast::Expression,
        lambda: &'a ast::Lambda,
    ) -> ir::Value {
        let checked = self.checked;
        let waits = lambda_waits(checked, expression.id, lambda);
        let saved = self.take_callable();
        self.callable.tail_definition = None;
        self.callable.marker = None;
        self.lambdas.push(LambdaScope {
            defined: HashSet::new(),
            captures: Vec::new(),
        });
        let evidence = if waits {
            Some(self.new_local("evidence", crate::check::types::Type::Unit))
        } else {
            None
        };
        self.callable.evidence = evidence.as_ref().map(|local| local.id);
        self.push_scope();
        let mut preamble = Vec::new();
        let parameters = self.bind_patterns(&lambda.parameters, &mut preamble);
        let mut body = match &lambda.body {
            ast::Body::Block(block) => self.lower_block(block, false),
            ast::Body::Expression(expression) => {
                let mut statements = Vec::new();
                let result = self.lower_atom(expression, &mut statements, false);
                ir::Block { statements, result }
            }
        };
        if !preamble.is_empty() {
            preamble.append(&mut body.statements);
            body.statements = preamble;
        }
        self.pop_scope();
        let scope = self.lambdas.pop().expect("a lambda has its scope");
        self.restore_callable(saved);
        ir::Value::Lambda(Box::new(ir::Lambda {
            waits,
            evidence,
            parameters,
            captures: scope.captures,
            body,
        }))
    }

    pub(super) fn function_value(&mut self, definition: DefinitionId, node: NodeId) -> ir::Value {
        let checked = self.checked;
        let signature = checked
            .environment
            .functions
            .get(&definition)
            .expect("every function is in the environment");
        let type_parameters = signature.type_parameters.clone();
        let native = signature.native;
        let instantiations = checked
            .instantiations
            .get(&node)
            .cloned()
            .unwrap_or_default();
        let waits = if native {
            effects_present(&signature.effects, &type_parameters, &instantiations)
        } else {
            function_waits(checked, definition)
        };
        let witnesses = self.witnesses_for(&type_parameters, &instantiations);
        if !native && witnesses.is_empty() {
            return ir::Value::Atom(ir::Atom::Function(self.request_function(definition)));
        }
        let callee = if native {
            ir::Callee::Native {
                name: checked.program.definition(definition).name.clone(),
                waits,
            }
        } else {
            ir::Callee::Function(self.request_function(definition))
        };
        self.wrap_call_lambda(callee, definition, node, waits, witnesses)
    }

    fn wrap_call_lambda(
        &mut self,
        callee: ir::Callee,
        definition: DefinitionId,
        node: NodeId,
        waits: bool,
        witnesses: Vec<ir::Witness>,
    ) -> ir::Value {
        let function_type = match self.checked.types.get(&node) {
            Some(crate::check::types::Type::Function(function)) => (**function).clone(),
            _ => panic!("a function value has a function type"),
        };
        let names = self.function_parameters(definition);
        let saved = self.take_callable();
        self.callable.tail_definition = None;
        self.callable.marker = None;
        self.lambdas.push(LambdaScope {
            defined: HashSet::new(),
            captures: Vec::new(),
        });
        let evidence = if waits {
            Some(self.new_local("evidence", crate::check::types::Type::Unit))
        } else {
            None
        };
        self.callable.evidence = evidence.as_ref().map(|local| local.id);
        for witness in &witnesses {
            self.record_witness_use(witness);
        }
        let mut parameters = Vec::new();
        let mut arguments = Vec::new();
        for (index, parameter_type) in function_type.parameters.iter().enumerate() {
            let name = names
                .get(index)
                .cloned()
                .unwrap_or_else(|| "value".to_string());
            let local = self.new_local(name, parameter_type.clone());
            arguments.push(ir::Atom::Local(local.id));
            parameters.push(local);
        }
        let result = self.new_local("value", function_type.result);
        let call = ir::Value::Call {
            callee,
            evidence: self.callable.evidence,
            witnesses,
            arguments,
        };
        let body = ir::Block {
            statements: vec![ir::Statement::Let {
                local: result.clone(),
                value: call,
            }],
            result: ir::Atom::Local(result.id),
        };
        let scope = self.lambdas.pop().expect("a lambda has its scope");
        self.restore_callable(saved);
        ir::Value::Lambda(Box::new(ir::Lambda {
            waits,
            evidence,
            parameters,
            captures: scope.captures,
            body,
        }))
    }
}

fn function_declaration(
    checked: &crate::check::program::CheckedProgram,
    definition: DefinitionId,
) -> &ast::FunctionDeclaration {
    let item = match checked.program.definition(definition).kind {
        DefinitionKind::Function { item, .. } => item,
        _ => panic!("the reference names a function"),
    };
    match checked.program.item(item) {
        ast::Item::Function(declaration) => declaration,
        _ => panic!("the reference names a function"),
    }
}

fn handler_declaration(
    checked: &crate::check::program::CheckedProgram,
    definition: DefinitionId,
) -> &ast::HandlerDeclaration {
    let item = match checked.program.definition(definition).kind {
        DefinitionKind::Handler(item) => item,
        _ => panic!("the reference names a handler"),
    };
    match checked.program.item(item) {
        ast::Item::Handler(declaration) => declaration,
        _ => panic!("the reference names a handler"),
    }
}

fn machine_declaration(
    checked: &crate::check::program::CheckedProgram,
    definition: DefinitionId,
) -> &ast::MachineDeclaration {
    let item = match checked.program.definition(definition).kind {
        DefinitionKind::Machine(item) => item,
        _ => panic!("the reference names a machine"),
    };
    match checked.program.item(item) {
        ast::Item::Machine(declaration) => declaration,
        _ => panic!("the reference names a machine"),
    }
}
