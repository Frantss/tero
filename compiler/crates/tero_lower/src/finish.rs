use tero_core::{Block, BlockEnd, Call, Callee, Expr, FailAction, Function, Stmt, SuiteId, With};

pub trait NodeVisit {
    fn call(&mut self, _call: &mut Call) {}
    fn with(&mut self, _with: &mut With) {}
    fn map(&mut self, _action: &mut FailAction) {}
    fn check(&mut self, _suite: SuiteId) {}
}

pub fn walk_function(function: &mut Function, visit: &mut dyn NodeVisit) {
    walk_block(&mut function.body, visit);
}

fn walk_routes(routes: &mut [tero_core::FailRoute], visit: &mut dyn NodeVisit) {
    for route in routes {
        visit.map(&mut route.action);
    }
}

fn walk_call(call: &mut Call, visit: &mut dyn NodeVisit) {
    walk_routes(&mut call.on_failure, visit);
    visit.call(call);
}

pub fn walk_block(block: &mut Block, visit: &mut dyn NodeVisit) {
    for statement in &mut block.statements {
        match statement {
            Stmt::Let { value, .. } | Stmt::Do { value, .. } => walk_expr(value, visit),
        }
    }
    match &mut block.end {
        BlockEnd::Yield(expr) => walk_expr(expr, visit),
        BlockEnd::TailCall(tail) => walk_call(&mut tail.call, visit),
        BlockEnd::Fail { .. } | BlockEnd::Unreachable(_) => {}
    }
}

fn walk_expr(expr: &mut Expr, visit: &mut dyn NodeVisit) {
    match expr {
        Expr::Call(call) => walk_call(call, visit),
        Expr::Switch(switch) => {
            for case in &mut switch.cases {
                walk_block(&mut case.body, visit);
            }
            if let Some(default) = &mut switch.default {
                walk_block(default, visit);
            }
        }
        Expr::If {
            then, otherwise, ..
        } => {
            walk_block(then, visit);
            walk_block(otherwise, visit);
        }
        Expr::Block(block) => walk_block(block, visit),
        Expr::With(with) => {
            walk_routes(&mut with.setup_failure, visit);
            visit.with(with);
            walk_block(&mut with.body, visit);
        }
        Expr::Catch(catch) => walk_block(&mut catch.body, visit),
        Expr::Check { suite, .. } => visit.check(*suite),
        Expr::Undecided { operation, .. } => walk_expr(operation, visit),
        _ => {}
    }
}

pub fn remap_slots(functions: &mut [Function], remap: &[Vec<u32>]) {
    struct Patch<'r> {
        remap: &'r [Vec<u32>],
    }
    impl NodeVisit for Patch<'_> {
        fn call(&mut self, call: &mut Call) {
            if let Callee::Operation {
                capability,
                operation,
                ..
            } = &mut call.callee
            {
                *operation = self.remap[capability.0 as usize][*operation as usize];
            }
        }
    }
    let mut patch = Patch { remap };
    for function in functions.iter_mut() {
        walk_function(function, &mut patch);
    }
}
