mod expression;
mod pattern;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use crate::check::types::{CheckedProgram, Type};
use crate::core::ir::{
    Atom, Block, EvidenceId, Function, Handler, HandlerOperation, Local, LocalId, Module,
    Statement, Value,
};
use crate::syntax::ast::{self, Declaration, NodeId, TypeExpression};

pub fn lower(checked: &CheckedProgram) -> Module {
    let mut lowerer = Lowerer::new(checked);
    let mut functions = Vec::new();
    let mut handlers = Vec::new();
    for declaration in &checked.program.declarations {
        match declaration {
            Declaration::Function(function) => functions.push(lowerer.lower_function(function)),
            Declaration::Handler(handler) => handlers.push(lowerer.lower_handler(handler)),
            Declaration::Type(_) | Declaration::Effect(_) => {}
        }
    }
    Module {
        functions,
        handlers,
    }
}

struct Lowerer<'checked> {
    checked: &'checked CheckedProgram,
    next_local: u32,
    next_evidence: u32,
    evidence: EvidenceId,
    locals_by_binder: HashMap<NodeId, LocalId>,
}

impl<'checked> Lowerer<'checked> {
    fn new(checked: &'checked CheckedProgram) -> Self {
        Self {
            checked,
            next_local: 0,
            next_evidence: 1,
            evidence: EvidenceId(0),
            locals_by_binder: HashMap::new(),
        }
    }

    fn lower_function(&mut self, function: &ast::FunctionDeclaration) -> Function {
        self.start_evidence_scope();
        let parameters = self.bind_parameters(&function.parameters);
        let return_type = resolve_type(&function.return_type);
        let body = self.lower_block(&function.body, &return_type);
        Function {
            name: function.name.name.clone(),
            evidence: EvidenceId(0),
            parameters,
            return_type,
            body,
        }
    }

    fn lower_handler(&mut self, handler: &ast::HandlerDeclaration) -> Handler {
        self.start_evidence_scope();
        let parameters = self.bind_parameters(&handler.parameters);
        let operations = handler
            .operations
            .iter()
            .map(|operation| self.lower_handler_operation(operation))
            .collect();
        Handler {
            name: handler.name.name.clone(),
            evidence: EvidenceId(0),
            parameters,
            operations,
        }
    }

    fn lower_handler_operation(&mut self, operation: &ast::OperationHandler) -> HandlerOperation {
        let parameters = operation
            .parameters
            .iter()
            .map(|binder| self.bind(binder.id, &binder.name.name))
            .collect();
        let body_type = self.type_of(operation.body.result.id);
        let body = self.lower_block(&operation.body, &body_type);
        HandlerOperation {
            name: operation.name.name.clone(),
            parameters,
            body,
        }
    }

    fn lower_block(&mut self, block: &ast::Block, block_type: &Type) -> Block {
        let mut statements = Vec::new();
        let result = self.lower_block_into(
            &block.statements,
            &block.result,
            block_type,
            &mut statements,
        );
        Block { statements, result }
    }

    fn start_evidence_scope(&mut self) {
        self.next_evidence = 1;
        self.evidence = EvidenceId(0);
    }

    fn fresh_evidence(&mut self) -> EvidenceId {
        let evidence = EvidenceId(self.next_evidence);
        self.next_evidence += 1;
        evidence
    }

    fn type_of(&self, id: NodeId) -> Type {
        self.checked
            .types
            .get(&id)
            .cloned()
            .expect("the checker types every node")
    }

    fn new_local(&mut self, name: &str, value_type: Type) -> Local {
        let local = Local {
            id: LocalId(self.next_local),
            name: name.to_string(),
            value_type,
        };
        self.next_local += 1;
        local
    }

    fn bind(&mut self, binder: NodeId, name: &str) -> Local {
        let local = self.new_local(name, self.type_of(binder));
        self.locals_by_binder.insert(binder, local.id);
        local
    }

    fn bind_parameters(&mut self, parameters: &[ast::Parameter]) -> Vec<Local> {
        parameters
            .iter()
            .map(|parameter| self.bind(parameter.id, &parameter.name.name))
            .collect()
    }

    fn push_value(
        &mut self,
        out: &mut Vec<Statement>,
        name: &str,
        value_type: Type,
        value: Value,
    ) -> Atom {
        let local = self.new_local(name, value_type);
        let id = local.id;
        out.push(Statement::Let { local, value });
        Atom::Local(id)
    }
}

fn resolve_type(type_expression: &TypeExpression) -> Type {
    match type_expression.name.name.as_str() {
        "Int" => Type::Int,
        "Bool" => Type::Bool,
        "Text" => Type::Text,
        "Unit" => Type::Unit,
        "Never" => Type::Never,
        "Result" => Type::Result(
            Box::new(resolve_type(&type_expression.arguments[0])),
            Box::new(resolve_type(&type_expression.arguments[1])),
        ),
        other => Type::Named(other.to_string()),
    }
}
