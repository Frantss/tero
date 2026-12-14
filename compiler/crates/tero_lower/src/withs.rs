use tero_ast::{Binder, HandlerCall, Stmt, WithClause};
use tero_base::Span;
use tero_core::{
    Block, BlockEnd, Expr as CoreExpr, FailAction, FailExit, FailRoute, Operand, ScopeKind, TypeId,
    With,
};
use tero_types::{WithInfo, WithSource};

use crate::builder::BlockBuilder;
use crate::calls::RoutePlan;
use crate::function::FnLower;
use crate::state::{Lowered, internal, unsupported};

type Body<'b, 'l, 'a> = &'b mut dyn FnMut(&mut FnLower<'l, 'a>) -> Lowered<Block>;

impl<'l, 'a> FnLower<'l, 'a> {
    pub fn with_statement(
        &mut self,
        clause: &WithClause,
        b: &mut BlockBuilder,
        rest: &[Stmt],
        tail: bool,
        result: TypeId,
        block_span: Span,
    ) -> Lowered<CoreExpr> {
        let mut body = |this: &mut FnLower<'l, 'a>| {
            let mut inner = BlockBuilder::new(ScopeKind::Source, block_span);
            let end = this.statements(&mut inner, rest, tail, result, block_span)?;
            Ok(inner.finish(end))
        };
        self.with_expr(clause, b, result, &mut body)
    }

    pub fn with_block(
        &mut self,
        clause: &WithClause,
        block: &tero_ast::Block,
        b: &mut BlockBuilder,
        result: TypeId,
    ) -> Lowered<CoreExpr> {
        let mut body =
            |this: &mut FnLower<'l, 'a>| this.lower_block(block, ScopeKind::Source, false, result);
        self.with_expr(clause, b, result, &mut body)
    }

    fn with_expr(
        &mut self,
        clause: &WithClause,
        b: &mut BlockBuilder,
        result: TypeId,
        body: Body<'_, 'l, 'a>,
    ) -> Lowered<CoreExpr> {
        let typed = self.l.input.typed;
        let Some(info) = typed.withs.get(&clause.id) else {
            return internal("a with has no information");
        };
        match info.source {
            WithSource::Handler(def) => self.with_handler(clause, def, info, b, result, body),
            WithSource::HandlerGroup(group) => {
                let HandlerCall::Handler { args, .. } = &clause.call else {
                    return internal("a handler group is not called like a handler");
                };
                let mut operands = Vec::new();
                for arg in args {
                    operands.push(self.expr(arg, b)?);
                }
                let crate::state::GroupLines { params, lines } = self.l.group_lines(group)?;
                for (binder, operand) in params.iter().zip(operands) {
                    if let Binder::Name(name) = *binder
                        && let Some(local) = self.l.input.resolved.binders.get(&name.id).copied()
                    {
                        self.env.insert(local, operand);
                    }
                }
                self.with_lines(&lines, b, result, body)
            }
            WithSource::MachineRun(machine) => self.with_machine(clause, machine, b, result, body),
        }
    }

    fn with_machine(
        &mut self,
        clause: &WithClause,
        machine: tero_resolve::DefId,
        _b: &mut BlockBuilder,
        result: TypeId,
        body: Body<'_, 'l, 'a>,
    ) -> Lowered<CoreExpr> {
        let capability = self.l.capability(tero_types::CapRef {
            capability: machine,
            tag: None,
        });
        let handler = self.l.machine_handler(machine, capability);
        let Some(signature) = self.l.input.typed.signatures.get(&machine) else {
            return internal("a machine has no signature");
        };
        let needs = self.l.capability_set(&signature.needs);
        let mut evidence = Vec::new();
        for need in needs {
            evidence.push(self.provider(need)?);
        }
        let exit = self.current_exit();
        let _ = exit;
        let region = self.region();
        self.providers
            .push((capability, tero_core::EvidenceRef::Installed(region)));
        self.with_depth += 1;
        let inner = body(self);
        self.with_depth -= 1;
        self.providers.pop();
        Ok(CoreExpr::With(With {
            region,
            handler,
            args: Vec::new(),
            evidence,
            setup_failure: Vec::new(),
            suspends: false,
            body: inner?,
            result,
            span: clause.span,
        }))
    }

    fn with_lines(
        &mut self,
        lines: &[&WithClause],
        b: &mut BlockBuilder,
        result: TypeId,
        body: Body<'_, 'l, 'a>,
    ) -> Lowered<CoreExpr> {
        let Some((first, rest)) = lines.split_first() else {
            return internal("a handler group has no lines");
        };
        let typed = self.l.input.typed;
        let Some(info) = typed.withs.get(&first.id) else {
            return internal("a handler group line has no information");
        };
        let WithSource::Handler(def) = info.source else {
            return unsupported(
                "a handler group line that is not a handler",
                Some(first.span),
            );
        };
        let span = first.span;
        let mut nested = |this: &mut FnLower<'l, 'a>| {
            if rest.is_empty() {
                body(this)
            } else {
                let mut inner = BlockBuilder::new(ScopeKind::Source, span);
                let value = this.with_lines(rest, &mut inner, result, body)?;
                Ok(inner.finish(BlockEnd::Yield(Box::new(value))))
            }
        };
        self.with_handler(first, def, info, b, result, &mut nested)
    }

    fn with_handler(
        &mut self,
        clause: &WithClause,
        def: tero_resolve::DefId,
        info: &WithInfo,
        b: &mut BlockBuilder,
        result: TypeId,
        body: Body<'_, 'l, 'a>,
    ) -> Lowered<CoreExpr> {
        let Some(provided) = info.provides.first().copied() else {
            return internal("a with provides no capability");
        };
        let capability = self.l.capability(provided);
        let handler = self.l.handler(def, capability)?;
        let mut args = Vec::new();
        if let HandlerCall::Handler {
            args: expressions, ..
        } = &clause.call
        {
            for argument in expressions {
                args.push(self.expr(argument, b)?);
            }
        }
        let mut evidence = Vec::new();
        for cap in self.l.handler_need_set(def)? {
            let needed = self.l.capability(cap);
            evidence.push(self.provider(needed)?);
        }
        let fails = self.l.failures_in_order(&info.setup_fails, &self.subst)?;
        let exit = self.current_exit();
        let setup_failure: Vec<FailRoute> = fails
            .iter()
            .map(|failure| FailRoute {
                failure: *failure,
                action: FailAction::Exit(exit),
            })
            .collect();
        let _ = RoutePlan::Unmarked;
        let region = self.region();
        self.providers
            .push((capability, tero_core::EvidenceRef::Installed(region)));
        self.with_depth += 1;
        let inner = body(self);
        self.with_depth -= 1;
        self.providers.pop();
        let _: Option<&FailExit> = None;
        let _: Option<&Operand> = None;
        Ok(CoreExpr::With(With {
            region,
            handler,
            args,
            evidence,
            setup_failure,
            suspends: false,
            body: inner?,
            result,
            span: clause.span,
        }))
    }
}
