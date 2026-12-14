use std::collections::HashSet;

use tero_resolve::DefId;
use tero_types::{FieldInfo, Ty, TyId, TypeDefKind};

use super::Context;

#[derive(Clone, Debug)]
pub(super) enum Domain {
    Named(DefId, Vec<Domain>),
    Union(Vec<Domain>),
    Other,
}

impl Domain {
    pub fn named(&self) -> Option<(DefId, &[Domain])> {
        match self {
            Self::Named(def, args) => Some((*def, args)),
            _ => None,
        }
    }
}

impl<'a> Context<'a> {
    pub fn domain(&self, ty: TyId) -> Option<Domain> {
        self.instantiate(ty, None)
    }

    fn instantiate(&self, ty: TyId, subst: Option<(DefId, &[Domain])>) -> Option<Domain> {
        let list = |types: &[TyId]| {
            types
                .iter()
                .map(|id| self.instantiate(*id, subst))
                .collect::<Option<Vec<_>>>()
        };
        match self.typed.types.get(ty) {
            Ty::Named { def, args } => Some(Domain::Named(*def, list(args)?)),
            Ty::Union(members) => Some(Domain::Union(list(members)?)),
            Ty::Param { owner, index } => match subst {
                Some((def, args)) if def == *owner => args.get(*index as usize).cloned(),
                _ => Some(Domain::Other),
            },
            Ty::Function { .. } | Ty::FinalSnapshot { .. } => Some(Domain::Other),
            Ty::Error => None,
        }
    }

    pub fn kind(&self, def: DefId) -> Option<&'a TypeDefKind> {
        self.typed.type_defs.get(&def).map(|info| &info.kind)
    }

    pub fn fields(&self, owner: &Domain, fields: &[FieldInfo]) -> Option<Vec<Domain>> {
        let subst = owner.named()?;
        fields
            .iter()
            .map(|f| self.instantiate(f.ty, Some(subst)))
            .collect()
    }

    pub fn sum(&self, ty: &Domain) -> bool {
        match ty {
            Domain::Union(_) => true,
            Domain::Named(def, _) => matches!(self.kind(*def), Some(TypeDefKind::Sum(_))),
            Domain::Other => false,
        }
    }

    pub fn inhabited(&self, ty: &Domain) -> bool {
        self.has_value(ty, &mut HashSet::new())
    }

    fn has_value(&self, ty: &Domain, visiting: &mut HashSet<(DefId, Vec<bool>)>) -> bool {
        let (def, args) = match ty {
            Domain::Other => return true,
            Domain::Union(members) => return members.iter().any(|m| self.has_value(m, visiting)),
            Domain::Named(def, args) => (*def, args),
        };
        if def == self.b.never {
            return false;
        }
        let Some(kind) = self.kind(def) else {
            return true;
        };
        if matches!(kind, TypeDefKind::Intrinsic) {
            return true;
        }
        let key = (
            def,
            args.iter()
                .map(|arg| self.has_value(arg, visiting))
                .collect(),
        );
        if !visiting.insert(key.clone()) {
            return false;
        }
        let mut all = |fields: &[FieldInfo]| {
            self.fields(ty, fields)
                .is_some_and(|types| types.iter().all(|field| self.has_value(field, visiting)))
        };
        let result = match kind {
            TypeDefKind::Sum(variants) => variants
                .iter()
                .any(|v| v.fields.as_deref().is_none_or(&mut all)),
            TypeDefKind::Record(fields) => all(fields),
            TypeDefKind::Brand(inner) => self
                .instantiate(*inner, Some((def, args)))
                .is_some_and(|d| self.has_value(&d, visiting)),
            TypeDefKind::Intrinsic => true,
        };
        visiting.remove(&key);
        result
    }

    pub fn variants(&self, ty: &Domain) -> Vec<u32> {
        let Some((def, _)) = ty.named() else {
            return Vec::new();
        };
        let Some(TypeDefKind::Sum(variants)) = self.kind(def) else {
            return Vec::new();
        };
        variants
            .iter()
            .enumerate()
            .filter(|(_, v)| {
                v.fields.as_deref().is_none_or(|fields| {
                    self.fields(ty, fields)
                        .is_some_and(|types| types.iter().all(|f| self.inhabited(f)))
                })
            })
            .map(|(i, _)| i as u32)
            .collect()
    }
}
