use std::collections::{BTreeSet, HashMap};

use tero_ast::Item;
use tero_base::Span;
use tero_resolve::DefId;
use tero_types::{FnSig, Ty, TyId, TypeDefInfo, TypeDefKind};

use super::{Checker, T, VarOrigin};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Number {
    Int,
    Float,
    Decimal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) definite: bool,
    pub(crate) opaque: bool,
}

impl Held {
    fn merge(&mut self, other: Held) {
        self.definite |= other.definite;
        self.opaque |= other.opaque;
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Summary {
    definite: bool,
    address: bool,
    opaque: bool,
    hidden: Held,
    context: Held,
    snapshots: BTreeSet<u32>,
    params: BTreeSet<u32>,
    nonzero: BTreeSet<u32>,
}

#[derive(Debug, Default)]
pub(crate) struct Dependency {
    pub(crate) definite: bool,
    pub(crate) address: bool,
    pub(crate) opaque: bool,
    pub(crate) hidden: Held,
    pub(crate) params: Vec<(DefId, u32)>,
}

impl Checker<'_> {
    pub(crate) fn named(&self, def: DefId) -> T {
        T::Named(def, Vec::new())
    }

    pub(crate) fn int_t(&self) -> T {
        self.named(self.b.int)
    }

    pub(crate) fn bool_t(&self) -> T {
        self.named(self.b.bool)
    }

    pub(crate) fn string_t(&self) -> T {
        self.named(self.b.string)
    }

    pub(crate) fn unit_t(&self) -> T {
        self.named(self.b.unit)
    }

    pub(crate) fn never_t(&self) -> T {
        self.named(self.b.never)
    }

    pub(crate) fn array_t(&self, item: T) -> T {
        T::Named(self.b.array, vec![item])
    }

    pub(crate) fn fresh(&mut self, origin: VarOrigin, span: Span) -> T {
        self.vars.fresh(origin, span)
    }

    pub(crate) fn shallow(&self, ty: &T) -> T {
        self.vars.shallow(ty)
    }

    pub(crate) fn is_def(&self, ty: &T, def: DefId) -> bool {
        matches!(self.vars.shallow(ty), T::Named(found, _) if found == def)
    }

    pub(crate) fn is_never(&self, ty: &T) -> bool {
        self.is_def(ty, self.b.never)
    }

    pub(crate) fn is_unit(&self, ty: &T) -> bool {
        self.is_def(ty, self.b.unit)
    }

    pub(crate) fn is_error(&self, ty: &T) -> bool {
        matches!(self.vars.shallow(ty), T::Error)
    }

    pub(crate) fn number_of(&self, ty: &T) -> Option<Number> {
        match self.vars.shallow(ty) {
            T::Named(def, _) if def == self.b.int => Some(Number::Int),
            T::Named(def, _) if def == self.b.float => Some(Number::Float),
            T::Named(def, _) if def == self.b.decimal => Some(Number::Decimal),
            _ => None,
        }
    }

    pub(crate) fn int_or_decimal(&self, ty: &T) -> bool {
        matches!(self.number_of(ty), Some(Number::Int | Number::Decimal))
    }

    pub(crate) fn def_name(&self, def: DefId) -> &str {
        &self.resolved.defs[def.0 as usize].name
    }

    pub(crate) fn type_info(&self, def: DefId) -> Option<TypeDefInfo> {
        self.typed.type_defs.get(&def).cloned()
    }

    pub(crate) fn sig(&self, def: DefId) -> Option<FnSig> {
        self.typed.signatures.get(&def).cloned()
    }

    pub(crate) fn brand_inner(&self, ty: &T) -> Option<T> {
        match self.vars.shallow(ty) {
            T::Named(def, args) => match self.typed.type_defs.get(&def).map(|info| &info.kind) {
                Some(TypeDefKind::Brand(inner)) => Some(self.t_from_ty(*inner, Some((def, &args)))),
                _ => None,
            },
            _ => None,
        }
    }

    pub(crate) fn is_time_type(&self, def: DefId) -> bool {
        [
            self.b.instant,
            self.b.zoned_date_time,
            self.b.date_time,
            self.b.date,
            self.b.time,
            self.b.year_month,
            self.b.month_day,
            self.b.duration,
            self.b.time_zone,
        ]
        .contains(&def)
    }

    pub(crate) fn t_from_ty(&self, ty: TyId, subst: Option<(DefId, &[T])>) -> T {
        match self.typed.types.get(ty) {
            Ty::Named { def, args } => T::Named(
                *def,
                args.iter().map(|arg| self.t_from_ty(*arg, subst)).collect(),
            ),
            Ty::Function { params, result } => T::Fun(
                params
                    .iter()
                    .map(|param| self.t_from_ty(*param, subst))
                    .collect(),
                Box::new(self.t_from_ty(*result, subst)),
            ),
            Ty::Param { owner, index } => match subst {
                Some((target, args)) if target == *owner && (*index as usize) < args.len() => {
                    args[*index as usize].clone()
                }
                _ => T::Param(*owner, *index),
            },
            Ty::Union(members) => T::Union(
                members
                    .iter()
                    .map(|member| self.t_from_ty(*member, subst))
                    .collect(),
            ),
            Ty::FinalSnapshot { machine } => T::Final(*machine),
            Ty::Error => T::Error,
        }
    }

    pub(crate) fn ty_from_t(&mut self, ty: &T) -> Option<TyId> {
        crate::work::work!(RESOLUTIONS);
        let resolved = self.vars.deep(ty);
        self.intern_resolved(&resolved)
    }

    fn intern_resolved(&mut self, ty: &T) -> Option<TyId> {
        match ty {
            T::Var(_) => None,
            T::Named(def, args) => {
                let args = args
                    .iter()
                    .map(|arg| self.intern_resolved(arg))
                    .collect::<Option<Vec<_>>>()?;
                Some(self.typed.types.intern(Ty::Named { def: *def, args }))
            }
            T::Fun(params, result) => {
                let params = params
                    .iter()
                    .map(|param| self.intern_resolved(param))
                    .collect::<Option<Vec<_>>>()?;
                let result = self.intern_resolved(result)?;
                Some(self.typed.types.intern(Ty::Function { params, result }))
            }
            T::Param(owner, index) => Some(self.typed.types.intern(Ty::Param {
                owner: *owner,
                index: *index,
            })),
            T::Union(members) => {
                let members = members
                    .iter()
                    .map(|member| self.intern_resolved(member))
                    .collect::<Option<Vec<_>>>()?;
                match self.typed.types.union(&members) {
                    Ok(id) => Some(id),
                    Err(_) => Some(self.typed.types.intern(Ty::Error)),
                }
            }
            T::Final(machine) => Some(
                self.typed
                    .types
                    .intern(Ty::FinalSnapshot { machine: *machine }),
            ),
            T::Error => Some(self.typed.types.intern(Ty::Error)),
        }
    }

    pub(crate) fn error_ty(&mut self) -> TyId {
        self.typed.types.intern(Ty::Error)
    }

    pub(crate) fn show(&self, ty: &T) -> String {
        match self.vars.shallow(ty) {
            T::Var(_) => "an unknown type".to_string(),
            T::Named(def, args) => {
                let name = self.def_name(def);
                if args.is_empty() {
                    name.to_string()
                } else {
                    let shown: Vec<String> = args.iter().map(|arg| self.show(arg)).collect();
                    format!("{name}<{}>", shown.join(", "))
                }
            }
            T::Fun(params, result) => {
                let shown: Vec<String> = params.iter().map(|param| self.show(param)).collect();
                format!("({}) => {}", shown.join(", "), self.show(&result))
            }
            T::Param(owner, index) => self
                .param_names
                .get(&(owner, index))
                .cloned()
                .unwrap_or_else(|| "a type parameter".to_string()),
            T::Union(members) => {
                let shown: Vec<String> = members.iter().map(|member| self.show(member)).collect();
                shown.join(" | ")
            }
            T::Final(machine) => format!("the final snapshot of {}", self.def_name(machine)),
            T::Error => "an erroneous type".to_string(),
        }
    }

    pub(crate) fn register_param_names(&mut self) {
        let input = self.input;
        for (file_index, file) in input.program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                let Some(def) = self.items.def_of(file_index, item_index, item) else {
                    continue;
                };
                match item {
                    Item::Type(decl) => {
                        for (index, name) in decl.params.iter().enumerate() {
                            self.param_names
                                .insert((def, index as u32), name.text.clone());
                        }
                    }
                    Item::Function(decl) => {
                        for (index, name) in decl.type_params.iter().enumerate() {
                            self.param_names
                                .insert((def, index as u32), name.text.clone());
                        }
                    }
                    Item::Effect(decl) => {
                        for operation in &decl.operations {
                            if let Some(op) = self.resolved.member(def, &operation.name.text) {
                                for (index, name) in operation.type_params.iter().enumerate() {
                                    self.param_names
                                        .insert((op, index as u32), name.text.clone());
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    pub(crate) fn dependency(&self, ty: &T) -> Dependency {
        let mut dependency = Dependency::default();
        let mut approximations = HashMap::new();
        self.walk_dependency(ty, &mut dependency, &mut approximations);
        dependency
    }

    fn walk_dependency(
        &self,
        ty: &T,
        dependency: &mut Dependency,
        approximations: &mut HashMap<DefId, Summary>,
    ) {
        match &self.vars.shallow(ty) {
            T::Fun(..) => dependency.definite = true,
            T::Named(def, _) if *def == self.b.address => dependency.address = true,
            T::Final(machine) => {
                let summary = self.summary_of(*machine, approximations);
                dependency.hidden.merge(summary.context);
            }
            T::Param(owner, index) => {
                if !dependency.params.contains(&(*owner, *index)) {
                    dependency.params.push((*owner, *index));
                }
            }
            T::Union(members) => {
                for member in members {
                    self.walk_dependency(member, dependency, approximations);
                }
            }
            T::Named(def, args) => match self.typed.type_defs.get(def).map(|info| &info.kind) {
                None => {}
                Some(TypeDefKind::Intrinsic) => {
                    for arg in args {
                        self.walk_dependency(arg, dependency, approximations);
                    }
                    if *def == self.b.snapshot
                        && let Some(arg) = args.first()
                    {
                        self.walk_snapshotted(arg, dependency, approximations);
                    }
                }
                Some(_) => {
                    let summary = self.summary_of(*def, approximations);
                    dependency.definite |= summary.definite;
                    dependency.address |= summary.address;
                    dependency.opaque |= summary.opaque || self.is_opaque_type(*def);
                    dependency.hidden.merge(summary.hidden);
                    for index in &summary.snapshots {
                        if let Some(arg) = args.get(*index as usize) {
                            self.walk_snapshotted(arg, dependency, approximations);
                        }
                    }
                    for index in summary.params {
                        if let Some(arg) = args.get(index as usize) {
                            self.walk_dependency(arg, dependency, approximations);
                        }
                    }
                }
            },
            _ => {}
        }
    }

    fn walk_snapshotted(
        &self,
        machine: &T,
        dependency: &mut Dependency,
        approximations: &mut HashMap<DefId, Summary>,
    ) {
        if let T::Named(machine, _) = self.vars.shallow(machine) {
            let summary = self.summary_of(machine, approximations);
            dependency.hidden.merge(summary.context);
        }
    }

    fn summary_of(&self, def: DefId, approximations: &mut HashMap<DefId, Summary>) -> Summary {
        if let Some(found) = approximations.get(&def) {
            return found.clone();
        }
        approximations.insert(def, Summary::default());
        loop {
            let mut next = Summary::default();
            for field in self.declared_field_types(def) {
                self.summarise_ty(field, def, &mut next, approximations);
            }
            self.summarise_context(def, &mut next, approximations);
            if approximations.get(&def) == Some(&next) {
                approximations.remove(&def);
                return next;
            }
            approximations.insert(def, next);
        }
    }

    fn is_opaque_type(&self, def: DefId) -> bool {
        self.typed
            .type_defs
            .get(&def)
            .is_some_and(|info| info.opaque)
    }

    fn summarise_context(
        &self,
        def: DefId,
        summary: &mut Summary,
        approximations: &mut HashMap<DefId, Summary>,
    ) {
        let Some(info) = self.typed.machines.get(&def) else {
            return;
        };
        let mut context = Summary::default();
        self.summarise_ty(info.context, def, &mut context, approximations);
        summary.context = Held {
            definite: context.definite || context.hidden.definite,
            opaque: context.opaque || context.hidden.opaque,
        };
    }

    fn declared_field_types(&self, def: DefId) -> Vec<TyId> {
        match self.typed.type_defs.get(&def).map(|info| &info.kind) {
            Some(TypeDefKind::Brand(inner)) => vec![*inner],
            Some(TypeDefKind::Record(fields)) => fields.iter().map(|field| field.ty).collect(),
            Some(TypeDefKind::Sum(variants)) => variants
                .iter()
                .flat_map(|variant| variant.fields.iter().flatten())
                .map(|field| field.ty)
                .collect(),
            _ => Vec::new(),
        }
    }

    fn summarise_ty(
        &self,
        ty: TyId,
        owner: DefId,
        summary: &mut Summary,
        approximations: &mut HashMap<DefId, Summary>,
    ) {
        match self.typed.types.get(ty).clone() {
            Ty::Function { .. } => summary.definite = true,
            Ty::Named { def, .. } if def == self.b.address => summary.address = true,
            Ty::Param {
                owner: param_owner,
                index,
            } => {
                if param_owner == owner {
                    summary.params.insert(index);
                }
            }
            Ty::Union(members) => {
                for member in members {
                    self.summarise_ty(member, owner, summary, approximations);
                }
            }
            Ty::Named { def, args } => {
                if def == self.b.non_zero {
                    self.note_nonzero_params(&args, owner, &mut summary.nonzero);
                }
                match self.typed.type_defs.get(&def).map(|info| &info.kind) {
                    None => {}
                    Some(TypeDefKind::Intrinsic) => {
                        if def == self.b.snapshot
                            && let Some(arg) = args.first()
                        {
                            self.summarise_snapshotted(*arg, owner, summary, approximations);
                        }
                        for arg in args {
                            self.summarise_ty(arg, owner, summary, approximations);
                        }
                    }
                    Some(_) => {
                        let inner = self.summary_of(def, approximations);
                        summary.definite |= inner.definite;
                        summary.address |= inner.address;
                        summary.opaque |= inner.opaque || self.is_opaque_type(def);
                        summary.hidden.merge(inner.hidden);
                        for index in &inner.snapshots {
                            if let Some(arg) = args.get(*index as usize) {
                                self.summarise_snapshotted(*arg, owner, summary, approximations);
                            }
                        }
                        let demanded: Vec<TyId> = inner
                            .nonzero
                            .iter()
                            .filter_map(|index| args.get(*index as usize).copied())
                            .collect();
                        self.note_nonzero_params(&demanded, owner, &mut summary.nonzero);
                        for index in inner.params {
                            if let Some(arg) = args.get(index as usize) {
                                self.summarise_ty(*arg, owner, summary, approximations);
                            }
                        }
                    }
                }
            }
            Ty::FinalSnapshot { machine } => {
                let inner = self.summary_of(machine, approximations);
                summary.hidden.merge(inner.context);
            }
            Ty::Error => {}
        }
    }

    fn summarise_snapshotted(
        &self,
        machine: TyId,
        owner: DefId,
        summary: &mut Summary,
        approximations: &mut HashMap<DefId, Summary>,
    ) {
        match self.typed.types.get(machine).clone() {
            Ty::Named { def, .. } => {
                let inner = self.summary_of(def, approximations);
                summary.hidden.merge(inner.context);
            }
            Ty::Param {
                owner: param_owner,
                index,
            } if param_owner == owner => {
                summary.snapshots.insert(index);
            }
            _ => {}
        }
    }

    pub(crate) fn nonzero_params_of(&self, def: DefId) -> BTreeSet<u32> {
        self.summary_of(def, &mut HashMap::new()).nonzero
    }

    fn note_nonzero_params(&self, args: &[TyId], owner: DefId, found: &mut BTreeSet<u32>) {
        for arg in args {
            if let Ty::Param {
                owner: param_owner,
                index,
            } = self.typed.types.get(*arg)
                && *param_owner == owner
            {
                found.insert(*index);
            }
        }
    }

    pub(crate) fn nonzero_params_in(&self, ty: TyId, owner: DefId, found: &mut BTreeSet<u32>) {
        match self.typed.types.get(ty).clone() {
            Ty::Function { params, result } => {
                for param in params {
                    self.nonzero_params_in(param, owner, found);
                }
                self.nonzero_params_in(result, owner, found);
            }
            Ty::Union(members) => {
                for member in members {
                    self.nonzero_params_in(member, owner, found);
                }
            }
            Ty::Named { def, args } => {
                if def == self.b.non_zero {
                    self.note_nonzero_params(&args, owner, found);
                } else if !matches!(
                    self.typed.type_defs.get(&def).map(|info| &info.kind),
                    Some(TypeDefKind::Intrinsic) | None
                ) {
                    let demanded: Vec<TyId> = self
                        .summary_of(def, &mut HashMap::new())
                        .nonzero
                        .iter()
                        .filter_map(|index| args.get(*index as usize).copied())
                        .collect();
                    self.note_nonzero_params(&demanded, owner, found);
                }
                for arg in args {
                    self.nonzero_params_in(arg, owner, found);
                }
            }
            Ty::Param { .. } | Ty::FinalSnapshot { .. } | Ty::Error => {}
        }
    }
}
