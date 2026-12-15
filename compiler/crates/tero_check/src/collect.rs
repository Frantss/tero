mod recursion;

use std::collections::{BTreeSet, HashMap};

use tero_ast::{
    CapabilityRef, FieldDecl, Item, Param, SignatureLines, TypeBody, TypeDecl, TypeExpr,
};
use tero_base::Diagnostics;
use tero_library::{Intrinsic, IntrinsicFunction};
use tero_resolve::{DefId, DefKind};
use tero_types::{
    BodyFacts, FieldInfo, FnSig, ObligationKind, ParamObligation, Ty, TyId, TypeDefInfo,
    TypeDefKind, TypedProgram, VariantInfo,
};

use crate::CheckInput;
use crate::infer::{Checker, T, resolve_builtins};

pub(crate) fn collect(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    let Some(builtins) = resolve_builtins(input) else {
        return;
    };
    typed.builtins = Some(builtins);
    let mut checker = Checker::new(input, typed, diagnostics, builtins);
    checker.collect_declarations();
}

impl Checker<'_> {
    pub(crate) fn collect_declarations(&mut self) {
        let input = self.input;
        self.register_types();
        self.deferred_type_checks = Some(Vec::new());
        for (file_index, file) in input.program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                let Some(def) = self.items.def_of(file_index, item_index, item) else {
                    continue;
                };
                if let Item::Type(decl) = item {
                    self.collect_type_body(def, decl);
                }
            }
        }
        self.run_deferred_type_checks();
        for (file_index, file) in input.program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                let Some(def) = self.items.def_of(file_index, item_index, item) else {
                    continue;
                };
                self.collect_item(def, item);
            }
        }
        self.check_recursive_records();
        self.check_overloading();
        let obligations = std::mem::take(&mut self.declared_obligations);
        for (def, list) in obligations {
            self.typed.param_obligations.insert(def, list);
        }
    }

    fn register_types(&mut self) {
        let input = self.input;
        let mut variant_defs: HashMap<(DefId, u32), DefId> = HashMap::new();
        let mut state_defs: HashMap<(DefId, u32), DefId> = HashMap::new();
        for def in &self.resolved.defs {
            match def.kind {
                DefKind::Variant { parent, index } => {
                    variant_defs.insert((parent, index), def.id);
                }
                DefKind::State { machine, index } => {
                    state_defs.insert((machine, index), def.id);
                }
                _ => {}
            }
        }
        for (file_index, file) in input.program.files.iter().enumerate() {
            for (item_index, item) in file.items.iter().enumerate() {
                if let Item::Machine(decl) = item {
                    if let Some(def) = self.items.def_of(file_index, item_index, item) {
                        self.register_machine_type(def, decl, &state_defs);
                    }
                    continue;
                }
                let Item::Type(decl) = item else { continue };
                let Some(def) = self.items.def_of(file_index, item_index, item) else {
                    continue;
                };
                let kind = match &decl.body {
                    None => TypeDefKind::Intrinsic,
                    Some(TypeBody::Record(_)) => TypeDefKind::Record(Vec::new()),
                    Some(TypeBody::Brand(_)) => TypeDefKind::Brand(self.error_ty()),
                    Some(TypeBody::Sum(variants)) => TypeDefKind::Sum(
                        variants
                            .iter()
                            .enumerate()
                            .filter_map(|(index, variant)| {
                                variant_defs.get(&(def, index as u32)).map(|variant_def| {
                                    VariantInfo {
                                        def: *variant_def,
                                        name: variant.name.text.clone(),
                                        fields: variant.fields.as_ref().map(|_| Vec::new()),
                                    }
                                })
                            })
                            .collect(),
                    ),
                };
                self.typed.type_defs.insert(
                    def,
                    TypeDefInfo {
                        params: decl.params.len() as u32,
                        opaque: decl.opaque,
                        kind,
                    },
                );
            }
        }
    }

    fn register_machine_type(
        &mut self,
        def: DefId,
        decl: &tero_ast::MachineDecl,
        state_defs: &HashMap<(DefId, u32), DefId>,
    ) {
        let variants = decl
            .states
            .iter()
            .enumerate()
            .filter_map(|(index, state)| {
                state_defs
                    .get(&(def, index as u32))
                    .map(|state_def| VariantInfo {
                        def: *state_def,
                        name: state.name.text.clone(),
                        fields: Some(Vec::new()),
                    })
            })
            .collect();
        self.typed.type_defs.insert(
            def,
            TypeDefInfo {
                params: 0,
                opaque: false,
                kind: TypeDefKind::Sum(variants),
            },
        );
    }

    fn collect_machine(&mut self, def: DefId, decl: &tero_ast::MachineDecl) {
        let parameters = self.params_of(&decl.params);
        let context = self.convert_type(&decl.context);
        let event = self.convert_type(&decl.event);
        let rejection = self.convert_type(&decl.rejection);
        let mut states = Vec::new();
        let mut variant_fields = Vec::new();
        for state in &decl.states {
            let state_def = self.resolved.member(def, &state.name.text);
            variant_fields.push(if state.fields.is_empty() {
                None
            } else {
                Some(self.convert_fields(&state.fields))
            });
            if let Some(state_def) = state_def {
                states.push(tero_types::StateInfo {
                    def: state_def,
                    name: state.name.text.clone(),
                    is_start: state.kind == tero_ast::StateKind::Start,
                    is_final: state.kind == tero_ast::StateKind::Final,
                });
            }
        }
        if let Some(TypeDefKind::Sum(infos)) = self
            .typed
            .type_defs
            .get_mut(&def)
            .map(|info| &mut info.kind)
        {
            for (info, fields) in infos.iter_mut().zip(variant_fields) {
                info.fields = fields;
            }
        }
        self.typed.machines.insert(
            def,
            tero_types::MachineInfo {
                parameters,
                context,
                event,
                rejection,
                states,
            },
        );
    }

    fn convert_fields(&mut self, fields: &[FieldDecl]) -> Vec<FieldInfo> {
        fields
            .iter()
            .map(|field| FieldInfo {
                name: field.name.text.clone(),
                ty: self.convert_type(&field.ty),
            })
            .collect()
    }

    fn collect_type_body(&mut self, def: DefId, decl: &TypeDecl) {
        self.conv_owner = Some(def);
        match &decl.body {
            None => {}
            Some(TypeBody::Record(fields)) => {
                let converted = self.convert_fields(fields);
                if let Some(info) = self.typed.type_defs.get_mut(&def) {
                    info.kind = TypeDefKind::Record(converted);
                }
            }
            Some(TypeBody::Brand(inner)) => {
                let converted = self.convert_type(inner);
                self.check_brand_inner(decl, inner, converted);
                if let Some(info) = self.typed.type_defs.get_mut(&def) {
                    info.kind = TypeDefKind::Brand(converted);
                }
            }
            Some(TypeBody::Sum(variants)) => {
                let mut converted = Vec::new();
                for variant in variants {
                    converted.push(
                        variant
                            .fields
                            .as_ref()
                            .map(|fields| self.convert_fields(fields)),
                    );
                }
                if let Some(TypeDefKind::Sum(infos)) = self
                    .typed
                    .type_defs
                    .get_mut(&def)
                    .map(|info| &mut info.kind)
                {
                    for (info, fields) in infos.iter_mut().zip(converted) {
                        info.fields = fields;
                    }
                }
            }
        }
        self.conv_owner = None;
    }

    fn check_brand_inner(&mut self, decl: &TypeDecl, inner: &TypeExpr, converted: TyId) {
        let wrapped = self.t_from_ty(converted, None);
        if matches!(wrapped, T::Fun(..)) {
            self.report(
                tero_rules::types::brand::INNER,
                inner.span,
                "a brand can wrap any type except a function type",
            );
        }
        if !decl.params.is_empty() {
            self.report(
                tero_rules::types::brand::INNER,
                inner.span,
                "a brand takes no type parameters",
            );
        }
    }

    fn needs_of(&mut self, lines: &SignatureLines) -> BTreeSet<tero_types::CapRef> {
        self.needs_list(lines.needs.as_deref())
    }

    fn needs_list(&mut self, needs: Option<&[CapabilityRef]>) -> BTreeSet<tero_types::CapRef> {
        needs
            .unwrap_or(&[])
            .iter()
            .filter_map(|reference| self.capability_ref(reference))
            .collect()
    }

    fn fails_list(&mut self, owner: DefId, fails: Option<&[TypeExpr]>) -> Vec<TyId> {
        let mut result = Vec::new();
        for expr in fails.unwrap_or(&[]) {
            let ty = self.convert_type(expr);
            if let Ty::Param {
                owner: param_owner,
                index,
            } = self.typed.types.get(ty).clone()
                && param_owner == owner
            {
                let list = self.declared_obligations.entry(owner).or_default();
                if !list.iter().any(|existing| {
                    existing.kind == ObligationKind::SumType && existing.param == index
                }) {
                    list.push(ParamObligation {
                        kind: ObligationKind::SumType,
                        param: index,
                        rule: tero_rules::failures::generic::FILL,
                        span: expr.span,
                    });
                }
            }
            result.push(ty);
        }
        result
    }

    fn params_of(&mut self, params: &[Param]) -> Vec<TyId> {
        params
            .iter()
            .map(|param| self.convert_type(&param.ty))
            .collect()
    }

    fn collect_item(&mut self, def: DefId, item: &Item) {
        match item {
            Item::Function(decl) => {
                self.conv_owner = Some(def);
                let params = self.params_of(&decl.params);
                let result = self.convert_type(&decl.result);
                let needs = self.needs_of(&decl.lines);
                let fails = self.fails_list(def, decl.lines.fails.as_deref());
                self.typed.signatures.insert(
                    def,
                    FnSig {
                        type_params: decl.type_params.len() as u32,
                        params,
                        result,
                        needs,
                        fails,
                    },
                );
                if decl.body.is_some() {
                    self.typed.bodies.insert(def, BodyFacts::default());
                }
                self.codec_obligations(def, decl);
                self.ordering_obligations(def, decl);
                self.conv_owner = None;
            }
            Item::Effect(decl) => {
                for operation in &decl.operations {
                    let Some(op) = self.resolved.member(def, &operation.name.text) else {
                        continue;
                    };
                    self.conv_owner = Some(op);
                    let params = self.params_of(&operation.params);
                    let result = self.convert_type(&operation.result);
                    let fails = self.fails_list(op, operation.fails.as_deref());
                    self.typed.signatures.insert(
                        op,
                        FnSig {
                            type_params: operation.type_params.len() as u32,
                            params,
                            result,
                            needs: BTreeSet::new(),
                            fails,
                        },
                    );
                    self.conv_owner = None;
                }
            }
            Item::Handler(decl) => {
                self.conv_owner = Some(def);
                let params = self.params_of(&decl.params);
                let unit = self.unit_ty();
                let needs = self.needs_of(&decl.lines);
                let fails = self.fails_list(def, decl.lines.fails.as_deref());
                self.typed.signatures.insert(
                    def,
                    FnSig {
                        type_params: 0,
                        params,
                        result: unit,
                        needs,
                        fails,
                    },
                );
                if decl.body.is_some() {
                    self.typed.bodies.insert(def, BodyFacts::default());
                }
                self.conv_owner = None;
            }
            Item::HandlerGroup(decl) => {
                self.conv_owner = Some(def);
                let params = self.params_of(&decl.params);
                let unit = self.unit_ty();
                let needs = self.needs_of(&decl.lines);
                let fails = self.fails_list(def, decl.lines.fails.as_deref());
                self.typed.signatures.insert(
                    def,
                    FnSig {
                        type_params: 0,
                        params,
                        result: unit,
                        needs,
                        fails,
                    },
                );
                self.typed.bodies.insert(def, BodyFacts::default());
                self.conv_owner = None;
            }
            Item::Machine(decl) => {
                self.conv_owner = Some(def);
                let params = self.params_of(&decl.params);
                let unit = self.unit_ty();
                let needs = self.needs_list(decl.needs.as_deref());
                self.typed.signatures.insert(
                    def,
                    FnSig {
                        type_params: 0,
                        params,
                        result: unit,
                        needs,
                        fails: Vec::new(),
                    },
                );
                self.typed.bodies.insert(def, BodyFacts::default());
                self.collect_machine(def, decl);
                self.conv_owner = None;
            }
            Item::Suite(decl) => {
                self.conv_owner = Some(def);
                let params = self.params_of(&decl.params);
                let unit = self.unit_ty();
                let needs = self.needs_list(decl.needs.as_deref());
                self.typed.signatures.insert(
                    def,
                    FnSig {
                        type_params: 0,
                        params,
                        result: unit,
                        needs,
                        fails: Vec::new(),
                    },
                );
                self.typed.bodies.insert(def, BodyFacts::default());
                self.conv_owner = None;
            }
            Item::Test(_) => {
                self.typed.bodies.insert(def, BodyFacts::default());
            }
            Item::Type(_) | Item::Constant(_) => {}
        }
    }

    fn codec_obligations(&mut self, def: DefId, decl: &tero_ast::FunctionDecl) {
        let in_json = self.input.graph.modules.iter().any(|module| {
            module.id == self.resolved.defs[def.0 as usize].module
                && module.kind == tero_project::ModuleKind::Standard(tero_library::StdModule::Json)
        });
        let decodes = decl
            .namespace
            .as_ref()
            .is_some_and(|namespace| namespace.text == "Json")
            && matches!(decl.name.text.as_str(), "to_value" | "decode");
        if in_json && decodes && !decl.type_params.is_empty() {
            self.declared_obligations
                .entry(def)
                .or_default()
                .push(ParamObligation {
                    kind: ObligationKind::NoForeignOpaque,
                    param: 0,
                    rule: tero_rules::json::codec::OPAQUE,
                    span: decl.name.span,
                });
        }
    }

    fn ordering_obligations(&mut self, def: DefId, decl: &tero_ast::FunctionDecl) {
        if !matches!(
            self.resolved.defs[def.0 as usize].intrinsic,
            Some(Intrinsic::Function(
                IntrinsicFunction::ExpectAtMost | IntrinsicFunction::ExpectAtLeast
            ))
        ) || decl.type_params.is_empty()
        {
            return;
        }
        self.declared_obligations
            .entry(def)
            .or_default()
            .push(ParamObligation {
                kind: ObligationKind::BuiltinOrdering,
                param: 0,
                rule: tero_rules::host::test::EXPECT_ORDERED,
                span: decl.name.span,
            });
    }

    fn unit_ty(&mut self) -> TyId {
        let unit = self.b.unit;
        self.typed.types.intern(Ty::Named {
            def: unit,
            args: Vec::new(),
        })
    }

    fn check_recursive_records(&mut self) {
        for cycle in recursion::self_containing(self.typed) {
            let def = cycle[0];
            let span = self.resolved.defs[def.0 as usize].span;
            let name = self.def_name(def).to_string();
            self.report(
                tero_rules::types::decl::RECURSIVE,
                span,
                format!("the type `{name}` contains itself with no way to end"),
            );
        }
    }

    fn check_overloading(&mut self) {
        let mut seen: HashMap<(tero_project::ModuleId, Option<DefId>, String), DefId> =
            HashMap::new();
        for def in &self.resolved.defs {
            if def.kind != DefKind::Function {
                continue;
            }
            let key = (def.module, def.namespace, def.name.clone());
            if let std::collections::hash_map::Entry::Vacant(slot) = seen.entry(key.clone()) {
                slot.insert(def.id);
            } else {
                let name = match def.namespace {
                    Some(namespace) => format!("{}.{}", self.def_name(namespace), def.name),
                    None => def.name.clone(),
                };
                let span = def.span;
                self.report(
                    tero_rules::functions::declaration::NO_OVERLOADING,
                    span,
                    format!("`{name}` is declared more than once"),
                );
            }
        }
    }
}
