use std::collections::HashMap;

use tero_ast::{Arm, Body, Expr, MatchExpr};
use tero_base::{Decimal, Span, Value, decimal};
use tero_core::{
    Block, BlockEnd, Case, CaseTest, Expr as CoreExpr, Literal, Operand, PrimOp, ScopeKind, Switch,
    TemplatePiece, TypeId, TypeKind,
};
use tero_types::{Binding, Constructor, Decision, DecisionPlan, Place, Projection, Test};

use crate::builder::BlockBuilder;
use crate::function::FnLower;
use crate::state::{Lowered, internal};

#[derive(Clone, Default)]
pub struct PlaceCache {
    places: HashMap<Place, (Operand, TypeId)>,
    templates: HashMap<(Place, u32), Operand>,
}

pub struct MatchCx<'p> {
    plan: &'p DecisionPlan,
    scrutinees: Vec<Operand>,
    arms: &'p [Arm],
    tail: bool,
    result: TypeId,
    span: Span,
    yield_local: Option<tero_resolve::LocalId>,
}

const CONTINUATION_TABLE: u32 = u32::MAX;

enum Branch {
    Switch(Operand, TypeId, Vec<CaseTest>),
    If(Operand),
}

impl Branch {
    fn finish(self, mut blocks: Vec<Block>, result: TypeId) -> BlockEnd {
        let expr = match self {
            Self::If(condition) => {
                let otherwise = blocks.pop().unwrap();
                CoreExpr::If {
                    condition,
                    then: blocks.pop().unwrap(),
                    otherwise,
                    result,
                }
            }
            Self::Switch(on, on_type, tests) => {
                let default = (blocks.len() > tests.len()).then(|| blocks.pop().unwrap());
                let cases = tests
                    .into_iter()
                    .zip(blocks)
                    .map(|(test, body)| Case { test, body })
                    .collect();
                CoreExpr::Switch(Switch {
                    on,
                    on_type,
                    cases,
                    default,
                    result,
                })
            }
        };
        BlockEnd::Yield(Box::new(expr))
    }
}

fn case_test(constructor: &Constructor) -> CaseTest {
    match *constructor {
        Constructor::Bool(value) => CaseTest::Bool(value),
        Constructor::Variant(index) => CaseTest::Variant(index),
        Constructor::UnionMember(index) => CaseTest::UnionMember(index),
        Constructor::ArrayLength { length, or_more } => CaseTest::ArrayLength { length, or_more },
    }
}

enum Task<'a> {
    Enter(&'a Decision, PlaceCache),
    Finish(BlockBuilder, Branch, usize),
}

fn index_case(label: i64) -> CaseTest {
    CaseTest::IntRange {
        low: label,
        high: label,
    }
}

fn yield_value(span: Span, value: Operand) -> Block {
    BlockBuilder::new(ScopeKind::Synthetic, span)
        .finish(BlockEnd::Yield(Box::new(CoreExpr::Operand(value))))
}

impl FnLower<'_, '_> {
    pub fn match_expr(
        &mut self,
        e: &Expr,
        m: &MatchExpr,
        b: &mut BlockBuilder,
        tail: bool,
    ) -> Lowered<CoreExpr> {
        let typed = self.l.input.typed;
        let Some(plan) = typed.matches.get(&e.id) else {
            return internal("a match has no decision plan");
        };
        let mut scrutinees = Vec::new();
        for scrutinee in &m.scrutinees {
            scrutinees.push(self.expr(scrutinee, b)?);
        }
        let result = self.expr_type(e.id)?;
        let cx = MatchCx {
            plan,
            scrutinees,
            arms: &m.arms,
            tail,
            result,
            span: e.span,
            yield_local: None,
        };
        let block = self.decision_block(&plan.tree, &cx)?;
        if block.statements.is_empty()
            && let BlockEnd::Yield(value) = block.end
        {
            return Ok(*value);
        }
        Ok(CoreExpr::Block(block))
    }

    pub fn match_arms(
        &mut self,
        key: tero_ast::NodeId,
        scrutinees: Vec<Operand>,
        arms: &[Arm],
        result: TypeId,
        span: Span,
    ) -> Lowered<CoreExpr> {
        let typed = self.l.input.typed;
        let Some(plan) = typed.matches.get(&key) else {
            return internal("a match has no decision plan");
        };
        let cx = MatchCx {
            plan,
            scrutinees,
            arms,
            tail: false,
            result,
            span,
            yield_local: None,
        };
        let block = self.decision_block(&plan.tree, &cx)?;
        if block.statements.is_empty()
            && let BlockEnd::Yield(value) = block.end
        {
            return Ok(*value);
        }
        Ok(CoreExpr::Block(block))
    }

    fn decision_block(&mut self, decision: &Decision, cx: &MatchCx) -> Lowered<Block> {
        if let Decision::Switch { place, cases, .. } = decision
            && place.scrutinee == CONTINUATION_TABLE
        {
            return self.continuations(cases, cx);
        }
        let mut tasks = vec![Task::Enter(decision, PlaceCache::default())];
        let mut blocks = Vec::new();
        while let Some(task) = tasks.pop() {
            let (node, mut cache) = match task {
                Task::Finish(builder, branch, start) => {
                    let children = blocks.split_off(start);
                    blocks.push(builder.finish(branch.finish(children, cx.result)));
                    continue;
                }
                Task::Enter(node, cache) => (node, cache),
            };
            match node {
                Decision::Unreachable => blocks.push(
                    BlockBuilder::new(ScopeKind::Synthetic, cx.span)
                        .finish(BlockEnd::Unreachable(cx.span)),
                ),
                Decision::Arm {
                    arm,
                    bindings,
                    guarded,
                    otherwise,
                } => {
                    if !guarded {
                        blocks.push(self.arm_block(*arm, bindings, cx, &mut cache)?);
                        continue;
                    }
                    let Some(next) = otherwise.as_deref() else {
                        return internal("a guarded decision without a fallback");
                    };
                    let (builder, condition, source) =
                        self.guard(*arm, bindings, cx, &mut cache)?;
                    let mut inner = BlockBuilder::new(ScopeKind::Synthetic, source.span);
                    let end = self.arm_end(source, cx, &mut inner)?;
                    tasks.push(Task::Finish(builder, Branch::If(condition), blocks.len()));
                    blocks.push(inner.finish(end));
                    tasks.push(Task::Enter(next, cache));
                }
                _ => {
                    let mut b = BlockBuilder::new(ScopeKind::Synthetic, cx.span);
                    let (branch, children) = self.fork(node, cx, &mut cache, &mut b)?;
                    tasks.push(Task::Finish(b, branch, blocks.len()));
                    for child in children.into_iter().rev() {
                        tasks.push(Task::Enter(child, cache.clone()));
                    }
                }
            }
        }
        Ok(blocks.pop().unwrap())
    }

    fn continuations(&mut self, table: &[(Constructor, Decision)], cx: &MatchCx) -> Lowered<Block> {
        let mut outer = BlockBuilder::new(ScopeKind::Synthetic, cx.span);
        let int = self.l.int_type();
        let mut state = self.l.literal_operand(Literal::Int(0));
        let mut exits = Vec::new();
        let mut reachable = vec![false; table.len()];
        reachable[0] = true;
        for (i, (_, node)) in table.iter().enumerate() {
            if !reachable[i] {
                continue;
            }
            let mut cache = PlaceCache::default();
            let mut b = BlockBuilder::new(ScopeKind::Synthetic, cx.span);
            let (branch, children) = match node {
                Decision::Arm {
                    arm,
                    bindings,
                    otherwise: Some(next),
                    ..
                } => {
                    let (builder, condition, _) = self.guard(*arm, bindings, cx, &mut cache)?;
                    b = builder;
                    (Branch::If(condition), vec![node, next.as_ref()])
                }
                Decision::Test {
                    place,
                    test: Test::Equal(Value::String(_)),
                    ..
                } => {
                    let (on, ty) = self.place_operand(place, cx, &mut cache, &mut b)?;
                    let mut tests = Vec::new();
                    let mut children = Vec::new();
                    let mut cursor = node;
                    loop {
                        let test = match cursor {
                            Decision::Switch { place, cases, .. } if cases.is_empty() => {
                                &table[place.scrutinee as usize].1
                            }
                            _ => cursor,
                        };
                        let Decision::Test {
                            place: at,
                            test: Test::Equal(Value::String(s)),
                            then,
                            otherwise,
                        } = test
                        else {
                            break;
                        };
                        if at != place {
                            break;
                        }
                        tests.push(CaseTest::String(s.clone()));
                        children.push(then.as_ref());
                        cursor = otherwise;
                    }
                    children.push(cursor);
                    (Branch::Switch(on, ty, tests), children)
                }
                _ => self.fork(node, cx, &mut cache, &mut b)?,
            };
            if i == 0
                && children
                    .iter()
                    .all(|node| matches!(node, Decision::Arm { guarded: false, .. }))
            {
                let mut blocks = Vec::new();
                for child in children {
                    let Decision::Arm { arm, bindings, .. } = child else {
                        unreachable!()
                    };
                    blocks.push(self.arm_block(*arm, bindings, cx, &mut cache.clone())?);
                }
                return Ok(b.finish(branch.finish(blocks, cx.result)));
            }
            let mut blocks = Vec::new();
            for child in children {
                let target = match child {
                    Decision::Arm { arm, bindings, .. } => {
                        let label = -(exits.len() as i64) - 1;
                        let body =
                            self.arm_block(*arm, bindings, cx, &mut PlaceCache::default())?;
                        exits.push(Case {
                            test: index_case(label),
                            body,
                        });
                        label
                    }
                    Decision::Switch { place, cases, .. } if cases.is_empty() => {
                        reachable[place.scrutinee as usize] = true;
                        i64::from(place.scrutinee)
                    }
                    Decision::Unreachable => {
                        blocks.push(
                            BlockBuilder::new(ScopeKind::Synthetic, cx.span)
                                .finish(BlockEnd::Unreachable(cx.span)),
                        );
                        continue;
                    }
                    _ => return internal("expected a decision continuation"),
                };
                blocks.push(yield_value(
                    cx.span,
                    self.l.literal_operand(Literal::Int(target)),
                ));
            }
            let step = b.finish(branch.finish(blocks, int));
            let value = if i == 0 {
                CoreExpr::Block(step)
            } else {
                CoreExpr::Switch(Switch {
                    on: state.clone(),
                    on_type: int,
                    cases: vec![Case {
                        test: index_case(i as i64),
                        body: step,
                    }],
                    default: Some(yield_value(cx.span, state)),
                    result: int,
                })
            };
            state = self.bind(&mut outer, "_decision", int, value, cx.span);
        }
        let dispatch = CoreExpr::Switch(Switch {
            on: state,
            on_type: int,
            cases: exits,
            default: Some(
                BlockBuilder::new(ScopeKind::Synthetic, cx.span)
                    .finish(BlockEnd::Unreachable(cx.span)),
            ),
            result: cx.result,
        });
        Ok(outer.finish(BlockEnd::Yield(Box::new(dispatch))))
    }

    fn guard<'a>(
        &mut self,
        index: u32,
        bindings: &[Binding],
        cx: &MatchCx<'a>,
        cache: &mut PlaceCache,
    ) -> Lowered<(BlockBuilder, Operand, &'a Arm)> {
        let Some(arm) = cx.arms.get(index as usize) else {
            return internal("a decision plan names an arm that does not exist");
        };
        let Some(guard) = &arm.guard else {
            return internal("a guarded decision for an arm without a guard");
        };
        let mut b = BlockBuilder::new(ScopeKind::Source, arm.span);
        self.bind_bindings(bindings, cx, cache, &mut b)?;
        let condition = self.expr(guard, &mut b)?;
        Ok((b, condition, arm))
    }

    fn fork<'a>(
        &mut self,
        node: &'a Decision,
        cx: &MatchCx,
        cache: &mut PlaceCache,
        b: &mut BlockBuilder,
    ) -> Lowered<(Branch, Vec<&'a Decision>)> {
        if let Decision::Switch {
            place,
            cases,
            default,
        } = node
        {
            let (on, ty) = self.place_operand(place, cx, cache, b)?;
            let tests = cases.iter().map(|(tag, _)| case_test(tag)).collect();
            let children = cases
                .iter()
                .map(|(_, sub)| sub)
                .chain(default.as_deref())
                .collect();
            return Ok((Branch::Switch(on, ty, tests), children));
        }
        let Decision::Test {
            place,
            test,
            then,
            otherwise,
        } = node
        else {
            return internal("expected a test or switch");
        };
        let (on, ty) = self.place_operand(place, cx, cache, b)?;
        let single = |test| Branch::Switch(on.clone(), ty, vec![test]);
        let branch = match test {
            Test::IntRange { low, high } => single(CaseTest::IntRange {
                low: *low,
                high: *high,
            }),
            Test::DecimalRange { low, high } => {
                Branch::If(self.decimal_range(on.clone(), ty, (*low, *high), cx, b))
            }
            Test::Equal(Value::Int(n)) => single(index_case(*n)),
            Test::Equal(Value::String(text)) => single(CaseTest::String(text.clone())),
            Test::Equal(Value::Bool(value)) => single(CaseTest::Bool(*value)),
            Test::Equal(value) => {
                let literal = match value {
                    Value::Float(number) => Literal::Float(*number),
                    Value::Decimal(number) => Literal::Decimal(*number),
                    Value::Unit => Literal::Unit,
                    Value::Time(time) => Literal::Time(time.clone()),
                    _ => return internal("a pattern literal of a type that is not a literal type"),
                };
                let bool_type = self.l.bool_type();
                let literal = self.l.literal_operand(literal);
                Branch::If(self.bind(
                    b,
                    "_matches",
                    bool_type,
                    CoreExpr::Prim {
                        op: PrimOp::Equal(ty),
                        args: vec![on, literal],
                        defect: None,
                    },
                    cx.span,
                ))
            }
            Test::Template(index) => {
                let (matched, option) = self.template(on, *index, cx, b);
                cache
                    .templates
                    .insert((place.clone(), *index), matched.clone());
                Branch::Switch(matched, option, vec![CaseTest::Variant(0)])
            }
        };
        Ok((branch, vec![then, otherwise]))
    }

    fn decimal_range(
        &mut self,
        on: Operand,
        ty: TypeId,
        (low, high): (Decimal, Decimal),
        cx: &MatchCx,
        b: &mut BlockBuilder,
    ) -> Operand {
        let bool_type = self.l.bool_type();
        let compare = |this: &mut Self, b: &mut BlockBuilder, op: PrimOp, bound: Decimal| {
            let bound = this.l.literal_operand(Literal::Decimal(bound));
            this.bind(
                b,
                "_matches",
                bool_type,
                CoreExpr::Prim {
                    op,
                    args: vec![on.clone(), bound],
                    defect: None,
                },
                cx.span,
            )
        };
        if decimal::equals(low, high) {
            return compare(self, b, PrimOp::Equal(ty), low);
        }
        let bounded_below = decimal::compare(low, decimal::MIN).is_ne();
        let bounded_above = decimal::compare(high, decimal::MAX).is_ne();
        match (bounded_below, bounded_above) {
            (true, true) => {
                let above = compare(self, b, PrimOp::GreaterEqual(ty), low);
                let mut inside = BlockBuilder::new(ScopeKind::Synthetic, cx.span);
                let below = compare(self, &mut inside, PrimOp::LessEqual(ty), high);
                let inside = inside.finish(BlockEnd::Yield(Box::new(CoreExpr::Operand(below))));
                let outside = yield_value(cx.span, self.l.literal_operand(Literal::Bool(false)));
                self.bind(
                    b,
                    "_within",
                    bool_type,
                    CoreExpr::If {
                        condition: above,
                        then: inside,
                        otherwise: outside,
                        result: bool_type,
                    },
                    cx.span,
                )
            }
            (true, false) => compare(self, b, PrimOp::GreaterEqual(ty), low),
            (false, true) => compare(self, b, PrimOp::LessEqual(ty), high),
            (false, false) => self.l.literal_operand(Literal::Bool(true)),
        }
    }

    fn template(
        &mut self,
        on: Operand,
        index: u32,
        cx: &MatchCx,
        b: &mut BlockBuilder,
    ) -> (Operand, TypeId) {
        let pieces = cx.plan.templates[index as usize]
            .iter()
            .map(|piece| match piece {
                tero_types::TemplatePiece::Text(text) => TemplatePiece::Text(text.clone()),
                tero_types::TemplatePiece::Capture => TemplatePiece::Capture,
            })
            .collect();
        let option = self.l.template_match_type();
        let matched = self.bind(
            b,
            "_template",
            option,
            CoreExpr::MatchTemplate {
                value: on,
                pieces,
                result: option,
            },
            cx.span,
        );
        (matched, option)
    }

    fn arm_block(
        &mut self,
        arm_index: u32,
        bindings: &[Binding],
        cx: &MatchCx,
        cache: &mut PlaceCache,
    ) -> Lowered<Block> {
        if let Some(local) = cx.yield_local {
            let mut b = BlockBuilder::new(ScopeKind::Source, cx.span);
            self.bind_bindings(bindings, cx, cache, &mut b)?;
            let Some(operand) = self.env.get(&local).cloned() else {
                return internal("an alternative of a pattern does not bind every name");
            };
            return Ok(b.finish(BlockEnd::Yield(Box::new(CoreExpr::Operand(operand)))));
        }
        let Some(arm) = cx.arms.get(arm_index as usize) else {
            return internal("a decision plan names an arm that does not exist");
        };
        let mut b = BlockBuilder::new(ScopeKind::Source, arm.span);
        self.bind_bindings(bindings, cx, cache, &mut b)?;
        let end = self.arm_end(arm, cx, &mut b)?;
        Ok(b.finish(end))
    }

    fn arm_end(&mut self, arm: &Arm, cx: &MatchCx, b: &mut BlockBuilder) -> Lowered<BlockEnd> {
        match &arm.body {
            Body::Expr(expr) => {
                if cx.tail {
                    self.tail_end(expr, b)
                } else {
                    let operand = self.expr(expr, b)?;
                    Ok(BlockEnd::Yield(Box::new(CoreExpr::Operand(operand))))
                }
            }
            Body::Block(block) => {
                self.statements(b, &block.statements, cx.tail, cx.result, block.span)
            }
        }
    }

    fn bind_bindings(
        &mut self,
        bindings: &[Binding],
        cx: &MatchCx,
        cache: &mut PlaceCache,
        b: &mut BlockBuilder,
    ) -> Lowered<()> {
        for binding in bindings {
            let (operand, _) = self.place_operand(&binding.place, cx, cache, b)?;
            let name = self.l.input.resolved.local(binding.local).name.clone();
            self.rename(&operand, &name);
            self.env.insert(binding.local, operand);
        }
        Ok(())
    }

    pub fn apply_irrefutable(
        &mut self,
        b: &mut BlockBuilder,
        plan: &DecisionPlan,
        operand: Operand,
    ) -> Lowered<()> {
        let mut pending = vec![&plan.tree];
        let mut locals = Vec::new();
        let mut places = HashMap::new();
        while let Some(node) = pending.pop() {
            match node {
                Decision::Arm { bindings, .. } => {
                    for binding in bindings {
                        let place = places.entry(binding.local).or_insert_with(|| {
                            locals.push(binding.local);
                            Some(&binding.place)
                        });
                        if *place != Some(&binding.place) {
                            *place = None;
                        }
                    }
                }
                Decision::Switch { cases, default, .. } => {
                    pending.extend(default.as_deref());
                    pending.extend(cases.iter().rev().map(|(_, child)| child));
                }
                Decision::Test {
                    then, otherwise, ..
                } => {
                    pending.push(otherwise);
                    pending.push(then);
                }
                Decision::Unreachable => {}
            }
        }
        let unit = self.l.unit_type();
        let mut cx = MatchCx {
            plan,
            scrutinees: vec![operand],
            arms: &[],
            tail: false,
            result: unit,
            span: tero_base::Span::start_of(tero_base::FileId(0)),
            yield_local: None,
        };
        for local in locals {
            if let Some(place) = places[&local] {
                let binding = Binding {
                    local,
                    place: place.clone(),
                };
                let mut cache = PlaceCache::default();
                self.bind_bindings(&[binding], &cx, &mut cache, b)?;
                continue;
            }
            cx.yield_local = Some(local);
            cx.result = self.local_type(local)?;
            let block = self.decision_block(&plan.tree, &cx)?;
            let name = self.l.input.resolved.local(local).name.clone();
            let ty = cx.result;
            let operand = self.bind(b, &name, ty, CoreExpr::Block(block), cx.span);
            self.env.insert(local, operand);
        }
        Ok(())
    }

    fn place_operand(
        &mut self,
        place: &Place,
        cx: &MatchCx,
        cache: &mut PlaceCache,
        b: &mut BlockBuilder,
    ) -> Lowered<(Operand, TypeId)> {
        if let Some(found) = cache.places.get(place) {
            return Ok(found.clone());
        }
        let mut parent = Place {
            scrutinee: place.scrutinee,
            path: Vec::new(),
        };
        let operand = cx.scrutinees[place.scrutinee as usize].clone();
        let ty = self.operand_type(&operand);
        let mut result = (operand, ty);
        for projection in &place.path {
            let mut child = parent.clone();
            child.path.push(projection.clone());
            result = if let Some(found) = cache.places.get(&child) {
                found.clone()
            } else {
                let projected =
                    self.project(result.0, result.1, projection, &parent, cx, cache, b)?;
                cache.places.insert(child.clone(), projected.clone());
                projected
            };
            parent = child;
        }
        Ok(result)
    }

    #[allow(clippy::too_many_arguments)]
    fn project(
        &mut self,
        value: Operand,
        ty: TypeId,
        projection: &Projection,
        parent: &Place,
        cx: &MatchCx,
        cache: &mut PlaceCache,
        b: &mut BlockBuilder,
    ) -> Lowered<(Operand, TypeId)> {
        let kind = &self.l.types[ty.0 as usize].kind;
        let span = cx.span;
        match (projection, kind) {
            (Projection::BrandValue, _) => Ok((value, ty)),
            (Projection::Field(index), TypeKind::Record { fields }) => {
                let field = &fields[*index as usize];
                let (name, field_type) = (field.name.clone(), field.ty);
                let operand = self.bind(
                    b,
                    &name,
                    field_type,
                    CoreExpr::Field {
                        value,
                        ty,
                        field: *index,
                    },
                    span,
                );
                Ok((operand, field_type))
            }
            (Projection::VariantField { variant, field }, TypeKind::Sum { variants }) => {
                let definition = &variants[*variant as usize].fields[*field as usize];
                let (name, field_type) = (definition.name.clone(), definition.ty);
                let operand = self.bind(
                    b,
                    &name,
                    field_type,
                    CoreExpr::VariantField {
                        value,
                        ty,
                        variant: *variant,
                        field: *field,
                    },
                    span,
                );
                Ok((operand, field_type))
            }
            (Projection::UnionMember(index), TypeKind::Union { members }) => {
                let member = members[*index as usize];
                let operand = self.bind(
                    b,
                    "_member",
                    member,
                    CoreExpr::UnionMember {
                        value,
                        ty,
                        member: *index,
                    },
                    span,
                );
                Ok((operand, member))
            }
            (Projection::ArrayItem(index), TypeKind::Array(item)) => {
                let item = *item;
                let operand = self.bind(
                    b,
                    "_item",
                    item,
                    CoreExpr::ArrayItem {
                        value,
                        ty,
                        index: tero_core::ArrayIndex::FromFront(*index),
                    },
                    span,
                );
                Ok((operand, item))
            }
            (Projection::ArrayItemFromEnd(index), TypeKind::Array(item)) => {
                let item = *item;
                let operand = self.bind(
                    b,
                    "_item",
                    item,
                    CoreExpr::ArrayItem {
                        value,
                        ty,
                        index: tero_core::ArrayIndex::FromBack(*index),
                    },
                    span,
                );
                Ok((operand, item))
            }
            (
                Projection::ArrayRest {
                    skip_front,
                    skip_back,
                },
                TypeKind::Array(_),
            ) => {
                let operand = self.bind(
                    b,
                    "_rest",
                    ty,
                    CoreExpr::ArraySlice {
                        value,
                        ty,
                        skip_front: *skip_front,
                        skip_back: *skip_back,
                    },
                    span,
                );
                Ok((operand, ty))
            }
            (Projection::TemplateCapture { template, capture }, _) => {
                let matched = cache
                    .templates
                    .entry((parent.clone(), *template))
                    .or_insert_with(|| self.template(value, *template, cx, b).0)
                    .clone();
                let option = self.l.template_match_type();
                let string = self.l.string_type();
                let captures = self.l.array_of(string);
                let payload = self.bind(
                    b,
                    "_captures",
                    captures,
                    CoreExpr::VariantField {
                        value: matched,
                        ty: option,
                        variant: 0,
                        field: 0,
                    },
                    span,
                );
                let operand = self.bind(
                    b,
                    "_capture",
                    string,
                    CoreExpr::ArrayItem {
                        value: payload,
                        ty: captures,
                        index: tero_core::ArrayIndex::FromFront(*capture),
                    },
                    span,
                );
                Ok((operand, string))
            }
            _ => internal("a projection that does not fit its type"),
        }
    }
}
