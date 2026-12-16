use std::collections::HashMap;

use tero_ast::{
    Binder, Block as AstBlock, Body, CheckStmt, Expr, ExprKind, LetStmt, Param, PatternKind, Stmt,
    TestStmt,
};
use tero_base::Span;
use tero_core::{
    Block, BlockEnd, CapabilityId, EvidenceRef, Expr as CoreExpr, FailExit, FunctionId, Literal,
    LocalId as CoreLocal, Operand, Ownership, RegionId, ScopeKind, TypeId, TypeKind,
};
use tero_resolve::{DefId, LocalId as SourceLocal};

use crate::builder::{BlockBuilder, FunctionBuilder};
use crate::state::{Lowered, Lowering, Subst, internal};

#[derive(Clone, Copy)]
pub enum Step<'s> {
    Stmt(&'s Stmt),
    Check(&'s CheckStmt),
}

impl<'s> Step<'s> {
    pub fn of(statement: &'s TestStmt) -> Step<'s> {
        match statement {
            TestStmt::Stmt(stmt) => Step::Stmt(stmt),
            TestStmt::Check(check) => Step::Check(check),
        }
    }
}

pub struct FnLower<'l, 'a> {
    pub l: &'l mut Lowering<'a>,
    pub builder: FunctionBuilder,
    pub subst: Subst,
    pub env: HashMap<SourceLocal, Operand>,
    pub providers: Vec<(CapabilityId, EvidenceRef)>,
    pub exits: Vec<FailExit>,
    pub with_depth: u32,
    pub catch_depth: u32,
    pub tail_failures: Option<Vec<TypeId>>,
    pub source: String,
    pub closure_count: u32,
    pub closure_defs: HashMap<CoreLocal, FunctionId>,
    pub callback_params: HashMap<CoreLocal, usize>,
    pub bits: Vec<bool>,
    pub placeholder: Option<Operand>,
    pub call_source: Option<Operand>,
    pub owner: DefId,
    pub self_id: FunctionId,
    pub machine: Option<crate::machines::MachineBody>,
}

impl<'l, 'a> FnLower<'l, 'a> {
    pub fn new(
        l: &'l mut Lowering<'a>,
        owner: DefId,
        self_id: FunctionId,
        source: String,
        subst: Subst,
        bits: Vec<bool>,
    ) -> FnLower<'l, 'a> {
        FnLower {
            l,
            builder: FunctionBuilder::default(),
            subst,
            env: HashMap::new(),
            providers: Vec::new(),
            exits: vec![FailExit::Function],
            with_depth: 0,
            catch_depth: 0,
            tail_failures: None,
            source,
            closure_count: 0,
            closure_defs: HashMap::new(),
            callback_params: HashMap::new(),
            bits,
            placeholder: None,
            call_source: None,
            owner,
            self_id,
            machine: None,
        }
    }

    pub fn current_exit(&self) -> FailExit {
        *self.exits.last().expect("an exit")
    }

    pub fn expr_type(&mut self, node: tero_ast::NodeId) -> Lowered<TypeId> {
        if self.l.input.typed.machine_outcomes.contains(&node)
            && let Some(outcome) = self.machine_outcome_type()
        {
            return Ok(outcome);
        }
        let Some(ty) = self.l.input.typed.expr_types.get(&node).copied() else {
            return internal(format!("expression {node:?} has no type"));
        };
        self.l.ty(ty, &self.subst)
    }

    pub fn local_type(&mut self, local: SourceLocal) -> Lowered<TypeId> {
        let Some(ty) = self.l.input.typed.local_types.get(&local).copied() else {
            return internal(format!(
                "local {} has no type",
                self.l.input.resolved.local(local).name
            ));
        };
        self.l.ty(ty, &self.subst)
    }

    pub fn declare(&mut self, name: &str, ty: TypeId, span: Span) -> CoreLocal {
        self.builder.local(name, ty, Ownership::Borrowed, span)
    }

    pub fn bind(
        &mut self,
        b: &mut BlockBuilder,
        name: &str,
        ty: TypeId,
        value: CoreExpr,
        span: Span,
    ) -> Operand {
        let local = b.bind(&mut self.builder, name, ty, Ownership::Owned, value, span);
        Operand::Local {
            local,
            last_use: false,
        }
    }

    pub fn emit(
        &mut self,
        b: &mut BlockBuilder,
        discard: bool,
        name: &str,
        ty: TypeId,
        value: CoreExpr,
        span: Span,
    ) -> Operand {
        if matches!(self.l.types[ty.0 as usize].kind, tero_core::TypeKind::Never) {
            b.diverge(value, span);
            self.l.literal_operand(Literal::Unit)
        } else if discard {
            b.run(value, span);
            self.l.literal_operand(Literal::Unit)
        } else {
            self.bind(b, name, ty, value, span)
        }
    }

    pub fn rename(&mut self, operand: &Operand, name: &str) {
        if let Operand::Local { local, .. } = operand {
            let decl = &mut self.builder.locals[local.0 as usize];
            if decl.name.starts_with('_') {
                decl.name = name.to_string();
            }
        }
    }

    pub fn lower_block(
        &mut self,
        block: &AstBlock,
        scope: ScopeKind,
        tail: bool,
        result: TypeId,
    ) -> Lowered<Block> {
        let mut b = BlockBuilder::new(scope, block.span);
        let end = self.statements(&mut b, &block.statements, tail, result, block.span)?;
        Ok(b.finish(end))
    }

    pub fn lower_steps(
        &mut self,
        steps: &[Step],
        span: Span,
        scope: ScopeKind,
        tail: bool,
        result: TypeId,
    ) -> Lowered<Block> {
        let mut b = BlockBuilder::new(scope, span);
        let end = self.steps(&mut b, steps, tail, result, span)?;
        Ok(b.finish(end))
    }

    pub fn declare_params(
        &mut self,
        params: &[Param],
        types: &[tero_types::TyId],
        subst: &Subst,
    ) -> Lowered<Vec<CoreLocal>> {
        let mut locals = Vec::new();
        let mut callback_position = 0;
        for (position, param) in params.iter().enumerate() {
            let ty = self.l.ty(types[position], subst)?;
            let (text, span) = match &param.binder {
                Binder::Name(name) => (name.text.clone(), name.span),
                Binder::Wildcard(span) => ("_".to_string(), *span),
            };
            let local = self.declare(&text, ty, span);
            if let Binder::Name(name) = &param.binder
                && let Some(source_local) = self.l.input.resolved.binders.get(&name.id).copied()
            {
                self.env.insert(
                    source_local,
                    Operand::Local {
                        local,
                        last_use: false,
                    },
                );
            }
            if matches!(self.l.types[ty.0 as usize].kind, TypeKind::Function { .. }) {
                self.callback_params.insert(local, callback_position);
                callback_position += 1;
            }
            locals.push(local);
        }
        Ok(locals)
    }

    pub fn statements(
        &mut self,
        b: &mut BlockBuilder,
        statements: &[Stmt],
        tail: bool,
        result: TypeId,
        block_span: Span,
    ) -> Lowered<BlockEnd> {
        let steps: Vec<Step> = statements.iter().map(Step::Stmt).collect();
        self.steps(b, &steps, tail, result, block_span)
    }

    pub fn steps(
        &mut self,
        b: &mut BlockBuilder,
        steps: &[Step],
        tail: bool,
        result: TypeId,
        block_span: Span,
    ) -> Lowered<BlockEnd> {
        let unit_result = matches!(
            self.l.types[result.0 as usize].kind,
            tero_core::TypeKind::Unit
        );
        for (index, step) in steps.iter().enumerate() {
            let last = index + 1 == steps.len();
            let statement = match step {
                Step::Stmt(statement) => *statement,
                Step::Check(check) => {
                    self.check_statement(b, check)?;
                    continue;
                }
            };
            match statement {
                Stmt::Let(binding) => self.let_statement(b, binding)?,
                Stmt::Expr(expr) => {
                    if last && tail && unit_result {
                        return self.tail_end(expr, b);
                    }
                    if last && unit_result && !tail {
                        self.expr_ctx(expr, b, true)?;
                        return Ok(self.unit_end(b));
                    }
                    self.expr_ctx(expr, b, true)?;
                }
                Stmt::Return { value, .. } => {
                    if tail {
                        return self.tail_end(value, b);
                    }
                    let operand = self.expr(value, b)?;
                    return Ok(BlockEnd::Yield(Box::new(CoreExpr::Operand(operand))));
                }
                Stmt::Fail { value, span } => return self.fail_end(value, *span, b),
                Stmt::With(clause) => {
                    let rest = &steps[index + 1..];
                    let span = clause.span;
                    let value = self.with_statement(clause, b, rest, tail, result, block_span)?;
                    let _ = span;
                    return Ok(BlockEnd::Yield(Box::new(value)));
                }
            }
        }
        if unit_result {
            Ok(self.unit_end(b))
        } else {
            Ok(BlockEnd::Unreachable(block_span))
        }
    }

    fn unit_end(&mut self, _b: &mut BlockBuilder) -> BlockEnd {
        BlockEnd::Yield(Box::new(CoreExpr::Operand(
            self.l.literal_operand(Literal::Unit),
        )))
    }

    pub fn fail_end(
        &mut self,
        value: &Expr,
        span: Span,
        b: &mut BlockBuilder,
    ) -> Lowered<BlockEnd> {
        let failure = self.expr_type(value.id)?;
        let operand = self.expr(value, b)?;
        Ok(BlockEnd::Fail {
            value: operand,
            failure,
            exit: self.current_exit(),
            span,
        })
    }

    pub fn let_statement_public(&mut self, b: &mut BlockBuilder, binding: &LetStmt) -> Lowered<()> {
        self.let_statement(b, binding)
    }

    fn let_statement(&mut self, b: &mut BlockBuilder, binding: &LetStmt) -> Lowered<()> {
        let pattern = &binding.pattern;
        let discard = matches!(pattern.kind, PatternKind::Wildcard);
        let operand = match &binding.value {
            Body::Expr(expr) => self.expr_ctx(expr, b, discard)?,
            Body::Block(block) => {
                let result = match self.l.input.typed.pattern_types.get(&pattern.id).copied() {
                    Some(ty) => self.l.ty(ty, &self.subst)?,
                    None => return internal("a let pattern has no type"),
                };
                let inner = self.lower_block(block, ScopeKind::Source, false, result)?;
                self.emit(
                    b,
                    discard,
                    "_block",
                    result,
                    CoreExpr::Block(inner),
                    block.span,
                )
            }
        };
        self.bind_pattern(b, pattern, operand)
    }

    pub fn bind_pattern(
        &mut self,
        b: &mut BlockBuilder,
        pattern: &tero_ast::Pattern,
        operand: Operand,
    ) -> Lowered<()> {
        match &pattern.kind {
            PatternKind::Wildcard => Ok(()),
            PatternKind::Bind(name) => {
                let Some(local) = self.l.input.resolved.binders.get(&name.id).copied() else {
                    return internal(format!("binder {} is not resolved", name.text));
                };
                self.rename(&operand, &name.text);
                self.env.insert(local, operand);
                Ok(())
            }
            _ => {
                let Some(plan) = self.l.input.typed.matches.get(&pattern.id) else {
                    return internal("a let pattern has no decision plan");
                };
                self.apply_irrefutable(b, plan, operand)
            }
        }
    }

    pub fn tail_end(&mut self, expr: &Expr, b: &mut BlockBuilder) -> Lowered<BlockEnd> {
        match &expr.kind {
            ExprKind::Paren(inner) => self.tail_end(inner, b),
            ExprKind::Fail(inner) => self.fail_end(inner, expr.span, b),
            ExprKind::Match(m) => {
                let value = self.match_expr(expr, m, b, true)?;
                Ok(BlockEnd::Yield(Box::new(value)))
            }
            ExprKind::Call(_) | ExprKind::Try { .. } | ExprKind::Pipe { .. } => {
                if let Some(end) = self.tail_call_end(expr, b)? {
                    return Ok(end);
                }
                let operand = self.expr(expr, b)?;
                Ok(BlockEnd::Yield(Box::new(CoreExpr::Operand(operand))))
            }
            _ => {
                let operand = self.expr(expr, b)?;
                Ok(BlockEnd::Yield(Box::new(CoreExpr::Operand(operand))))
            }
        }
    }

    pub fn region(&mut self) -> RegionId {
        self.builder.region()
    }
}
