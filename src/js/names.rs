use std::collections::HashMap;

use crate::core::ir::{Block, Local, LocalId, Module, Statement, Value};

pub fn javascript_name(local: &Local) -> String {
    format!("{}${}", local.name, local.id.0)
}

pub struct LocalNames {
    names: HashMap<LocalId, String>,
}

impl LocalNames {
    pub fn collect(module: &Module) -> Self {
        let mut names = LocalNames {
            names: HashMap::new(),
        };
        for function in &module.functions {
            names.insert_all(&function.parameters);
            names.collect_block(&function.body);
        }
        for handler in &module.handlers {
            names.insert_all(&handler.parameters);
            for operation in &handler.operations {
                names.insert_all(&operation.parameters);
                names.collect_block(&operation.body);
            }
        }
        names
    }

    pub fn get(&self, id: LocalId) -> &str {
        self.names
            .get(&id)
            .unwrap_or_else(|| panic!("local {} is not declared in the module", id.0))
    }

    fn insert_all(&mut self, locals: &[Local]) {
        for local in locals {
            self.names.insert(local.id, javascript_name(local));
        }
    }

    fn collect_block(&mut self, block: &Block) {
        for statement in &block.statements {
            if let Statement::Let { local, value } = statement {
                self.names.insert(local.id, javascript_name(local));
                match value {
                    Value::Provide { body, .. } => self.collect_block(body),
                    Value::Match { arms } => arms.iter().for_each(|arm| self.collect_block(arm)),
                    _ => {}
                }
            }
        }
    }
}
