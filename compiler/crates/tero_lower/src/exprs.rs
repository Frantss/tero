use tero_ast::{
    ArrayItem, BinaryOp, Expr, ExprKind, FieldInit, Literal as AstLiteral, TextPart as AstTextPart,
    UnaryOp,
};
use tero_base::Span;
use tero_core::{
    BlockEnd, Catch, Element, Expr as CoreExpr, FailExit, GrowOp, Literal, Operand, PrimOp,
    ScopeKind, TextPart, TypeId, TypeKind,
};
use tero_resolve::{DefKind, Res};
use tero_rules::{expressions, memory};
use tero_types::TypeDefKind;

use crate::builder::BlockBuilder;
use crate::calls::RoutePlan;
use crate::function::FnLower;
use crate::state::{Lowered, internal};

type FieldValues = (Option<Operand>, Vec<(u32, Operand)>);

impl FnLower<'_, '_> {
    pub fn expr(&mut self, e: &Expr, b: &mut BlockBuilder) -> Lowered<Operand> {
        self.expr_ctx(e, b, false)
    }

    pub fn expr_ctx(&mut self, e: &Expr, b: &mut BlockBuilder, discard: bool) -> Lowered<Operand> {
        self.expr_kind(e, b, discard)
            .map_err(|error| error.at(e.span))
    }

    fn expr_kind(&mut self, e: &Expr, b: &mut BlockBuilder, discard: bool) -> Lowered<Operand> {
        match &e.kind {
            ExprKind::Literal(literal) => self.literal(literal, e, b),
            ExprKind::Name(name) => self.name_operand(name),
            ExprKind::Placeholder => match &self.placeholder {
                Some(operand) => Ok(operand.clone()),
                None => internal("a placeholder outside a pipe"),
            },
            ExprKind::Paren(inner) => self.expr_ctx(inner, b, discard),
            ExprKind::Unary { op, operand } => self.unary(e, *op, operand, b),
            ExprKind::Binary {
                op, left, right, ..
            } => self.binary(e, *op, left, right, b),
            ExprKind::Pipe { head, steps } => self.pipe(e, head, steps, b, discard),
            ExprKind::Call(call) => {
                let built = self.build_call(e, call, &RoutePlan::Unmarked, b)?;
                self.finish_built(e, built, b, discard)
            }
            ExprKind::Field { base, field } => self.field_read(e, base, field, b),
            ExprKind::Record { fields, .. } => self.record_value(e, fields, b),
            ExprKind::Variant {
                variant, fields, ..
            } => self.variant_value(e, variant, fields.as_deref(), b),
            ExprKind::Array(items) => self.array_value(e, items, b),
            ExprKind::Map(entries) => {
                let ty = self.expr_type(e.id)?;
                let mut lowered = Vec::new();
                for entry in entries {
                    let key = self.expr(&entry.key, b)?;
                    let value = self.expr(&entry.value, b)?;
                    lowered.push((key, value));
                }
                Ok(self.bind(
                    b,
                    "_map",
                    ty,
                    CoreExpr::Map {
                        ty,
                        entries: lowered,
                    },
                    e.span,
                ))
            }
            ExprKind::Set(items) => {
                let ty = self.expr_type(e.id)?;
                let mut lowered = Vec::new();
                for item in items {
                    lowered.push(self.expr(item, b)?);
                }
                Ok(self.bind(b, "_set", ty, CoreExpr::Set { ty, items: lowered }, e.span))
            }
            ExprKind::Function { params, body } => {
                let parts = self.function_value(e, params, body, b)?;
                let ty = self.expr_type(e.id)?;
                let function = parts.function;
                let operand = self.bind(
                    b,
                    "_closure",
                    ty,
                    CoreExpr::Closure {
                        function,
                        captures: parts.captures,
                        evidence: parts.evidence,
                    },
                    e.span,
                );
                if let Operand::Local { local, .. } = &operand {
                    self.closure_defs.insert(*local, function);
                }
                Ok(operand)
            }
            ExprKind::Match(m) => {
                let value = self.match_expr(e, m, b, false)?;
                let ty = self.expr_type(e.id)?;
                Ok(self.emit(b, discard, "_match", ty, value, e.span))
            }
            ExprKind::With { clause, body } => {
                let ty = self.expr_type(e.id)?;
                let value = self.with_block(clause, body, b, ty)?;
                Ok(self.emit(b, discard, "_with", ty, value, e.span))
            }
            ExprKind::Fail(inner) => {
                let ty = self.expr_type(e.id)?;
                let mut inner_block = BlockBuilder::new(ScopeKind::Synthetic, e.span);
                let end = self.fail_end(inner, e.span, &mut inner_block)?;
                let block = inner_block.finish(end);
                Ok(self.bind(b, "_fail", ty, CoreExpr::Block(block), e.span))
            }
            ExprKind::Try { call, otherwise } => {
                self.try_expr(e, call, otherwise.as_deref(), b, discard)
            }
            ExprKind::Catch { call, .. } => {
                let outer = self.current_exit();
                self.catch_call(e, call, outer, b)
            }
            ExprKind::CatchBlock(block) => self.catch_block(e, block, b),
            ExprKind::Transition(transition) => self.transition_value(e, transition, b),
            ExprKind::Reject(reason) => self.reject_value(e, reason, b),
        }
    }

    pub fn finish_built(
        &mut self,
        e: &Expr,
        value: CoreExpr,
        b: &mut BlockBuilder,
        discard: bool,
    ) -> Lowered<Operand> {
        let ty = self.expr_type(e.id)?;
        Ok(self.emit(b, discard, "_call", ty, value, e.span))
    }

    pub fn name_operand(&mut self, name: &tero_ast::Name) -> Lowered<Operand> {
        match self.l.input.resolved.res(name.id) {
            Some(Res::Local(local)) => match self.env.get(&local) {
                Some(operand) => Ok(operand.clone()),
                None => internal(format!("local {} is not bound here", name.text)),
            },
            Some(Res::Def(def)) => {
                if matches!(self.l.def(def).kind, DefKind::Constant) {
                    Ok(Operand::Constant(self.l.constant(def)?))
                } else {
                    internal(format!("name {} is not a value", name.text))
                }
            }
            Some(Res::Context) => self.context_operand(),
            _ => internal(format!("name {} is not resolved", name.text)),
        }
    }

    fn literal(
        &mut self,
        literal: &AstLiteral,
        e: &Expr,
        b: &mut BlockBuilder,
    ) -> Lowered<Operand> {
        Ok(match literal {
            AstLiteral::Int { magnitude } => {
                let Ok(value) = i64::try_from(*magnitude) else {
                    return internal("an Int literal outside the 64-bit range");
                };
                self.l.literal_operand(Literal::Int(value))
            }
            AstLiteral::Float(value) => self.l.literal_operand(Literal::Float(*value)),
            AstLiteral::Decimal(value) => self.l.literal_operand(Literal::Decimal(*value)),
            AstLiteral::Bool(value) => self.l.literal_operand(Literal::Bool(*value)),
            AstLiteral::Unit => self.l.literal_operand(Literal::Unit),
            AstLiteral::Time(value) => self.l.literal_operand(Literal::Time(value.clone())),
            AstLiteral::String(text) => {
                if text
                    .parts
                    .iter()
                    .all(|part| matches!(part, AstTextPart::Text(_)))
                {
                    let mut joined = String::new();
                    for part in &text.parts {
                        if let AstTextPart::Text(piece) = part {
                            joined.push_str(piece);
                        }
                    }
                    self.l.literal_operand(Literal::String(joined))
                } else {
                    let mut parts = Vec::new();
                    for part in &text.parts {
                        match part {
                            AstTextPart::Text(piece) => parts.push(TextPart::Text(piece.clone())),
                            AstTextPart::Interpolation { root, fields, .. } => {
                                let (value, ty) =
                                    self.interpolation_value(root, fields, b, e.span)?;
                                parts.push(TextPart::Value { value, ty });
                            }
                        }
                    }
                    let ty = self.l.string_type();
                    self.bind(b, "_text", ty, CoreExpr::Interpolate { parts }, e.span)
                }
            }
        })
    }

    fn interpolation_value(
        &mut self,
        root: &tero_ast::Name,
        fields: &[tero_ast::Name],
        b: &mut BlockBuilder,
        span: Span,
    ) -> Lowered<(Operand, TypeId)> {
        let mut value = self.name_operand(root)?;
        let mut ty = match &value {
            Operand::Local { local, .. } => self.builder.locals[local.0 as usize].ty,
            Operand::Literal(literal) => self.l.literal_type(literal),
            Operand::Constant(constant) => self.l.constants[constant.0 as usize].ty,
        };
        for field in fields {
            let (next, next_ty) = self.project_field(value, ty, field, b, span)?;
            value = next;
            ty = next_ty;
        }
        Ok((value, ty))
    }

    fn project_field(
        &mut self,
        value: Operand,
        ty: TypeId,
        field: &tero_ast::Name,
        b: &mut BlockBuilder,
        span: Span,
    ) -> Lowered<(Operand, TypeId)> {
        let Some(reference) = self.l.input.typed.fields.get(&field.id).copied() else {
            return internal(format!("field {} has no resolution", field.text));
        };
        if let Some(info) = self.l.input.typed.type_defs.get(&reference.owner)
            && matches!(info.kind, TypeDefKind::Brand(_))
        {
            return Ok((value, ty));
        }
        if let TypeKind::Time(kind) = self.l.types[ty.0 as usize].kind {
            return self.project_time_field(value, ty, kind, reference.index, b, span);
        }
        let TypeKind::Record { fields } = self.l.types[ty.0 as usize].kind.clone() else {
            return internal(format!(
                "field {} read from a type that is not a record",
                field.text
            ));
        };
        let Some(def) = fields.get(reference.index as usize) else {
            return internal("field index out of range");
        };
        let field_type = def.ty;
        let name = def.name.clone();
        let operand = self.bind(
            b,
            &name,
            field_type,
            CoreExpr::Field {
                value,
                ty,
                field: reference.index,
            },
            span,
        );
        Ok((operand, field_type))
    }

    fn project_time_field(
        &mut self,
        value: Operand,
        ty: TypeId,
        kind: tero_core::TimeKind,
        index: u32,
        b: &mut BlockBuilder,
        span: Span,
    ) -> Lowered<(Operand, TypeId)> {
        let Some(field) = tero_core::time_kind_fields(kind).get(index as usize) else {
            return internal("a time field index is out of range");
        };
        let result = match field.kind {
            tero_library::FieldKind::Int => self.l.int_type(),
            tero_library::FieldKind::Bool => self.l.bool_type(),
            tero_library::FieldKind::String => self.l.string_type(),
            tero_library::FieldKind::TimeZone => {
                let def = self
                    .l
                    .input
                    .typed
                    .builtins
                    .map(|builtins| builtins.time_zone);
                match def {
                    Some(def) => self.l.named_type(def, Vec::new())?,
                    None => return internal("no TimeZone type"),
                }
            }
        };
        let operand = self.bind(
            b,
            field.name,
            result,
            CoreExpr::TimeField {
                value,
                ty,
                field: index,
            },
            span,
        );
        Ok((operand, result))
    }

    fn field_read(
        &mut self,
        e: &Expr,
        base: &Expr,
        field: &tero_ast::Name,
        b: &mut BlockBuilder,
    ) -> Lowered<Operand> {
        let value = self.expr(base, b)?;
        let ty = self.operand_type(&value);
        let (operand, _) = self.project_field(value, ty, field, b, e.span)?;
        Ok(operand)
    }

    pub fn operand_type(&mut self, operand: &Operand) -> TypeId {
        match operand {
            Operand::Local { local, .. } => self.builder.locals[local.0 as usize].ty,
            Operand::Literal(literal) => self.l.literal_type(literal),
            Operand::Constant(constant) => self.l.constants[constant.0 as usize].ty,
        }
    }

    fn unary(
        &mut self,
        e: &Expr,
        op: UnaryOp,
        operand: &Expr,
        b: &mut BlockBuilder,
    ) -> Lowered<Operand> {
        let ty = self.expr_type(e.id)?;
        match op {
            UnaryOp::Not => {
                let value = self.expr(operand, b)?;
                Ok(self.bind(
                    b,
                    "_not",
                    ty,
                    CoreExpr::Prim {
                        op: PrimOp::Not,
                        args: vec![value],
                        defect: None,
                    },
                    e.span,
                ))
            }
            UnaryOp::Negate => {
                let value = self.expr(operand, b)?;
                match (&value, &self.l.types[ty.0 as usize].kind) {
                    (Operand::Literal(Literal::Int(number)), _) => {
                        Ok(Operand::Literal(Literal::Int(-*number)))
                    }
                    (Operand::Literal(Literal::Float(number)), _) => {
                        Ok(Operand::Literal(Literal::Float(-*number)))
                    }
                    (_, TypeKind::Int) => Ok(self.bind(
                        b,
                        "_negated",
                        ty,
                        CoreExpr::Prim {
                            op: PrimOp::IntNegate,
                            args: vec![value],
                            defect: Some(tero_core::DefectSite {
                                rule: expressions::arithmetic::NEGATE_OVERFLOW,
                                span: e.span,
                            }),
                        },
                        e.span,
                    )),
                    (_, TypeKind::Float) => Ok(self.bind(
                        b,
                        "_negated",
                        ty,
                        CoreExpr::Prim {
                            op: PrimOp::FloatNegate,
                            args: vec![value],
                            defect: None,
                        },
                        e.span,
                    )),
                    (_, TypeKind::Decimal) => Ok(self.bind(
                        b,
                        "_negated",
                        ty,
                        CoreExpr::Prim {
                            op: PrimOp::DecimalNegate,
                            args: vec![value],
                            defect: None,
                        },
                        e.span,
                    )),
                    _ => internal("negation of a type that is not a number"),
                }
            }
        }
    }

    fn binary(
        &mut self,
        e: &Expr,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        b: &mut BlockBuilder,
    ) -> Lowered<Operand> {
        let ty = self.expr_type(e.id)?;
        if matches!(op, BinaryOp::And | BinaryOp::Or) {
            return self.short_circuit(e, op, left, right, b, ty);
        }
        let first = self.expr(left, b)?;
        let second = self.expr(right, b)?;
        if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual)
            && let (Operand::Constant(a), Operand::Constant(b)) = (&first, &second)
            && a == b
            && self.l.constants[a.0 as usize].value.is_reflexive()
        {
            return Ok(self.l.literal_operand(Literal::Bool(op == BinaryOp::Equal)));
        }
        let operand_type = self.operand_type(&first);
        let kind = self.l.types[operand_type.0 as usize].kind.clone();
        let arithmetic = |int: PrimOp, float: PrimOp, decimal: PrimOp| match kind {
            TypeKind::Int => Some((int, true)),
            TypeKind::Float => Some((float, false)),
            TypeKind::Decimal => Some((decimal, false)),
            _ => None,
        };
        let (prim, checked) = match op {
            BinaryOp::Add => arithmetic(PrimOp::IntAdd, PrimOp::FloatAdd, PrimOp::DecimalAdd),
            BinaryOp::Subtract => arithmetic(
                PrimOp::IntSubtract,
                PrimOp::FloatSubtract,
                PrimOp::DecimalSubtract,
            ),
            BinaryOp::Multiply => arithmetic(
                PrimOp::IntMultiply,
                PrimOp::FloatMultiply,
                PrimOp::DecimalMultiply,
            ),
            BinaryOp::Divide => arithmetic(
                PrimOp::IntDivide,
                PrimOp::FloatDivide,
                PrimOp::DecimalDivide,
            ),
            BinaryOp::Equal => Some((PrimOp::Equal(operand_type), false)),
            BinaryOp::NotEqual => Some((PrimOp::NotEqual(operand_type), false)),
            BinaryOp::Less => Some((PrimOp::Less(operand_type), false)),
            BinaryOp::LessEqual => Some((PrimOp::LessEqual(operand_type), false)),
            BinaryOp::Greater => Some((PrimOp::Greater(operand_type), false)),
            BinaryOp::GreaterEqual => Some((PrimOp::GreaterEqual(operand_type), false)),
            BinaryOp::And | BinaryOp::Or => None,
        }
        .ok_or(())
        .or_else(|_| internal("an operator on a type it does not apply to"))?;
        let ordering = matches!(
            op,
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual
        );
        let defect = if checked {
            Some(tero_core::DefectSite {
                rule: memory::defect::OVERFLOW,
                span: e.span,
            })
        } else if ordering && matches!(kind, TypeKind::Time(tero_core::TimeKind::Duration)) {
            Some(tero_core::DefectSite {
                rule: expressions::comparison::DURATION_ORDER,
                span: e.span,
            })
        } else {
            None
        };
        let mut value = CoreExpr::Prim {
            op: prim,
            args: vec![first, second],
            defect,
        };
        if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) && self.holds_collection(operand_type)
        {
            self.l.undecided.push(tero_core::UndecidedUse {
                rule: expressions::comparison::COLLECTIONS,
                span: e.span,
            });
            value = CoreExpr::Undecided {
                rule: expressions::comparison::COLLECTIONS,
                span: e.span,
                operation: Box::new(value),
            };
        }
        Ok(self.bind(b, "_value", ty, value, e.span))
    }

    fn holds_collection(&self, ty: TypeId) -> bool {
        let mut seen = std::collections::HashSet::new();
        let mut stack = vec![ty];
        while let Some(next) = stack.pop() {
            if !seen.insert(next) {
                continue;
            }
            match &self.l.types[next.0 as usize].kind {
                TypeKind::Array(_) | TypeKind::Map(..) | TypeKind::Set(_) => return true,
                TypeKind::Record { fields } => stack.extend(fields.iter().map(|f| f.ty)),
                TypeKind::Sum { variants } => {
                    for variant in variants {
                        stack.extend(variant.fields.iter().map(|f| f.ty));
                    }
                }
                TypeKind::Union { members } => stack.extend(members.iter().copied()),
                _ => {}
            }
        }
        false
    }

    fn short_circuit(
        &mut self,
        e: &Expr,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        b: &mut BlockBuilder,
        ty: TypeId,
    ) -> Lowered<Operand> {
        let condition = self.expr(left, b)?;
        let mut evaluated = BlockBuilder::new(ScopeKind::Synthetic, right.span);
        let value = self.expr(right, &mut evaluated)?;
        let evaluated = evaluated.finish(BlockEnd::Yield(Box::new(CoreExpr::Operand(value))));
        let constant = matches!(op, BinaryOp::Or);
        let skipped =
            BlockBuilder::new(ScopeKind::Synthetic, e.span).finish(BlockEnd::Yield(Box::new(
                CoreExpr::Operand(self.l.literal_operand(Literal::Bool(constant))),
            )));
        let (then, otherwise) = if matches!(op, BinaryOp::And) {
            (evaluated, skipped)
        } else {
            (skipped, evaluated)
        };
        Ok(self.bind(
            b,
            "_logic",
            ty,
            CoreExpr::If {
                condition,
                then,
                otherwise,
                result: ty,
            },
            e.span,
        ))
    }

    fn field_inits(&mut self, fields: &[FieldInit], b: &mut BlockBuilder) -> Lowered<FieldValues> {
        let mut spread = None;
        let mut values = Vec::new();
        for field in fields {
            match field {
                FieldInit::Spread { value, .. } => spread = Some(self.expr(value, b)?),
                FieldInit::Field { name, value } => {
                    let Some(reference) = self.l.input.typed.fields.get(&name.id).copied() else {
                        return internal(format!("field {} has no resolution", name.text));
                    };
                    let operand = match value {
                        Some(value) => self.expr(value, b)?,
                        None => self.name_operand(name)?,
                    };
                    values.push((reference.index, operand));
                }
            }
        }
        Ok((spread, values))
    }

    fn record_value(
        &mut self,
        e: &Expr,
        fields: &[FieldInit],
        b: &mut BlockBuilder,
    ) -> Lowered<Operand> {
        let ty = self.expr_type(e.id)?;
        let (spread, mut values) = self.field_inits(fields, b)?;
        if let Some(reference) = self.l.input.typed.fields.get(&field_id(fields)).copied()
            && let Some(info) = self.l.input.typed.type_defs.get(&reference.owner)
            && matches!(info.kind, TypeDefKind::Brand(_))
        {
            return match values.pop() {
                Some((_, operand)) => Ok(operand),
                None => internal("a brand value without its value"),
            };
        }
        if let Some(base) = spread {
            return Ok(self.bind(
                b,
                "_record",
                ty,
                CoreExpr::RecordUpdate {
                    ty,
                    base,
                    fields: values,
                    consumes: false,
                },
                e.span,
            ));
        }
        values.sort_by_key(|(index, _)| *index);
        let operands = values.into_iter().map(|(_, operand)| operand).collect();
        Ok(self.bind(
            b,
            "_record",
            ty,
            CoreExpr::Record {
                ty,
                fields: operands,
            },
            e.span,
        ))
    }

    fn variant_value(
        &mut self,
        e: &Expr,
        variant: &tero_ast::Name,
        fields: Option<&[FieldInit]>,
        b: &mut BlockBuilder,
    ) -> Lowered<Operand> {
        let ty = self.expr_type(e.id)?;
        let Some(Res::Def(def)) = self.l.input.resolved.res(variant.id) else {
            return internal(format!("variant {} is not resolved", variant.text));
        };
        let (DefKind::Variant { index, .. } | DefKind::State { index, .. }) = self.l.def(def).kind
        else {
            return internal(format!("{} is not a variant", variant.text));
        };
        let mut operands = Vec::new();
        if let Some(fields) = fields {
            let (_, mut values) = self.field_inits(fields, b)?;
            values.sort_by_key(|(index, _)| *index);
            operands = values.into_iter().map(|(_, operand)| operand).collect();
        }
        Ok(self.bind(
            b,
            "_variant",
            ty,
            CoreExpr::Variant {
                ty,
                variant: index,
                fields: operands,
            },
            e.span,
        ))
    }

    fn array_value(
        &mut self,
        e: &Expr,
        items: &[ArrayItem],
        b: &mut BlockBuilder,
    ) -> Lowered<Operand> {
        let ty = self.expr_type(e.id)?;
        let mut elements = Vec::new();
        for item in items {
            match item {
                ArrayItem::Item(value) => elements.push(Element::Item(self.expr(value, b)?)),
                ArrayItem::Spread { value, .. } => {
                    elements.push(Element::Spread(self.expr(value, b)?))
                }
            }
        }
        let value = match elements.as_slice() {
            [Element::Spread(base), Element::Item(item)] => CoreExpr::Grow {
                op: GrowOp::Append,
                ty,
                base: base.clone(),
                args: vec![item.clone()],
                consumes: false,
            },
            [Element::Item(item), Element::Spread(base)] => CoreExpr::Grow {
                op: GrowOp::Prepend,
                ty,
                base: base.clone(),
                args: vec![item.clone()],
                consumes: false,
            },
            [Element::Spread(base), Element::Spread(other)] => CoreExpr::Grow {
                op: GrowOp::Concat,
                ty,
                base: base.clone(),
                args: vec![other.clone()],
                consumes: false,
            },
            _ => CoreExpr::Array {
                ty,
                items: elements,
            },
        };
        Ok(self.bind(b, "_array", ty, value, e.span))
    }

    fn pipe(
        &mut self,
        e: &Expr,
        head: &Expr,
        steps: &[Expr],
        b: &mut BlockBuilder,
        discard: bool,
    ) -> Lowered<Operand> {
        let saved = self.placeholder.take();
        let mut current = self.expr(head, b)?;
        let last = steps.len().saturating_sub(1);
        for (index, step) in steps.iter().enumerate() {
            self.placeholder = Some(current);
            current = self.expr_ctx(step, b, discard && index == last)?;
        }
        self.placeholder = saved;
        let _ = e;
        Ok(current)
    }

    pub fn tail_call_end(&mut self, e: &Expr, b: &mut BlockBuilder) -> Lowered<Option<BlockEnd>> {
        if self.tail_failures.is_none() || self.with_depth > 0 || self.catch_depth > 0 {
            return Ok(None);
        }
        match &e.kind {
            ExprKind::Paren(inner) => self.tail_call_end(inner, b),
            ExprKind::Call(call) => {
                let built = self.build_call(e, call, &RoutePlan::Unmarked, b)?;
                Ok(self.as_tail(built))
            }
            ExprKind::Try { call, otherwise } if matches!(call.kind, ExprKind::Call(_)) => {
                let ExprKind::Call(inner) = &call.kind else {
                    return Ok(None);
                };
                let exit = self.current_exit();
                let plan = match otherwise {
                    Some(function) => RoutePlan::Map { function, exit },
                    None => RoutePlan::Exit(exit),
                };
                let built = self.build_call(call, inner, &plan, b)?;
                Ok(self.as_tail(built))
            }
            ExprKind::Pipe { head, steps } => {
                let saved = self.placeholder.take();
                let mut current = self.expr(head, b)?;
                for step in &steps[..steps.len() - 1] {
                    self.placeholder = Some(current);
                    current = self.expr(step, b)?;
                }
                self.placeholder = Some(current);
                let end = self.tail_call_end(&steps[steps.len() - 1], b)?;
                if end.is_none() {
                    let operand = self.expr(&steps[steps.len() - 1], b)?;
                    self.placeholder = saved;
                    return Ok(Some(BlockEnd::Yield(Box::new(CoreExpr::Operand(operand)))));
                }
                self.placeholder = saved;
                Ok(end)
            }
            _ => Ok(None),
        }
    }

    fn as_tail(&mut self, built: CoreExpr) -> Option<BlockEnd> {
        match built {
            CoreExpr::Call(mut call) if matches!(call.callee, tero_core::Callee::Function(_)) => {
                let failures = self.tail_failures.as_ref()?;
                if call
                    .on_failure
                    .iter()
                    .map(|r| r.failure)
                    .ne(failures.iter().copied())
                {
                    for route in &mut call.on_failure {
                        if matches!(
                            route.action,
                            tero_core::FailAction::Exit(FailExit::Function)
                        ) {
                            route.action = self.l.forward_failure(route.failure, call.span);
                        }
                    }
                }
                Some(BlockEnd::TailCall(Box::new(tero_core::TailCall {
                    call,
                    arg_modes: Vec::new(),
                    frontiers: Vec::new(),
                })))
            }
            other => Some(BlockEnd::Yield(Box::new(other))),
        }
    }

    fn try_expr(
        &mut self,
        e: &Expr,
        call: &Expr,
        otherwise: Option<&Expr>,
        b: &mut BlockBuilder,
        discard: bool,
    ) -> Lowered<Operand> {
        let exit = self.current_exit();
        match &call.kind {
            ExprKind::Call(inner) => {
                let plan = match otherwise {
                    Some(function) => RoutePlan::Map { function, exit },
                    None => RoutePlan::Exit(exit),
                };
                let built = self.build_call(call, inner, &plan, b)?;
                self.finish_built(call, built, b, discard)
            }
            ExprKind::Catch { call: inner, .. } => {
                let _ = e;
                self.catch_call_with(call, inner, exit, Some(e.id), b)
            }
            _ => internal("try marks something other than a call"),
        }
    }

    pub fn catch_call(
        &mut self,
        e: &Expr,
        call: &Expr,
        outer: FailExit,
        b: &mut BlockBuilder,
    ) -> Lowered<Operand> {
        self.catch_call_with(e, call, outer, None, b)
    }

    fn catch_call_with(
        &mut self,
        e: &Expr,
        call: &Expr,
        outer: FailExit,
        also: Option<tero_ast::NodeId>,
        b: &mut BlockBuilder,
    ) -> Lowered<Operand> {
        let typed = self.l.input.typed;
        let info = typed
            .catches
            .get(&e.id)
            .or_else(|| also.and_then(|id| typed.catches.get(&id)));
        let Some(info) = info else {
            return internal("a catch has no information");
        };
        let handled = self.l.failures_in_order(&info.handled, &self.subst)?;
        let error = self.l.ty(info.error, &self.subst)?;
        let result = self.l.ty(info.result, &self.subst)?;
        let region = self.region();
        self.exits.push(FailExit::Catch(region));
        self.catch_depth += 1;
        let mut body = BlockBuilder::new(ScopeKind::Source, e.span);
        let plan = RoutePlan::Catch {
            region,
            handled: handled.clone(),
            outer,
        };
        let built = match &call.kind {
            ExprKind::Call(inner) => self.build_call(call, inner, &plan, &mut body)?,
            _ => {
                self.catch_depth -= 1;
                self.exits.pop();
                return internal("catch marks something other than a call");
            }
        };
        let body = body.finish(BlockEnd::Yield(Box::new(built)));
        self.catch_depth -= 1;
        self.exits.pop();
        let expr = CoreExpr::Catch(Catch {
            region,
            body,
            handled,
            error,
            result,
        });
        Ok(self.bind(b, "_caught", result, expr, e.span))
    }

    fn catch_block(
        &mut self,
        e: &Expr,
        block: &tero_ast::Block,
        b: &mut BlockBuilder,
    ) -> Lowered<Operand> {
        let typed = self.l.input.typed;
        let Some(info) = typed.catches.get(&e.id) else {
            return internal("a catch block has no information");
        };
        let handled = self.l.failures_in_order(&info.handled, &self.subst)?;
        let error = self.l.ty(info.error, &self.subst)?;
        let result = self.l.ty(info.result, &self.subst)?;
        let value_type = match typed.types.get(info.result) {
            tero_types::Ty::Named { args, .. } if !args.is_empty() => {
                self.l.ty(args[0], &self.subst)?
            }
            _ => return internal("a catch result is not a Result"),
        };
        let region = self.region();
        self.exits.push(FailExit::Catch(region));
        self.catch_depth += 1;
        let body = self.lower_block(block, ScopeKind::Source, false, value_type);
        self.catch_depth -= 1;
        self.exits.pop();
        let expr = CoreExpr::Catch(Catch {
            region,
            body: body?,
            handled,
            error,
            result,
        });
        Ok(self.bind(b, "_caught", result, expr, e.span))
    }
}

fn field_id(fields: &[FieldInit]) -> tero_ast::NodeId {
    for field in fields {
        if let FieldInit::Field { name, .. } = field {
            return name.id;
        }
    }
    tero_ast::NodeId(u32::MAX)
}
