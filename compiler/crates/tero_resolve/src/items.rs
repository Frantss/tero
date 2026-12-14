use std::collections::HashSet;

use tero_ast::{
    Binder, CheckArg, ConstantDecl, EffectDecl, FunctionDecl, HandlerDecl, HandlerGroupDecl, Item,
    MachineDecl, Param, StateItem, SuiteDecl, TestBody, TestDecl, TestStmt, TypeBody, TypeDecl,
};
use tero_rules::names;

use crate::patterns::binder_names;
use crate::state::Resolver;
use crate::walker::{BindKinds, FrameKind, MachineScope, Usage, Walker};
use crate::{DefId, LocalKind};

impl Resolver<'_> {
    pub(crate) fn walk_items(&mut self) {
        let program = self.program;
        for (file_index, file) in program.files.iter().enumerate() {
            if self.module_of(file.file).is_none() {
                continue;
            }
            for (item_index, item) in file.items.iter().enumerate() {
                let def = self.item_defs[&(file_index, item_index)];
                let mut walker = Walker::new(self, def);
                walker.item(def, item);
            }
        }
    }
}

impl Walker<'_, '_> {
    fn item(&mut self, def: DefId, item: &Item) {
        match item {
            Item::Type(decl) => self.type_item(def, decl),
            Item::Function(decl) => self.function_item(def, decl),
            Item::Constant(decl) => self.constant_item(decl),
            Item::Effect(decl) => self.effect_item(def, decl),
            Item::Handler(decl) => self.handler_item(decl),
            Item::HandlerGroup(decl) => self.group_item(decl),
            Item::Machine(decl) => self.machine_item(def, decl),
            Item::Test(decl) => self.test_item(decl),
            Item::Suite(decl) => self.suite_item(decl),
        }
    }

    fn type_item(&mut self, def: DefId, decl: &TypeDecl) {
        self.case_pascal(&decl.name, "type");
        self.generic_params(&decl.params, def);
        match &decl.body {
            Some(TypeBody::Record(fields)) => {
                let field_names: Vec<_> = fields.iter().map(|field| &field.name).collect();
                self.distinct(&field_names, "the field");
                for field in fields {
                    self.case_snake(&field.name, "field");
                    self.type_expr(&field.ty);
                }
            }
            Some(TypeBody::Sum(variants)) => {
                let variant_names: Vec<_> = variants.iter().map(|variant| &variant.name).collect();
                self.distinct(&variant_names, "the variant");
                for variant in variants {
                    self.case_pascal(&variant.name, "variant");
                    if let Some(fields) = &variant.fields {
                        let field_names: Vec<_> = fields.iter().map(|field| &field.name).collect();
                        self.distinct(&field_names, "the field");
                        for field in fields {
                            self.case_snake(&field.name, "field");
                            self.type_expr(&field.ty);
                        }
                    }
                }
            }
            Some(TypeBody::Brand(inner)) => self.type_expr(inner),
            None => {}
        }
        self.release_generics(decl.params.len());
    }

    fn declared_params(&mut self, params: &[Param]) {
        for param in params {
            if let Binder::Name(name) = &param.binder {
                self.case_snake(name, "parameter");
            }
            self.type_expr(&param.ty);
        }
    }

    fn bind_params(&mut self, params: &[Param], kind: LocalKind) {
        for param in params {
            self.type_expr(&param.ty);
            if let Binder::Name(name) = &param.binder {
                self.declare(name, kind);
            }
        }
    }

    fn function_item(&mut self, def: DefId, decl: &FunctionDecl) {
        if let Some(namespace) = &decl.namespace {
            self.case_pascal(namespace, "type");
        }
        self.case_snake(&decl.name, "function");
        self.generic_params(&decl.type_params, def);
        self.signature_lines(&decl.lines);
        match &decl.body {
            Some(body) => {
                self.push(FrameKind::Params);
                self.bind_params(&decl.params, LocalKind::Parameter);
                self.type_expr(&decl.result);
                self.block(body);
                self.pop();
            }
            None => {
                self.declared_params(&decl.params);
                self.type_expr(&decl.result);
            }
        }
        self.release_generics(decl.type_params.len());
    }

    fn constant_item(&mut self, decl: &ConstantDecl) {
        self.case_snake(&decl.name, "constant");
        self.expr(&decl.value);
    }

    fn effect_item(&mut self, def: DefId, decl: &EffectDecl) {
        self.case_pascal(&decl.name, "capability");
        let operation_names: Vec<_> = decl
            .operations
            .iter()
            .map(|operation| &operation.name)
            .collect();
        self.distinct(&operation_names, "the operation");
        let operations = self.r.children.get(&def).cloned().unwrap_or_default();
        for (index, operation) in decl.operations.iter().enumerate() {
            self.case_snake(&operation.name, "operation");
            if let Some(fails) = &operation.fails {
                self.type_exprs(fails);
            }
            let owner = operations[index];
            self.generic_params(&operation.type_params, owner);
            self.declared_params(&operation.params);
            self.type_expr(&operation.result);
            self.release_generics(operation.type_params.len());
        }
    }

    fn handler_item(&mut self, decl: &HandlerDecl) {
        self.case_snake(&decl.name, "handler");
        self.signature_lines(&decl.lines);
        self.top_name(&decl.capability, Usage::TypeName);
        let Some(body) = &decl.body else {
            self.declared_params(&decl.params);
            return;
        };
        self.push(FrameKind::Params);
        self.bind_params(&decl.params, LocalKind::Parameter);
        let mut upcoming = HashSet::new();
        for setup in &body.setup {
            binder_names(&setup.pattern, &mut upcoming);
        }
        self.set_pending(upcoming);
        for setup in &body.setup {
            self.let_statement(setup, BindKinds::SETUP);
        }
        for operation in &body.operations {
            self.push(FrameKind::Params);
            for param in &operation.params {
                if let Binder::Name(name) = param {
                    self.declare(name, LocalKind::OperationParameter);
                }
            }
            self.block(&operation.body);
            self.pop();
        }
        if let Some(cleanup) = &body.cleanup {
            self.block(cleanup);
        }
        self.pop();
    }

    fn group_item(&mut self, decl: &HandlerGroupDecl) {
        self.case_snake(&decl.name, "handler");
        self.signature_lines(&decl.lines);
        self.push(FrameKind::Params);
        self.bind_params(&decl.params, LocalKind::Parameter);
        for clause in &decl.installs {
            self.with_clause(clause);
        }
        self.pop();
    }

    fn machine_item(&mut self, def: DefId, decl: &MachineDecl) {
        self.case_pascal(&decl.name, "machine");
        if let Some(needs) = &decl.needs {
            self.capability_refs(needs);
        }
        self.type_expr(&decl.context);
        self.type_expr(&decl.event);
        self.type_expr(&decl.rejection);
        self.machine = Some(MachineScope { def });
        self.push(FrameKind::MachineParameter);
        let first = self.local_count();
        self.bind_params(&decl.params, LocalKind::Parameter);
        match &decl.initial {
            Some(initial) => self.block(initial),
            None => self.quiet_from(first),
        }
        self.pop();
        let state_names: Vec<_> = decl.states.iter().map(|state| &state.name).collect();
        let mut first_states: std::collections::HashMap<&str, &tero_ast::Name> =
            std::collections::HashMap::new();
        for name in &state_names {
            match first_states.entry(name.text.as_str()) {
                std::collections::hash_map::Entry::Occupied(first) => {
                    self.r.report_with_label(
                        tero_rules::machines::state::UNIQUE,
                        name.span,
                        format!("the machine already has a state `{}`", name.text),
                        first.get().span,
                        "first declared here",
                    );
                }
                std::collections::hash_map::Entry::Vacant(slot) => {
                    slot.insert(name);
                }
            }
        }
        for state in &decl.states {
            self.case_pascal_state(&state.name);
            let field_names: Vec<_> = state.fields.iter().map(|field| &field.name).collect();
            self.distinct(&field_names, "the field");
            self.push(FrameKind::Fields);
            let mut declared_fields = HashSet::new();
            for field in &state.fields {
                self.type_expr(&field.ty);
                if declared_fields.insert(field.name.text.as_str()) {
                    self.declare(&field.name, LocalKind::StateField);
                }
            }
            for state_item in &state.items {
                match state_item {
                    StateItem::On(on) => {
                        self.push(FrameKind::Arm);
                        self.event_arm = true;
                        self.pattern_top(&on.pattern, BindKinds::PATTERN);
                        self.event_arm = false;
                        if let Some(guard) = &on.guard {
                            self.expr(guard);
                        }
                        self.expr(&on.outcome);
                        self.pop();
                    }
                    StateItem::After(after) => {
                        self.expr(&after.duration);
                        self.expr(&after.outcome);
                    }
                    StateItem::Work(work) => {
                        self.expr(&work.call);
                        for arm in &work.arms {
                            self.event_arm = true;
                            self.arm(arm);
                            self.event_arm = false;
                        }
                    }
                }
            }
            self.pop();
        }
        self.machine = None;
    }

    fn case_pascal_state(&mut self, name: &tero_ast::Name) {
        if !crate::names::is_pascal(&name.text) {
            self.report(
                names::case::STATE,
                name.span,
                format!("the state name `{}` must be PascalCase", name.text),
            );
        }
    }

    fn test_item(&mut self, decl: &TestDecl) {
        self.test_body(&decl.body);
    }

    fn test_body(&mut self, body: &TestBody) {
        self.push(FrameKind::Block);
        let mut upcoming = HashSet::new();
        for statement in &body.statements {
            if let TestStmt::Stmt(tero_ast::Stmt::Let(binding)) = statement {
                binder_names(&binding.pattern, &mut upcoming);
            }
        }
        self.set_pending(upcoming);
        for statement in &body.statements {
            match statement {
                TestStmt::Stmt(stmt) => self.statement(stmt),
                TestStmt::Check(check) => {
                    self.top_name(&check.suite, Usage::Value);
                    for argument in &check.args {
                        match argument {
                            CheckArg::Value(value) => self.expr(value),
                            CheckArg::GeneratedRange { pattern } => {
                                self.pattern_top(pattern, BindKinds::PATTERN)
                            }
                            CheckArg::GeneratedType(ty) => self.type_expr(ty),
                        }
                    }
                }
            }
        }
        self.pop();
    }

    fn suite_item(&mut self, decl: &SuiteDecl) {
        self.case_pascal(&decl.name, "suite");
        if let Some(needs) = &decl.needs {
            self.capability_refs(needs);
        }
        self.push(FrameKind::Params);
        self.bind_params(&decl.params, LocalKind::Parameter);
        for case in &decl.cases {
            self.test_body(&case.body);
        }
        self.pop();
    }
}
