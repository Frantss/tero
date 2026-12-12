use crate::check::program::Provide;
use crate::check::types::{EffectInstance, Type};
use crate::core::ir;
use crate::resolve::{DefinitionId, DefinitionKind};
use crate::syntax::ast;

use super::Lowerer;

pub(super) struct PreparedProvide {
    pub handler: ir::HandlerReference,
    pub key: ir::Key,
    pub witnesses: Vec<ir::Witness>,
    pub arguments: Vec<ir::Atom>,
    pub aborts: bool,
    pub has_finally: bool,
    pub available: Option<Vec<ir::Key>>,
}

impl<'a> Lowerer<'a> {
    pub(super) fn lower_block(&mut self, block: &'a ast::Block, tail: bool) -> ir::Block {
        let mut statements = Vec::new();
        let result = self.lower_block_into(block, tail, &mut statements);
        ir::Block { statements, result }
    }

    pub(super) fn lower_block_into(
        &mut self,
        block: &'a ast::Block,
        tail: bool,
        out: &mut Vec<ir::Statement>,
    ) -> ir::Atom {
        let block_type = self.type_of(block.id);
        self.push_scope();
        let result = self.lower_statements(&block.statements, block_type, tail, out);
        self.pop_scope();
        result
    }

    pub(super) fn lower_statements(
        &mut self,
        statements: &'a [ast::Statement],
        block_type: Type,
        tail: bool,
        out: &mut Vec<ir::Statement>,
    ) -> ir::Atom {
        for (index, statement) in statements.iter().enumerate() {
            match statement {
                ast::Statement::Let(statement) => self.lower_let(statement, out),
                ast::Statement::With(statement) => {
                    let rest = &statements[index + 1..];
                    return self.lower_with_line(statement, rest, block_type, out);
                }
                ast::Statement::Return(statement) => {
                    return self.lower_atom(&statement.value, out, tail);
                }
                ast::Statement::Expression(statement) => {
                    let last = index + 1 == statements.len();
                    let value = self.lower_value(&statement.expression, out, tail && last);
                    out.push(ir::Statement::Run { value });
                }
            }
        }
        ir::Atom::Unit
    }

    pub(super) fn lower_let(
        &mut self,
        statement: &'a ast::LetStatement,
        out: &mut Vec<ir::Statement>,
    ) {
        let value_type = self.type_of(statement.id);
        let value = self.lower_value(&statement.value, out, false);
        self.bind_pattern(&statement.pattern, value, value_type, out);
    }

    fn bind_pattern(
        &mut self,
        pattern: &'a ast::Pattern,
        value: ir::Value,
        value_type: Type,
        out: &mut Vec<ir::Statement>,
    ) {
        match &pattern.kind {
            ast::PatternKind::Wildcard => {
                if !matches!(value, ir::Value::Atom(_)) {
                    out.push(ir::Statement::Run { value });
                }
            }
            ast::PatternKind::Binding(identifier) => {
                let local = self.new_local(identifier.name.clone(), value_type);
                out.push(ir::Statement::Let {
                    local: local.clone(),
                    value,
                });
                self.bind_name(pattern.id, ir::Atom::Local(local.id));
            }
            _ => {
                let atom = self.materialize_named(value, pattern.id, "value", out);
                self.bind_irrefutable(pattern, atom, out);
            }
        }
    }

    pub(super) fn lower_match(
        &mut self,
        scrutinees: &'a [ast::Expression],
        arms: &'a [ast::MatchArm],
        out: &mut Vec<ir::Statement>,
        tail: bool,
    ) -> ir::Value {
        let mut atoms = Vec::new();
        for scrutinee in scrutinees {
            atoms.push(self.lower_atom(scrutinee, out, false));
        }
        let last_index = arms.len().saturating_sub(1);
        let mut blocks = Vec::new();
        for (index, arm) in arms.iter().enumerate() {
            self.push_scope();
            let mut statements = Vec::new();
            let checks = !(index == last_index && arm.guard.is_none());
            for (pattern, atom) in arm.patterns.iter().zip(atoms.iter()) {
                self.match_pattern(pattern, atom, checks, &mut statements);
            }
            if let Some(guard) = &arm.guard {
                let condition = self.lower_atom(guard, &mut statements, false);
                statements.push(ir::Statement::Check { condition });
            }
            let result = match &arm.body {
                ast::Body::Expression(expression) => {
                    self.lower_atom(expression, &mut statements, tail)
                }
                ast::Body::Block(block) => self.lower_block_into(block, tail, &mut statements),
            };
            self.pop_scope();
            blocks.push(ir::Block { statements, result });
        }
        ir::Value::Match { arms: blocks }
    }

    fn lower_with_line(
        &mut self,
        statement: &'a ast::WithStatement,
        rest: &'a [ast::Statement],
        block_type: Type,
        out: &mut Vec<ir::Statement>,
    ) -> ir::Atom {
        let prepared = self.prepare_applications(std::slice::from_ref(&statement.handler), out);
        if prepared.is_empty() {
            return self.lower_statements(rest, block_type, false, out);
        }
        let evidence_locals = self.evidence_locals(&prepared);
        let outer = self.callable.evidence;
        self.callable.evidence = evidence_locals.last().map(|local| local.id);
        let mut body_statements = Vec::new();
        let result = self.lower_statements(rest, block_type.clone(), false, &mut body_statements);
        self.callable.evidence = outer;
        let body = ir::Block {
            statements: body_statements,
            result,
        };
        let value = self.assemble_provides(&prepared, &evidence_locals, body, &block_type);
        let local = self.new_local("result", block_type);
        let id = local.id;
        out.push(ir::Statement::Let { local, value });
        ir::Atom::Local(id)
    }

    pub(super) fn lower_with_expression(
        &mut self,
        expression: &'a ast::Expression,
        handlers: &'a [ast::HandlerApplication],
        body: &'a ast::Block,
        out: &mut Vec<ir::Statement>,
    ) -> ir::Value {
        let value_type = self.type_of(expression.id);
        let prepared = self.prepare_applications(handlers, out);
        if prepared.is_empty() {
            let result = self.lower_block_into(body, false, out);
            return ir::Value::Atom(result);
        }
        let evidence_locals = self.evidence_locals(&prepared);
        let outer = self.callable.evidence;
        self.callable.evidence = evidence_locals.last().map(|local| local.id);
        let lowered = self.lower_block(body, false);
        self.callable.evidence = outer;
        self.assemble_provides(&prepared, &evidence_locals, lowered, &value_type)
    }

    fn evidence_locals(&mut self, prepared: &[PreparedProvide]) -> Vec<ir::Local> {
        (0..prepared.len())
            .map(|_| self.new_local("evidence", Type::Unit))
            .collect()
    }

    fn assemble_provides(
        &mut self,
        prepared: &[PreparedProvide],
        evidence_locals: &[ir::Local],
        body: ir::Block,
        value_type: &Type,
    ) -> ir::Value {
        let mut inner = body;
        for index in (0..prepared.len()).rev() {
            let application = &prepared[index];
            let evidence = if index == 0 {
                self.callable.evidence
            } else {
                Some(evidence_locals[index - 1].id)
            };
            let value = ir::Value::Provide {
                evidence,
                handler: ir::HandlerApplication {
                    handler: application.handler.clone(),
                    key: application.key.clone(),
                    witnesses: application.witnesses.clone(),
                    arguments: application.arguments.clone(),
                    aborts: application.aborts,
                    has_finally: application.has_finally,
                },
                inner_evidence: evidence_locals[index].clone(),
                available: application.available.clone(),
                body: inner,
            };
            if index == 0 {
                return value;
            }
            let local = self.new_local("result", value_type.clone());
            inner = ir::Block {
                statements: vec![ir::Statement::Let {
                    local: local.clone(),
                    value,
                }],
                result: ir::Atom::Local(local.id),
            };
        }
        panic!("a with site provides at least one handler")
    }

    fn prepare_applications(
        &mut self,
        applications: &'a [ast::HandlerApplication],
        out: &mut Vec<ir::Statement>,
    ) -> Vec<PreparedProvide> {
        let mut prepared = Vec::new();
        for application in applications {
            let resolution = self
                .checked
                .provides
                .get(&application.id)
                .cloned()
                .expect("every with site provides its handler");
            let definition = resolution.handler;
            if matches!(
                self.checked.program.definition(definition).kind,
                DefinitionKind::HandlerGroup(_)
            ) {
                let group = group_declaration(self.checked, definition);
                let arguments = application
                    .arguments
                    .iter()
                    .map(|argument| self.lower_atom(argument, out, false))
                    .collect::<Vec<_>>();
                self.push_scope();
                for (parameter, argument) in group.parameters.iter().zip(arguments) {
                    self.bind_pattern_atom(&parameter.pattern, argument, out);
                }
                let mut provided: Vec<EffectInstance> = Vec::new();
                let available = resolution.available.clone();
                for member in &group.handlers {
                    let member_resolution = self
                        .checked
                        .provides
                        .get(&member.id)
                        .cloned()
                        .expect("every group member provides its handler");
                    let member_available = available.as_ref().map(|available| {
                        let mut merged = available.clone();
                        merged.extend(provided.clone());
                        merged
                    });
                    if let Some(instance) = member_resolution.instance.clone() {
                        provided.push(instance);
                    }
                    prepared.push(self.prepare_handler(
                        member_resolution,
                        member,
                        out,
                        Some(member_available),
                    ));
                }
                self.pop_scope();
            } else {
                prepared.push(self.prepare_handler(resolution, application, out, None));
            }
        }
        prepared
    }

    fn prepare_handler(
        &mut self,
        resolution: Provide,
        application: &'a ast::HandlerApplication,
        out: &mut Vec<ir::Statement>,
        available: Option<Option<Vec<EffectInstance>>>,
    ) -> PreparedProvide {
        let definition = resolution.handler;
        let checked = self.checked;
        let (handler, type_parameters, aborts, has_finally) =
            match checked.program.definition(definition).kind {
                DefinitionKind::Handler(_) => {
                    let signature = checked
                        .environment
                        .handlers
                        .get(&definition)
                        .expect("every handler is in the environment");
                    let handler = if signature.native {
                        ir::HandlerReference::Native(
                            checked.program.definition(definition).name.clone(),
                        )
                    } else {
                        ir::HandlerReference::Declared(self.request_handler(definition))
                    };
                    let (aborts, has_finally) = if signature.native {
                        (false, false)
                    } else {
                        (signature.aborts, signature.has_finally)
                    };
                    (
                        handler,
                        signature.type_parameters.clone(),
                        aborts,
                        has_finally,
                    )
                }
                DefinitionKind::Machine(_) => {
                    let signature = checked
                        .environment
                        .machines
                        .get(&definition)
                        .expect("every machine is in the environment");
                    (
                        ir::HandlerReference::Machine(self.request_machine(definition)),
                        signature.type_parameters.clone(),
                        false,
                        true,
                    )
                }
                _ => panic!("a with site names a handler, a group or a machine"),
            };
        let instance = resolution
            .instance
            .clone()
            .expect("a handler application provides one instance");
        let key = self.key_of_instance(&instance);
        self.record_key_use(&key);
        let instantiations = self
            .checked
            .instantiations
            .get(&application.id)
            .cloned()
            .unwrap_or_default();
        let witnesses = self.witnesses_for(&type_parameters, &instantiations);
        let arguments = application
            .arguments
            .iter()
            .map(|argument| self.lower_atom(argument, out, false))
            .collect();
        let available = available
            .unwrap_or_else(|| resolution.available.clone())
            .map(|instances| {
                let keys = instances
                    .iter()
                    .map(|instance| self.key_of_instance(instance))
                    .collect::<Vec<_>>();
                for key in &keys {
                    self.record_key_use(key);
                }
                keys
            });
        PreparedProvide {
            handler,
            key,
            witnesses,
            arguments,
            aborts,
            has_finally,
            available,
        }
    }
}

fn group_declaration(
    checked: &crate::check::program::CheckedProgram,
    definition: DefinitionId,
) -> &ast::HandlerGroupDeclaration {
    let item = match checked.program.definition(definition).kind {
        DefinitionKind::HandlerGroup(item) => item,
        _ => panic!("the reference names a handler group"),
    };
    match checked.program.item(item) {
        ast::Item::HandlerGroup(declaration) => declaration,
        _ => panic!("the reference names a handler group"),
    }
}
