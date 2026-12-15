use super::{Checked, fail};
use crate::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Change {
    Untouched,
    Separate,
    Extends(LocalId),
    Unknown,
}

impl Change {
    fn keeps_old_parts(self) -> bool {
        self == Self::Untouched || self == Self::Separate
    }

    fn meet(self, other: Self) -> Self {
        if self == other {
            self
        } else if self.keeps_old_parts() && other.keeps_old_parts() {
            Self::Separate
        } else {
            Self::Unknown
        }
    }
}

struct Changes<'a> {
    program: &'a Program,
    scalars: &'a [bool],
    function: &'a Function,
    of: Vec<Change>,
    handlers: Vec<(RegionId, bool)>,
}

pub(super) fn check(program: &Program, function: &Function, scalars: &[bool]) -> Checked {
    let mut changes = Changes {
        program,
        scalars,
        function,
        of: vec![Change::Untouched; function.locals.len()],
        handlers: Vec::new(),
    };
    changes.block(&function.body)?;
    Ok(())
}

impl Changes<'_> {
    fn of(&self, operand: &Operand) -> Change {
        if let Operand::Local { local, .. } = operand {
            self.of[local.0 as usize]
        } else {
            Change::Untouched
        }
    }

    fn all_keep<'o>(&self, mut operands: impl Iterator<Item = &'o Operand>) -> bool {
        operands.all(|operand| self.of(operand).keeps_old_parts())
    }

    fn stores<'o>(&self, operands: impl Iterator<Item = &'o Operand>) -> Change {
        if self.all_keep(operands) {
            Change::Separate
        } else {
            Change::Unknown
        }
    }

    fn handler_intact(&self, evidence: &EvidenceRef) -> bool {
        match evidence {
            EvidenceRef::Param(_) => true,
            EvidenceRef::Installed(region) => self
                .handlers
                .iter()
                .rev()
                .find(|(installed, _)| installed == region)
                .is_some_and(|(_, intact)| *intact),
        }
    }

    fn scalar(&self, ty: TypeId) -> bool {
        self.scalars[ty.0 as usize]
    }

    fn kind(&self, ty: TypeId) -> &TypeKind {
        &self.program.types[ty.0 as usize].kind
    }

    fn block(&mut self, block: &Block) -> Checked<Option<Change>> {
        work!(VALIDATION, block.statements.len() + 1);
        for statement in &block.statements {
            let (local, value) = match statement {
                Stmt::Let { local, value, .. } => (Some(*local), value),
                Stmt::Do { value, .. } => (None, value),
            };
            let change = self.expr(value)?;
            if let Some(local) = local {
                let ty = self.function.locals[local.0 as usize].ty;
                self.of[local.0 as usize] = if self.scalar(ty) {
                    Change::Untouched
                } else {
                    change.unwrap_or(Change::Untouched)
                };
            }
        }
        match &block.end {
            BlockEnd::Yield(value) => self.expr(value),
            BlockEnd::TailCall(tail) => {
                self.tail(tail)?;
                Ok(None)
            }
            BlockEnd::Fail { .. } | BlockEnd::Unreachable(_) => Ok(None),
        }
    }

    fn tail(&self, tail: &TailCall) -> Checked {
        if tail.frontiers.is_empty() {
            return Ok(());
        }
        if tail.frontiers.len() != tail.call.args.len() {
            return fail("a tail call needs one frontier per argument");
        }
        for (i, ((argument, mode), frontier)) in tail
            .call
            .args
            .iter()
            .zip(&tail.arg_modes)
            .zip(&tail.frontiers)
            .enumerate()
        {
            let change = self.of(argument);
            let proven = match frontier {
                Frontier::Whole => true,
                Frontier::Clean => change.keeps_old_parts(),
                Frontier::Appended(base) => {
                    change == Change::Extends(*base) && matches!(mode, ArgMode::Reuses(_))
                }
            };
            if !proven {
                return fail(format!(
                    "frontier of tail argument {i}: {frontier:?} cannot be proven"
                ));
            }
        }
        Ok(())
    }

    fn arms<'b>(&mut self, arms: impl Iterator<Item = &'b Block>) -> Checked<Option<Change>> {
        let mut joined: Option<Change> = None;
        for arm in arms {
            if let Some(change) = self.block(arm)? {
                joined = Some(joined.map_or(change, |seen| seen.meet(change)));
            }
        }
        Ok(joined)
    }

    fn consumed(&self, ty: TypeId, base: &Operand, op: GrowOp, args: &[Operand]) -> Change {
        if !self.all_keep(args.iter()) {
            return Change::Unknown;
        }
        let before = self.of(base);
        let address_free = match self.kind(ty) {
            TypeKind::String => op == GrowOp::Concat,
            TypeKind::Array(item) => {
                if !self.scalar(*item) && matches!(op, GrowOp::Append | GrowOp::Concat) {
                    return match (before, base) {
                        (Change::Untouched, Operand::Local { local, .. }) => {
                            Change::Extends(*local)
                        }
                        (Change::Extends(origin), _) => Change::Extends(origin),
                        _ => Change::Unknown,
                    };
                }
                self.scalar(*item)
            }
            TypeKind::Set(item) => self.scalar(*item),
            TypeKind::Map(key, value) => self.scalar(*key) && self.scalar(*value),
            _ => false,
        };
        if address_free && before.keeps_old_parts() {
            Change::Separate
        } else {
            Change::Unknown
        }
    }

    fn expr(&mut self, expr: &Expr) -> Checked<Option<Change>> {
        let change = match expr {
            Expr::Switch(switch) => {
                return self.arms(switch.cases.iter().map(|c| &c.body).chain(&switch.default));
            }
            Expr::If {
                then, otherwise, ..
            } => return self.arms([then, otherwise].into_iter()),
            Expr::Block(block) => return self.block(block),
            Expr::With(with) => {
                let intact = self.all_keep(with.args.iter())
                    && with.evidence.iter().all(|e| self.handler_intact(e));
                self.handlers.push((with.region, intact));
                return self.block(&with.body);
            }
            Expr::Undecided { operation, .. } => return self.expr(operation),
            Expr::Catch(catch) => {
                self.block(&catch.body)?;
                Change::Unknown
            }
            Expr::Operand(value)
            | Expr::Field { value, .. }
            | Expr::VariantField { value, .. }
            | Expr::UnionMember { value, .. }
            | Expr::ArrayItem { value, .. }
            | Expr::ArraySlice { value, .. }
            | Expr::MatchTemplate { value, .. }
            | Expr::InjectUnion { value, .. }
            | Expr::TimeField { value, .. } => {
                let source = self.of(value);
                if source.keeps_old_parts() {
                    source
                } else {
                    Change::Unknown
                }
            }
            Expr::Prim { .. } | Expr::Check { .. } | Expr::Interpolate { .. } => Change::Separate,
            Expr::Record { fields, .. }
            | Expr::Variant { fields, .. }
            | Expr::Set { items: fields, .. } => self.stores(fields.iter()),
            Expr::Map { entries, .. } => {
                self.stores(entries.iter().flat_map(|(key, value)| [key, value]))
            }
            Expr::Array { items, .. } => self.stores(items.iter().map(|item| match item {
                Element::Item(v) | Element::Spread(v) => v,
            })),
            Expr::Closure {
                captures, evidence, ..
            } => {
                if evidence.iter().all(|e| matches!(e, EvidenceRef::Param(_))) {
                    self.stores(captures.iter())
                } else {
                    Change::Unknown
                }
            }
            Expr::Grow {
                op,
                ty,
                base,
                args,
                consumes: true,
            } => self.consumed(*ty, base, *op, args),
            Expr::Grow { base, args, .. } => self.stores(std::iter::once(base).chain(args.iter())),
            Expr::RecordUpdate {
                ty,
                base,
                fields,
                consumes,
            } => {
                let values = fields.iter().map(|(_, v)| v);
                let only_scalars = match self.kind(*ty) {
                    TypeKind::Record { fields: declared } => fields.iter().all(|(index, _)| {
                        declared
                            .get(*index as usize)
                            .is_some_and(|f| self.scalar(f.ty))
                    }),
                    _ => false,
                };
                if (!*consumes || only_scalars) && self.of(base).keeps_old_parts() {
                    self.stores(values)
                } else {
                    Change::Unknown
                }
            }
            Expr::Call(call) => {
                if let Callee::Function(id) = call.callee
                    && self.program.function(id).instance.source == "$copy"
                {
                    Change::Separate
                } else if call
                    .evidence
                    .iter()
                    .any(|e| matches!(e, EvidenceRef::Installed(_)))
                {
                    Change::Unknown
                } else if let Callee::Operation { handler, .. } = &call.callee
                    && !self.handler_intact(handler)
                {
                    Change::Unknown
                } else if let Callee::Closure(value) = &call.callee {
                    if self.of(value).keeps_old_parts() {
                        self.stores(call.args.iter())
                    } else {
                        Change::Unknown
                    }
                } else {
                    self.stores(call.args.iter())
                }
            }
        };
        Ok(Some(change))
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

    fn checked(program: &Program) -> Checked {
        let scalars: Vec<bool> = (0..program.types.len())
            .map(|i| super::super::scalar(program, TypeId(i as u32)))
            .collect();
        check(program, &program.functions[1], &scalars)
    }

    #[test]
    fn a_value_read_back_from_a_handler_set_up_with_an_extended_array_is_not_clean() {
        assert!(checked(&handled(read(4))).is_err());
        assert!(checked(&handled(read(5))).is_ok());
    }
}
