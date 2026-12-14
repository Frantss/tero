use std::collections::HashMap;

use tero_ast::{Arm, Body, Expr, MatchExpr};
use tero_base::{Span, Value};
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
        let block = self.decision_block(
            &plan.tree,
            &cx,
            &PlaceCache::default(),
            ScopeKind::Synthetic,
        )?;
        if block.statements.is_empty()
            && let BlockEnd::Yield(value) = block.end
        {
            return Ok(*value);
        }
        Ok(CoreExpr::Block(block))
    }

    fn decision_block(
        &mut self,
        decision: &Decision,
        cx: &MatchCx,
        cache: &PlaceCache,
        scope: ScopeKind,
    ) -> Lowered<Block> {
        if let Decision::Arm {
            arm,
            bindings,
            guarded,
            otherwise,
        } = decision
        {
            return self.arm_block(*arm, bindings, *guarded, otherwise.as_deref(), cx, cache);
        }
        let mut b = BlockBuilder::new(scope, cx.span);
        let mut cache = cache.clone();
        let end = self.decision_end(decision, cx, &mut cache, &mut b)?;
        Ok(b.finish(end))
    }

    fn decision_end(
        &mut self,
        decision: &Decision,
        cx: &MatchCx,
        cache: &mut PlaceCache,
        b: &mut BlockBuilder,
    ) -> Lowered<BlockEnd> {
        match decision {
            Decision::Unreachable => Ok(BlockEnd::Unreachable(cx.span)),
            Decision::Arm {
                arm,
                bindings,
                guarded,
                otherwise,
            } => {
                let arm_block =
                    self.arm_block(*arm, bindings, *guarded, otherwise.as_deref(), cx, cache)?;
                Ok(BlockEnd::Yield(Box::new(CoreExpr::Block(arm_block))))
            }
            Decision::Switch {
                place,
                cases,
                default,
            } => {
                let (on, on_type) = self.place_operand(place, cx, cache, b)?;
                let mut lowered = Vec::new();
                for (constructor, sub) in cases {
                    let test = match constructor {
                        Constructor::Bool(value) => CaseTest::Bool(*value),
                        Constructor::Variant(index) => CaseTest::Variant(*index),
                        Constructor::UnionMember(index) => CaseTest::UnionMember(*index),
                        Constructor::ArrayLength { length, or_more } => CaseTest::ArrayLength {
                            length: *length,
                            or_more: *or_more,
                        },
                    };
                    lowered.push(Case {
                        test,
                        body: self.decision_block(sub, cx, cache, ScopeKind::Synthetic)?,
                    });
                }
                let default = match default {
                    Some(sub) => Some(self.decision_block(sub, cx, cache, ScopeKind::Synthetic)?),
                    None => None,
                };
                Ok(BlockEnd::Yield(Box::new(CoreExpr::Switch(Switch {
                    on,
                    on_type,
                    cases: lowered,
                    default,
                    result: cx.result,
                }))))
            }
            Decision::Test {
                place,
                test,
                then,
                otherwise,
            } => self.test_end(place, test, then, otherwise, cx, cache, b),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn test_end(
        &mut self,
        place: &Place,
        test: &Test,
        then: &Decision,
        otherwise: &Decision,
        cx: &MatchCx,
        cache: &mut PlaceCache,
        b: &mut BlockBuilder,
    ) -> Lowered<BlockEnd> {
        let (on, on_type) = self.place_operand(place, cx, cache, b)?;
        let single = |this: &mut Self,
                      test: CaseTest,
                      on_type: TypeId,
                      cache: &PlaceCache|
         -> Lowered<BlockEnd> {
            let then_block = this.decision_block(then, cx, cache, ScopeKind::Synthetic)?;
            let default = this.decision_block(otherwise, cx, cache, ScopeKind::Synthetic)?;
            Ok(BlockEnd::Yield(Box::new(CoreExpr::Switch(Switch {
                on: on.clone(),
                on_type,
                cases: vec![Case {
                    test,
                    body: then_block,
                }],
                default: Some(default),
                result: cx.result,
            }))))
        };
        match test {
            Test::IntRange { low, high } => single(
                self,
                CaseTest::IntRange {
                    low: *low,
                    high: *high,
                },
                on_type,
                cache,
            ),
            Test::Equal(Value::Int(value)) => single(
                self,
                CaseTest::IntRange {
                    low: *value,
                    high: *value,
                },
                on_type,
                cache,
            ),
            Test::Equal(Value::String(text)) => {
                single(self, CaseTest::String(text.clone()), on_type, cache)
            }
            Test::Equal(Value::Bool(value)) => single(self, CaseTest::Bool(*value), on_type, cache),
            Test::Equal(value) => {
                let literal = match value {
                    Value::Float(number) => Literal::Float(*number),
                    Value::Decimal(number) => Literal::Decimal(*number),
                    Value::Unit => Literal::Unit,
                    Value::Time(time) => Literal::Time(time.clone()),
                    _ => return internal("a pattern literal of a type that is not a literal type"),
                };
                let bool_type = self.l.bool_type();
                let condition = self.bind(
                    b,
                    "_matches",
                    bool_type,
                    CoreExpr::Prim {
                        op: PrimOp::Equal(on_type),
                        args: vec![on, Operand::Literal(literal)],
                        defect: None,
                    },
                    cx.span,
                );
                let then_block = self.decision_block(then, cx, cache, ScopeKind::Synthetic)?;
                let else_block = self.decision_block(otherwise, cx, cache, ScopeKind::Synthetic)?;
                Ok(BlockEnd::Yield(Box::new(CoreExpr::If {
                    condition,
                    then: then_block,
                    otherwise: else_block,
                    result: cx.result,
                })))
            }
            Test::Template(index) => {
                let pieces: Vec<TemplatePiece> = cx.plan.templates[*index as usize]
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
                let mut then_cache = cache.clone();
                then_cache
                    .templates
                    .insert((place.clone(), *index), matched.clone());
                let then_block =
                    self.decision_block(then, cx, &then_cache, ScopeKind::Synthetic)?;
                let else_block = self.decision_block(otherwise, cx, cache, ScopeKind::Synthetic)?;
                Ok(BlockEnd::Yield(Box::new(CoreExpr::Switch(Switch {
                    on: matched,
                    on_type: option,
                    cases: vec![Case {
                        test: CaseTest::Variant(0),
                        body: then_block,
                    }],
                    default: Some(else_block),
                    result: cx.result,
                }))))
            }
        }
    }

    fn arm_block(
        &mut self,
        arm_index: u32,
        bindings: &[Binding],
        guarded: bool,
        otherwise: Option<&Decision>,
        cx: &MatchCx,
        cache: &PlaceCache,
    ) -> Lowered<Block> {
        if let Some(local) = cx.yield_local {
            let mut b = BlockBuilder::new(ScopeKind::Source, cx.span);
            let mut cache = cache.clone();
            self.bind_bindings(bindings, cx, &mut cache, &mut b)?;
            let Some(operand) = self.env.get(&local).cloned() else {
                return internal("an alternative of a pattern does not bind every name");
            };
            return Ok(b.finish(BlockEnd::Yield(Box::new(CoreExpr::Operand(operand)))));
        }
        let Some(arm) = cx.arms.get(arm_index as usize) else {
            return internal("a decision plan names an arm that does not exist");
        };
        let mut b = BlockBuilder::new(ScopeKind::Source, arm.span);
        let mut cache = cache.clone();
        self.bind_bindings(bindings, cx, &mut cache, &mut b)?;
        if guarded {
            let Some(guard) = &arm.guard else {
                return internal("a guarded decision for an arm without a guard");
            };
            let Some(otherwise) = otherwise else {
                return internal("a guarded decision without a fallback");
            };
            let condition = self.expr(guard, &mut b)?;
            let mut inner = BlockBuilder::new(ScopeKind::Synthetic, arm.span);
            let end = self.arm_end(arm, cx, &mut inner)?;
            let then_block = inner.finish(end);
            let else_block = self.decision_block(otherwise, cx, &cache, ScopeKind::Synthetic)?;
            return Ok(b.finish(BlockEnd::Yield(Box::new(CoreExpr::If {
                condition,
                then: then_block,
                otherwise: else_block,
                result: cx.result,
            }))));
        }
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
        fn leaves<'p>(decision: &'p Decision, found: &mut Vec<&'p [Binding]>) {
            match decision {
                Decision::Arm { bindings, .. } => found.push(bindings),
                Decision::Switch { cases, default, .. } => {
                    for (_, sub) in cases {
                        leaves(sub, found);
                    }
                    if let Some(default) = default {
                        leaves(default, found);
                    }
                }
                Decision::Test {
                    then, otherwise, ..
                } => {
                    leaves(then, found);
                    leaves(otherwise, found);
                }
                Decision::Unreachable => {}
            }
        }
        let mut found = Vec::new();
        leaves(&plan.tree, &mut found);
        let mut locals: Vec<tero_resolve::LocalId> = Vec::new();
        for bindings in &found {
            for binding in *bindings {
                if !locals.contains(&binding.local) {
                    locals.push(binding.local);
                }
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
            let places: Vec<Option<&Place>> = found
                .iter()
                .map(|bindings| {
                    bindings
                        .iter()
                        .find(|binding| binding.local == local)
                        .map(|binding| &binding.place)
                })
                .collect();
            let same = places
                .iter()
                .all(|place| place.is_some() && *place == places[0]);
            if same {
                let binding = Binding {
                    local,
                    place: places[0].expect("a place").clone(),
                };
                let mut cache = PlaceCache::default();
                self.bind_bindings(&[binding], &cx, &mut cache, b)?;
                continue;
            }
            cx.yield_local = Some(local);
            cx.result = self.local_type(local)?;
            let block = self.decision_block(
                &plan.tree,
                &cx,
                &PlaceCache::default(),
                ScopeKind::Synthetic,
            )?;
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
        let result = if place.path.is_empty() {
            let operand = cx.scrutinees[place.scrutinee as usize].clone();
            let ty = self.operand_type(&operand);
            (operand, ty)
        } else {
            let mut parent_path = place.path.clone();
            let last = parent_path.pop().expect("a projection");
            let parent = Place {
                scrutinee: place.scrutinee,
                path: parent_path,
            };
            let (value, ty) = self.place_operand(&parent, cx, cache, b)?;
            self.project(value, ty, &last, &parent, cx, cache, b)?
        };
        cache.places.insert(place.clone(), result.clone());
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
        let kind = self.l.types[ty.0 as usize].kind.clone();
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
                let Some(matched) = cache.templates.get(&(parent.clone(), *template)).cloned()
                else {
                    return internal("a template capture is read before its template matched");
                };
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
