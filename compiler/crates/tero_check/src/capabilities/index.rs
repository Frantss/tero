use std::collections::HashMap;

use tero_ast::{CapabilityRef, FileAst, Item, NodeId};
use tero_base::Span;
use tero_resolve::{Def, DefId, DefKind, ItemRef, Res};
use tero_types::{CallInfo, CapRef, FnSig, Ty, TyId, TypeDefKind, TypedProgram};

use crate::CheckInput;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FailureKind {
    Sum,
    Param,
    Union,
    NotSum,
    Unknown,
}

pub(crate) struct ItemSite<'a> {
    pub file: &'a FileAst,
    pub item: &'a Item,
    pub def: Option<DefId>,
}

pub(crate) struct Ctx<'a> {
    pub input: &'a CheckInput<'a>,
    pub typed: &'a TypedProgram,
    by_item: HashMap<ItemRef, DefId>,
}

impl<'a> Ctx<'a> {
    pub fn new(input: &'a CheckInput<'a>, typed: &'a TypedProgram) -> Ctx<'a> {
        let by_item = input
            .resolved
            .defs
            .iter()
            .filter(|def| {
                matches!(
                    def.kind,
                    DefKind::Function
                        | DefKind::Handler
                        | DefKind::HandlerGroup
                        | DefKind::Effect
                        | DefKind::Test
                        | DefKind::Suite
                        | DefKind::Machine
                )
            })
            .map(|def| (def.item, def.id))
            .collect();
        Ctx {
            input,
            typed,
            by_item,
        }
    }

    pub fn sites(&self) -> Vec<ItemSite<'a>> {
        let mut sites = Vec::new();
        for (file_index, file) in self.input.program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                let item_ref = ItemRef {
                    file_index: file_index as u32,
                    item_index: item_index as u32,
                };
                sites.push(ItemSite {
                    file,
                    item,
                    def: self.by_item.get(&item_ref).copied(),
                });
            }
        }
        sites
    }

    pub fn def(&self, id: DefId) -> &'a Def {
        self.input.resolved.def(id)
    }

    pub fn item_of(&self, def: &Def) -> Option<&'a Item> {
        self.input
            .program
            .files
            .get(def.item.file_index as usize)?
            .items
            .get(def.item.item_index as usize)
    }

    pub fn signature(&self, def: DefId) -> Option<&'a FnSig> {
        self.typed.signatures.get(&def)
    }

    pub fn call(&self, id: NodeId) -> Option<&'a CallInfo> {
        self.typed.calls.get(&id)
    }

    pub fn resolved_def(&self, id: NodeId) -> Option<DefId> {
        match self.input.resolved.res(id)? {
            Res::Def(def) => Some(def),
            _ => None,
        }
    }

    pub fn cap_ref(&self, reference: &CapabilityRef) -> Option<CapRef> {
        let capability = self.resolved_def(reference.name.id)?;
        let tag = match &reference.tag {
            Some(tag) => Some(self.resolved_def(tag.id)?),
            None => None,
        };
        Some(CapRef { capability, tag })
    }

    pub fn declared_caps(&self, lines: &Option<Vec<CapabilityRef>>) -> Option<Vec<(CapRef, Span)>> {
        let mut declared = Vec::new();
        for reference in lines.as_deref().unwrap_or_default() {
            declared.push((self.cap_ref(reference)?, reference.span));
        }
        Some(declared)
    }

    pub fn display(&self, cap: CapRef) -> String {
        let name = &self.def(cap.capability).name;
        match cap.tag {
            Some(tag) => format!("{name}<{}>", self.def(tag).name),
            None => name.clone(),
        }
    }

    pub fn type_name(&self, ty: TyId) -> String {
        match self.typed.types.get(ty) {
            Ty::Named { def, .. } => self.def(*def).name.clone(),
            Ty::Param { owner, index } => {
                format!("type parameter {index} of {}", self.def(*owner).name)
            }
            Ty::Union(members) => members
                .iter()
                .map(|member| self.type_name(*member))
                .collect::<Vec<_>>()
                .join(" | "),
            Ty::Function { .. } => "a function type".to_string(),
            Ty::FinalSnapshot { .. } => "a final snapshot".to_string(),
            Ty::Error => "an unknown type".to_string(),
        }
    }

    pub fn failure_kind(&self, ty: TyId) -> FailureKind {
        match self.typed.types.get(ty) {
            Ty::Named { def, .. } => match self.typed.type_defs.get(def) {
                Some(info) => match info.kind {
                    TypeDefKind::Sum(_) => FailureKind::Sum,
                    _ => FailureKind::NotSum,
                },
                None => FailureKind::Unknown,
            },
            Ty::Param { .. } => FailureKind::Param,
            Ty::Union(_) => FailureKind::Union,
            Ty::Function { .. } | Ty::FinalSnapshot { .. } => FailureKind::NotSum,
            Ty::Error => FailureKind::Unknown,
        }
    }

    pub fn function_result(&self, ty: TyId) -> Option<TyId> {
        match self.typed.types.get(ty) {
            Ty::Function { result, .. } => Some(*result),
            _ => None,
        }
    }

    pub fn is_function_type(&self, ty: TyId) -> bool {
        matches!(self.typed.types.get(ty), Ty::Function { .. })
    }

    pub fn is_user_item(&self, site: &ItemSite) -> bool {
        self.input.is_user_file(site.file.file)
    }

    pub fn is_main(&self, def: &Def) -> bool {
        def.kind == DefKind::Function
            && def.namespace.is_none()
            && def.name == "main"
            && self.input.is_user_file(def.file)
    }
}
