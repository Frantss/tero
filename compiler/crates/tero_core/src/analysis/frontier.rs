use super::*;
use crate::{EvidenceRef, RegionId};

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Old,
    Clean,
    Appended(LocalId),
    Dirty,
}

impl State {
    fn settled(self) -> bool {
        matches!(self, Self::Old | Self::Clean)
    }
}

fn join(left: Option<State>, right: Option<State>) -> Option<State> {
    match (left, right) {
        (None, other) | (other, None) => other,
        (Some(a), Some(b)) if a == b => Some(a),
        (Some(a), Some(b)) if a.settled() && b.settled() => Some(State::Clean),
        _ => Some(State::Dirty),
    }
}

pub(super) fn assign_frontiers(
    function: &mut Function,
    defs: &[TypeDef],
    types: &Properties,
    copies: &HashSet<FunctionId>,
) {
    if function.tail_group.is_none() {
        return;
    }
    let Function { locals, body, .. } = function;
    let mut walk = Walk {
        defs,
        types,
        locals,
        state: vec![State::Old; locals.len()],
        copies,
        regions: HashMap::new(),
    };
    walk.block(body);
}

struct Walk<'a> {
    defs: &'a [TypeDef],
    types: &'a Properties,
    locals: &'a [LocalDecl],
    state: Vec<State>,
    copies: &'a HashSet<FunctionId>,
    regions: HashMap<RegionId, State>,
}

impl Walk<'_> {
    fn operand(&self, operand: &Operand) -> State {
        match operand {
            Operand::Local { local, .. } => self.state[local.0 as usize],
            Operand::Literal(_) | Operand::Constant(_) => State::Old,
        }
    }

    fn holding<'o>(&self, operands: impl IntoIterator<Item = &'o Operand>) -> State {
        if operands
            .into_iter()
            .all(|operand| self.operand(operand).settled())
        {
            State::Clean
        } else {
            State::Dirty
        }
    }

    fn evidence(&self, evidence: &EvidenceRef) -> bool {
        match evidence {
            EvidenceRef::Param(_) => true,
            EvidenceRef::Installed(region) => self
                .regions
                .get(region)
                .is_some_and(|state| state.settled()),
        }
    }

    fn writes_no_address(&self, ty: TypeId, op: GrowOp) -> bool {
        match &self.defs[ty.0 as usize].kind {
            TypeKind::String => op == GrowOp::Concat,
            TypeKind::Array(item) | TypeKind::Set(item) => self.types.scalar(*item),
            TypeKind::Map(key, value) => self.types.scalar(*key) && self.types.scalar(*value),
            _ => false,
        }
    }

    fn block(&mut self, block: &mut Block) -> Option<State> {
        work!(ANALYSIS, 1 + block.statements.len());
        for statement in &mut block.statements {
            match statement {
                Stmt::Let { local, value, .. } => {
                    if let Expr::Call(Call {
                        callee: Callee::Function(id),
                        ..
                    }) = value
                        && self.copies.contains(id)
                    {
                        self.state[local.0 as usize] = State::Clean;
                        continue;
                    }
                    let state = self.expr(value).unwrap_or(State::Old);
                    self.state[local.0 as usize] =
                        if self.types.scalar(self.locals[local.0 as usize].ty) {
                            State::Old
                        } else {
                            state
                        };
                }
                Stmt::Do { value, .. } => {
                    self.expr(value);
                }
            }
        }
        match &mut block.end {
            BlockEnd::Yield(expr) => self.expr(expr),
            BlockEnd::TailCall(tail) => {
                let frontiers: Vec<Frontier> = tail
                    .call
                    .args
                    .iter()
                    .zip(&tail.arg_modes)
                    .map(|(argument, mode)| match (mode, self.operand(argument)) {
                        (ArgMode::Scalar | ArgMode::Borrowed, _) => Frontier::Whole,
                        (_, State::Old | State::Clean) => Frontier::Clean,
                        (ArgMode::Reuses(_), State::Appended(base)) => Frontier::Appended(base),
                        _ => Frontier::Whole,
                    })
                    .collect();
                tail.frontiers = if frontiers.iter().all(|f| *f == Frontier::Whole) {
                    Vec::new()
                } else {
                    frontiers
                };
                None
            }
            BlockEnd::Fail { .. } | BlockEnd::Unreachable(_) => None,
        }
    }

    fn expr(&mut self, expr: &mut Expr) -> Option<State> {
        Some(match expr {
            Expr::Operand(value)
            | Expr::Field { value, .. }
            | Expr::VariantField { value, .. }
            | Expr::UnionMember { value, .. }
            | Expr::ArrayItem { value, .. }
            | Expr::ArraySlice { value, .. }
            | Expr::MatchTemplate { value, .. }
            | Expr::InjectUnion { value, .. }
            | Expr::TimeField { value, .. } => match self.operand(value) {
                State::Appended(_) => State::Dirty,
                other => other,
            },
            Expr::Prim { .. } | Expr::Check { .. } | Expr::Interpolate { .. } => State::Clean,
            Expr::Record { fields, .. }
            | Expr::Variant { fields, .. }
            | Expr::Set { items: fields, .. } => self.holding(fields.iter()),
            Expr::Map { entries, .. } => self.holding(entries.iter().flat_map(|(k, v)| [k, v])),
            Expr::Array { items, .. } => self.holding(
                items
                    .iter()
                    .map(|(Element::Item(v) | Element::Spread(v))| v),
            ),
            Expr::Closure {
                captures, evidence, ..
            } => {
                if evidence
                    .iter()
                    .any(|e| matches!(e, EvidenceRef::Installed(_)))
                {
                    State::Dirty
                } else {
                    self.holding(captures.iter())
                }
            }
            Expr::Grow {
                op,
                ty,
                base,
                args,
                consumes,
            } => {
                if !*consumes {
                    self.holding(std::iter::once(&*base).chain(args.iter()))
                } else if !self.holding(args.iter()).settled() {
                    State::Dirty
                } else {
                    let before = self.operand(base);
                    match &self.defs[ty.0 as usize].kind {
                        TypeKind::Array(item)
                            if !self.types.scalar(*item)
                                && matches!(op, GrowOp::Append | GrowOp::Concat) =>
                        {
                            match (before, &*base) {
                                (State::Old, Operand::Local { local, .. }) => {
                                    State::Appended(*local)
                                }
                                (appended @ State::Appended(_), _) => appended,
                                _ => State::Dirty,
                            }
                        }
                        _ if self.writes_no_address(*ty, *op) && before.settled() => State::Clean,
                        _ => State::Dirty,
                    }
                }
            }
            Expr::RecordUpdate {
                ty,
                base,
                fields,
                consumes,
            } => {
                let written = self.holding(fields.iter().map(|(_, v)| v));
                if !*consumes {
                    if self.operand(base).settled() {
                        written
                    } else {
                        State::Dirty
                    }
                } else {
                    let TypeKind::Record { fields: declared } = &self.defs[ty.0 as usize].kind
                    else {
                        return Some(State::Dirty);
                    };
                    let scalars = fields.iter().all(|(index, _)| {
                        declared
                            .get(*index as usize)
                            .is_some_and(|field| self.types.scalar(field.ty))
                    });
                    if scalars && written.settled() && self.operand(base).settled() {
                        State::Clean
                    } else {
                        State::Dirty
                    }
                }
            }
            Expr::Call(call) => {
                let installed = call
                    .evidence
                    .iter()
                    .any(|e| matches!(e, EvidenceRef::Installed(_)));
                let closure = match &call.callee {
                    Callee::Closure(value) => self.operand(value).settled(),
                    Callee::Operation { handler, .. } => self.evidence(handler),
                    _ => true,
                };
                if installed || !closure {
                    State::Dirty
                } else {
                    self.holding(call.args.iter())
                }
            }
            Expr::Switch(switch) => {
                let mut result = None;
                for case in &mut switch.cases {
                    result = join(result, self.block(&mut case.body));
                }
                if let Some(default) = &mut switch.default {
                    result = join(result, self.block(default));
                }
                return result;
            }
            Expr::If {
                then, otherwise, ..
            } => {
                let first = self.block(then);
                return join(first, self.block(otherwise));
            }
            Expr::Block(block) => return self.block(block),
            Expr::With(with) => {
                let mut setup = self.holding(with.args.iter());
                if !with.evidence.iter().all(|e| self.evidence(e)) {
                    setup = State::Dirty;
                }
                self.regions.insert(with.region, setup);
                return self.block(&mut with.body);
            }
            Expr::Catch(catch) => {
                self.block(&mut catch.body);
                State::Dirty
            }
            Expr::Undecided { operation, .. } => return self.expr(operation),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{block, call, function, int, last, let_, local, read, yield_};
    use crate::{CapabilityId, Element, HandlerId, Program, RegionId, With};

    const INT: TypeId = TypeId(1);
    const INTS: TypeId = TypeId(5);
    const PAIR: TypeId = TypeId(6);
    const PAIRS: TypeId = TypeId(9);

    fn handled(setup: Operand) -> Program {
        let span = tero_base::Span::start_of(tero_base::FileId(0));
        let with = With {
            region: RegionId(0),
            handler: HandlerId(0),
            args: vec![setup],
            evidence: vec![],
            setup_failure: vec![],
            suspends: false,
            body: block(
                vec![],
                yield_(Expr::Call(call(
                    Callee::Operation {
                        capability: CapabilityId(0),
                        operation: 0,
                        handler: EvidenceRef::Installed(RegionId(0)),
                    },
                    vec![],
                    PAIRS,
                ))),
            ),
            result: PAIRS,
            span,
        };
        let mut f = function(
            "loop",
            FunctionKind::Declared,
            vec![("acc", PAIRS), ("n", INT)],
            INT,
            vec![
                local("empty", INTS, Ownership::Owned),
                local("item", PAIR, Ownership::Owned),
                local("next", PAIRS, Ownership::Owned),
                local("other", PAIRS, Ownership::Owned),
                local("read", PAIRS, Ownership::Owned),
                local("step", INT, Ownership::Scalar),
            ],
            block(
                vec![
                    let_(
                        2,
                        Expr::Array {
                            ty: INTS,
                            items: vec![],
                        },
                    ),
                    let_(
                        3,
                        Expr::Record {
                            ty: PAIR,
                            fields: vec![read(1), last(2)],
                        },
                    ),
                    let_(
                        4,
                        Expr::Grow {
                            op: GrowOp::Append,
                            ty: PAIRS,
                            base: last(0),
                            args: vec![last(3)],
                            consumes: true,
                        },
                    ),
                    let_(
                        5,
                        Expr::Array {
                            ty: PAIRS,
                            items: Vec::<Element>::new(),
                        },
                    ),
                    let_(6, Expr::With(with)),
                    let_(
                        7,
                        Expr::Prim {
                            op: crate::PrimOp::IntSubtract,
                            args: vec![last(1), int(1)],
                            defect: None,
                        },
                    ),
                ],
                BlockEnd::TailCall(Box::new(TailCall {
                    call: call(Callee::Function(FunctionId(1)), vec![last(6), last(7)], INT),
                    arg_modes: vec![ArgMode::Fresh, ArgMode::Scalar],
                    frontiers: vec![Frontier::Clean, Frontier::Whole],
                })),
            ),
        );
        f.locals[0].ownership = Ownership::Owned;
        f.tail_group = Some(0);
        crate::tests::program_with(vec![f])
    }

    fn derived(program: &mut Program) -> Vec<Frontier> {
        let types = program.types.clone();
        let props = Properties::new(&types);
        assign_frontiers(&mut program.functions[1], &types, &props, &HashSet::new());
        let BlockEnd::TailCall(tail) = &program.functions[1].body.end else {
            unreachable!()
        };
        tail.frontiers.clone()
    }

    #[test]
    fn a_handler_set_up_with_an_extended_array_makes_what_it_returns_whole() {
        assert!(derived(&mut handled(read(4))).is_empty());
        assert_eq!(
            derived(&mut handled(read(5))),
            vec![Frontier::Clean, Frontier::Whole]
        );
    }
}
