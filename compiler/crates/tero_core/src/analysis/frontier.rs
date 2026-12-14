use super::*;
use crate::EvidenceRef;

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
    };
    walk.block(body);
}

struct Walk<'a> {
    defs: &'a [TypeDef],
    types: &'a Properties,
    locals: &'a [LocalDecl],
    state: Vec<State>,
    copies: &'a HashSet<FunctionId>,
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
            Expr::With(with) => return self.block(&mut with.body),
            Expr::Catch(catch) => {
                self.block(&mut catch.body);
                State::Dirty
            }
            Expr::Undecided { operation, .. } => return self.expr(operation),
        })
    }
}
