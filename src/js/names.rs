use std::collections::HashMap;

use crate::core::ir::{
    Block, Function, Handler, Lambda, Local, LocalId, Machine, Program, Statement, Value,
};

pub fn local_name(local: &Local) -> String {
    format!("{}${}", local.name, local.id.0)
}

pub fn function_name(function: &Function) -> String {
    format!("$f{}_{}", function.id.0, javascript_name(&function.name))
}

pub fn handler_name(handler: &Handler) -> String {
    format!("$h{}_{}", handler.id.0, javascript_name(&handler.name))
}

pub fn machine_name(machine: &Machine) -> String {
    format!("$m{}_{}", machine.id.0, javascript_name(&machine.name))
}

pub fn native_identifier(name: &str, waits: bool) -> String {
    let identifier = javascript_name(name);
    if waits {
        format!("{identifier}$waits")
    } else {
        identifier
    }
}

fn javascript_name(name: &str) -> String {
    name.replace('.', "_")
}

pub struct LocalNames {
    names: HashMap<LocalId, String>,
}

impl LocalNames {
    pub fn collect(program: &Program) -> Self {
        let mut names = LocalNames {
            names: HashMap::new(),
        };
        for function in &program.functions {
            names.optional(function.evidence.as_ref());
            names.locals(&function.witnesses);
            names.locals(&function.parameters);
            names.block(&function.body);
        }
        for handler in &program.handlers {
            names.local(&handler.evidence);
            names.optional(handler.marker.as_ref());
            names.locals(&handler.witnesses);
            names.locals(&handler.parameters);
            names.statements(&handler.setup);
            for operation in &handler.operations {
                names.locals(&operation.parameters);
                names.block(&operation.body);
            }
            if let Some(finally) = &handler.finally {
                names.block(finally);
            }
        }
        for machine in &program.machines {
            names.local(&machine.evidence);
            names.locals(&machine.witnesses);
            names.locals(&machine.parameters);
            names.block(&machine.initial);
            names.local(&machine.state);
            names.local(&machine.event);
            names.block(&machine.transition);
        }
        names
    }

    pub fn get(&self, id: LocalId) -> String {
        self.names
            .get(&id)
            .unwrap_or_else(|| panic!("local {} is not defined", id.0))
            .clone()
    }

    fn local(&mut self, local: &Local) {
        self.names.insert(local.id, local_name(local));
    }

    fn optional(&mut self, local: Option<&Local>) {
        if let Some(local) = local {
            self.local(local);
        }
    }

    fn locals(&mut self, locals: &[Local]) {
        for local in locals {
            self.local(local);
        }
    }

    fn block(&mut self, block: &Block) {
        self.statements(&block.statements);
    }

    fn statements(&mut self, statements: &[Statement]) {
        for statement in statements {
            match statement {
                Statement::Let { local, value } => {
                    self.local(local);
                    self.value(value);
                }
                Statement::Run { value } => self.value(value),
                Statement::Check { .. } => {}
            }
        }
    }

    fn value(&mut self, value: &Value) {
        match value {
            Value::Provide {
                inner_evidence,
                body,
                ..
            } => {
                self.local(inner_evidence);
                self.block(body);
            }
            Value::Match { arms } => {
                for arm in arms {
                    self.block(arm);
                }
            }
            Value::And { right, .. } | Value::Or { right, .. } => self.block(right),
            Value::Lambda(lambda) => self.lambda(lambda),
            _ => {}
        }
    }

    fn lambda(&mut self, lambda: &Lambda) {
        self.optional(lambda.evidence.as_ref());
        self.locals(&lambda.parameters);
        self.block(&lambda.body);
    }
}
