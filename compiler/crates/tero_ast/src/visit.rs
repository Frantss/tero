use crate::*;

pub trait Visit {
    fn item(&mut self, _item: &Item) {}
    fn stmt(&mut self, _stmt: &Stmt) {}
    fn expr(&mut self, _expr: &Expr) {}
    fn pattern(&mut self, _pattern: &Pattern) {}
}

pub fn walk_program(visitor: &mut impl Visit, program: &Program) {
    for file in &program.files {
        walk_file(visitor, file);
    }
}

pub fn walk_file(visitor: &mut impl Visit, file: &FileAst) {
    for item in &file.items {
        walk_item(visitor, item);
    }
}

pub fn walk_item(visitor: &mut impl Visit, item: &Item) {
    visitor.item(item);
    match item {
        Item::Type(_) | Item::Effect(_) => {}
        Item::Function(function) => {
            if let Some(body) = &function.body {
                walk_block(visitor, body);
            }
        }
        Item::Constant(constant) => walk_expr(visitor, &constant.value),
        Item::Handler(handler) => {
            if let Some(body) = &handler.body {
                for setup in &body.setup {
                    walk_let(visitor, setup);
                }
                for operation in &body.operations {
                    walk_block(visitor, &operation.body);
                }
                if let Some(cleanup) = &body.cleanup {
                    walk_block(visitor, cleanup);
                }
            }
        }
        Item::HandlerGroup(group) => {
            for clause in &group.installs {
                walk_with_clause(visitor, clause);
            }
        }
        Item::Machine(machine) => {
            if let Some(initial) = &machine.initial {
                walk_block(visitor, initial);
            }
            for state in &machine.states {
                for state_item in &state.items {
                    match state_item {
                        StateItem::On(on) => {
                            walk_pattern(visitor, &on.pattern);
                            if let Some(guard) = &on.guard {
                                walk_expr(visitor, guard);
                            }
                            walk_expr(visitor, &on.outcome);
                        }
                        StateItem::After(after) => {
                            walk_expr(visitor, &after.duration);
                            walk_expr(visitor, &after.outcome);
                        }
                        StateItem::Work(work) => {
                            walk_expr(visitor, &work.call);
                            for arm in &work.arms {
                                walk_arm(visitor, arm);
                            }
                        }
                    }
                }
            }
        }
        Item::Test(test) => walk_test_body(visitor, &test.body),
        Item::Suite(suite) => {
            for case in &suite.cases {
                walk_test_body(visitor, &case.body);
            }
        }
    }
}

pub fn walk_test_body(visitor: &mut impl Visit, body: &TestBody) {
    for statement in &body.statements {
        match statement {
            TestStmt::Stmt(stmt) => walk_stmt(visitor, stmt),
            TestStmt::Check(check) => {
                for arg in &check.args {
                    match arg {
                        CheckArg::Value(value) => walk_expr(visitor, value),
                        CheckArg::GeneratedRange { pattern } => walk_pattern(visitor, pattern),
                        CheckArg::GeneratedType(_) => {}
                    }
                }
            }
        }
    }
}

pub fn walk_block(visitor: &mut impl Visit, block: &Block) {
    for stmt in &block.statements {
        walk_stmt(visitor, stmt);
    }
}

pub fn walk_stmt(visitor: &mut impl Visit, stmt: &Stmt) {
    visitor.stmt(stmt);
    match stmt {
        Stmt::Let(binding) => walk_let(visitor, binding),
        Stmt::With(clause) => walk_with_clause(visitor, clause),
        Stmt::Return { value, .. } | Stmt::Fail { value, .. } | Stmt::Expr(value) => {
            walk_expr(visitor, value)
        }
    }
}

fn walk_let(visitor: &mut impl Visit, binding: &LetStmt) {
    walk_pattern(visitor, &binding.pattern);
    walk_body(visitor, &binding.value);
}

fn walk_body(visitor: &mut impl Visit, body: &Body) {
    match body {
        Body::Expr(expr) => walk_expr(visitor, expr),
        Body::Block(block) => walk_block(visitor, block),
    }
}

fn walk_with_clause(visitor: &mut impl Visit, clause: &WithClause) {
    if let HandlerCall::Handler { args, .. } = &clause.call {
        for arg in args {
            walk_expr(visitor, arg);
        }
    }
}

fn walk_arm(visitor: &mut impl Visit, arm: &Arm) {
    for pattern in &arm.patterns {
        walk_pattern(visitor, pattern);
    }
    if let Some(guard) = &arm.guard {
        walk_expr(visitor, guard);
    }
    walk_body(visitor, &arm.body);
}

fn walk_field_inits(visitor: &mut impl Visit, fields: &[FieldInit]) {
    for field in fields {
        match field {
            FieldInit::Field { value, .. } => {
                if let Some(value) = value {
                    walk_expr(visitor, value);
                }
            }
            FieldInit::Spread { value, .. } => walk_expr(visitor, value),
        }
    }
}

pub fn walk_expr(visitor: &mut impl Visit, expr: &Expr) {
    visitor.expr(expr);
    match &expr.kind {
        ExprKind::Literal(_) | ExprKind::Name(_) | ExprKind::Placeholder => {}
        ExprKind::Paren(inner)
        | ExprKind::Fail(inner)
        | ExprKind::Reject(inner)
        | ExprKind::Unary { operand: inner, .. } => walk_expr(visitor, inner),
        ExprKind::Binary { left, right, .. } => {
            walk_expr(visitor, left);
            walk_expr(visitor, right);
        }
        ExprKind::Pipe { head, steps } => {
            walk_expr(visitor, head);
            for step in steps {
                walk_expr(visitor, step);
            }
        }
        ExprKind::Call(call) => {
            for arg in &call.args {
                walk_expr(visitor, arg);
            }
        }
        ExprKind::Field { base, .. } => walk_expr(visitor, base),
        ExprKind::Record { fields, .. } => walk_field_inits(visitor, fields),
        ExprKind::Variant { fields, .. } => {
            if let Some(fields) = fields {
                walk_field_inits(visitor, fields);
            }
        }
        ExprKind::Array(items) => {
            for item in items {
                match item {
                    ArrayItem::Item(value) | ArrayItem::Spread { value, .. } => {
                        walk_expr(visitor, value)
                    }
                }
            }
        }
        ExprKind::Map(entries) => {
            for entry in entries {
                walk_expr(visitor, &entry.key);
                walk_expr(visitor, &entry.value);
            }
        }
        ExprKind::Set(items) => {
            for item in items {
                walk_expr(visitor, item);
            }
        }
        ExprKind::Function { body, .. } => walk_body(visitor, body),
        ExprKind::Match(matched) => {
            for scrutinee in &matched.scrutinees {
                walk_expr(visitor, scrutinee);
            }
            for arm in &matched.arms {
                walk_arm(visitor, arm);
            }
        }
        ExprKind::With { clause, body } => {
            walk_with_clause(visitor, clause);
            walk_block(visitor, body);
        }
        ExprKind::Try { call, otherwise } => {
            walk_expr(visitor, call);
            if let Some(otherwise) = otherwise {
                walk_expr(visitor, otherwise);
            }
        }
        ExprKind::Catch { call, .. } => walk_expr(visitor, call),
        ExprKind::CatchBlock(block) => walk_block(visitor, block),
        ExprKind::Transition(transition) => {
            if let TransitionTarget::State {
                fields: Some(fields),
                ..
            } = &transition.target
            {
                walk_field_inits(visitor, fields);
            }
            if let Some(set) = &transition.set {
                walk_field_inits(visitor, set);
            }
        }
    }
}

pub fn walk_pattern(visitor: &mut impl Visit, pattern: &Pattern) {
    visitor.pattern(pattern);
    match &pattern.kind {
        PatternKind::Variant {
            fields: Some(fields),
            ..
        }
        | PatternKind::Record { fields, .. } => {
            for field in &fields.fields {
                if let Some(inner) = &field.pattern {
                    walk_pattern(visitor, inner);
                }
            }
        }
        PatternKind::Array { items, .. } | PatternKind::Or(items) => {
            for item in items {
                walk_pattern(visitor, item);
            }
        }
        PatternKind::As { pattern: inner, .. } => walk_pattern(visitor, inner),
        _ => {}
    }
}

pub fn any_expr(
    program: &Program,
    user_only: impl Fn(FileId) -> bool,
    test: impl Fn(&Expr) -> bool,
) -> bool {
    struct Finder<F: Fn(&Expr) -> bool> {
        test: F,
        found: bool,
    }
    impl<F: Fn(&Expr) -> bool> Visit for Finder<F> {
        fn expr(&mut self, expr: &Expr) {
            self.found |= (self.test)(expr);
        }
    }
    let mut finder = Finder { test, found: false };
    for file in program.files.iter().filter(|file| user_only(file.file)) {
        walk_file(&mut finder, file);
    }
    finder.found
}
