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
}

pub(super) fn check(program: &Program, function: &Function, scalars: &[bool]) -> Checked {
    let mut changes = Changes {
        program,
        scalars,
        function,
        of: vec![Change::Untouched; function.locals.len()],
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
            Expr::With(with) => return self.block(&with.body),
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
