use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use tero_ast::{Binder, FunctionDecl, HandlerDecl, Item, NodeId, WithClause};
use tero_base::Span;
use tero_core::{
    Capability, CapabilityId, Constant, ConstantId, FieldDef, Function, FunctionId, HandlerId,
    InstanceKey, Literal, Machine, MachineId, Operand, OperationSig, SuiteDef, SuiteId, TimeKind,
    TypeDef, TypeId, TypeKind, UndecidedUse, VariantDef,
};
use tero_library::{HostCapability, Intrinsic, IntrinsicType};
use tero_project::ModuleKind;
use tero_resolve::{Def, DefId, DefKind};
use tero_types::{CapRef, Ty, TyId, TypeDefKind};

use crate::LowerInput;

#[derive(Debug, Clone)]
pub struct LowerError {
    pub message: String,
    pub span: Option<Span>,
    pub unsupported: bool,
}

impl LowerError {
    pub fn at(mut self, span: Span) -> LowerError {
        self.span.get_or_insert(span);
        self
    }
}

pub type Lowered<T> = Result<T, LowerError>;

pub fn internal<T>(message: impl Into<String>) -> Lowered<T> {
    Err(LowerError {
        message: message.into(),
        span: None,
        unsupported: false,
    })
}

pub fn unsupported<T>(message: impl Into<String>, span: Option<Span>) -> Lowered<T> {
    Err(LowerError {
        message: message.into(),
        span,
        unsupported: true,
    })
}

#[derive(Clone, Debug, Default)]
pub struct Subst(pub Vec<(DefId, Vec<TypeId>)>);

impl Subst {
    pub fn of(owner: DefId, args: Vec<TypeId>) -> Subst {
        Subst(vec![(owner, args)])
    }

    pub fn get(&self, owner: DefId, index: u32) -> Option<TypeId> {
        self.0
            .iter()
            .rev()
            .find(|(candidate, _)| *candidate == owner)
            .and_then(|(_, args)| args.get(index as usize).copied())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Oracle {
    pub closure_nodes: HashSet<NodeId>,
    pub signatures: HashSet<String>,
}

pub struct ClosureInfo {
    pub node: NodeId,
    pub signature: String,
}

pub struct CapabilityEntry {
    pub capability: Capability,
    pub keys: Vec<(u32, Vec<TypeId>)>,
}

pub struct MachineSlot {
    pub def: DefId,
    pub machine: Option<Machine>,
}

pub struct HandlerEntry {
    pub def: DefId,
    pub machine: Option<MachineId>,
    pub capability: CapabilityId,
    pub name: String,
    pub span: Span,
    pub host: Option<HostCapability>,
    pub setup: Option<FunctionId>,
    pub environment: Option<TypeId>,
    pub operations: HashMap<usize, FunctionId>,
    pub cleanup: Option<FunctionId>,
}

pub enum Work {
    Declared {
        id: FunctionId,
        def: DefId,
        type_args: Vec<TypeId>,
        bits: Vec<bool>,
    },
    Test {
        id: FunctionId,
        def: DefId,
    },
    SuiteCase {
        id: FunctionId,
        def: DefId,
        case: usize,
    },
}

pub struct Lowering<'a> {
    pub input: &'a LowerInput<'a>,
    pub oracle: &'a Oracle,
    pub types: Vec<TypeDef>,
    pub origins: Vec<Option<(DefId, Vec<TypeId>)>>,
    named: HashMap<(DefId, Vec<TypeId>), TypeId>,
    structural: HashMap<String, TypeId>,
    pub functions: Vec<Option<Function>>,
    pub instances: HashMap<InstanceKey, FunctionId>,
    pub queue: VecDeque<Work>,
    pub capabilities: Vec<CapabilityEntry>,
    capability_ids: HashMap<CapRef, CapabilityId>,
    pub handlers: Vec<HandlerEntry>,
    handler_ids: HashMap<(DefId, CapabilityId), HandlerId>,
    pub constants: Vec<Constant>,
    constant_ids: HashMap<DefId, ConstantId>,
    pub undecided: Vec<UndecidedUse>,
    pub brands: Vec<(TypeId, TypeId)>,
    pub closures: HashMap<FunctionId, ClosureInfo>,
    pub reachable: HashSet<(DefId, Vec<TypeId>)>,
    pub handler_environment: HashMap<HandlerId, Vec<crate::handlers::EnvironmentField>>,
    pub machines: Vec<MachineSlot>,
    machine_ids: HashMap<DefId, MachineId>,
    pub pending_machines: VecDeque<MachineId>,
    pub suites: Vec<SuiteDef>,
    pub suite_ids: HashMap<DefId, SuiteId>,
}

impl<'a> Lowering<'a> {
    pub fn new(input: &'a LowerInput<'a>, oracle: &'a Oracle) -> Lowering<'a> {
        Lowering {
            input,
            oracle,
            types: Vec::new(),
            origins: Vec::new(),
            named: HashMap::new(),
            structural: HashMap::new(),
            functions: Vec::new(),
            instances: HashMap::new(),
            queue: VecDeque::new(),
            capabilities: Vec::new(),
            capability_ids: HashMap::new(),
            handlers: Vec::new(),
            handler_ids: HashMap::new(),
            constants: Vec::new(),
            constant_ids: HashMap::new(),
            undecided: Vec::new(),
            brands: Vec::new(),
            closures: HashMap::new(),
            reachable: HashSet::new(),
            handler_environment: HashMap::new(),
            machines: Vec::new(),
            machine_ids: HashMap::new(),
            pending_machines: VecDeque::new(),
            suites: Vec::new(),
            suite_ids: HashMap::new(),
        }
    }

    pub fn def(&self, id: DefId) -> &'a Def {
        self.input.resolved.def(id)
    }

    pub fn item(&self, def: DefId) -> &'a Item {
        let item = self.def(def).item;
        &self.input.program.files[item.file_index as usize].items[item.item_index as usize]
    }

    pub fn function_decl(&self, def: DefId) -> Lowered<&'a FunctionDecl> {
        match self.item(def) {
            Item::Function(decl) => Ok(decl),
            _ => internal(format!(
                "definition {} is not a function",
                self.def(def).name
            )),
        }
    }

    pub fn handler_decl(&self, def: DefId) -> Lowered<&'a HandlerDecl> {
        match self.item(def) {
            Item::Handler(decl) => Ok(decl),
            _ => internal(format!(
                "definition {} is not a handler",
                self.def(def).name
            )),
        }
    }

    pub fn call_site_text_argument(&self, def: DefId) -> Option<usize> {
        let ModuleKind::Standard(module) = self.input.graph.module(self.def(def).module).kind
        else {
            return None;
        };
        tero_library::call_site_text_argument(module, &self.qualified_name(def))
    }

    pub fn source_text(&self, span: Span) -> String {
        let file = self.input.sources.get(span.file);
        file.text[span.start as usize..span.end as usize].to_string()
    }

    pub fn qualified_name(&self, def: DefId) -> String {
        let def = self.def(def);
        match def.namespace {
            Some(namespace) => format!("{}.{}", self.def(namespace).name, def.name),
            None => def.name.clone(),
        }
    }

    fn push_type(
        &mut self,
        name: &str,
        kind: TypeKind,
        origin: Option<(DefId, Vec<TypeId>)>,
    ) -> TypeId {
        let id = TypeId(self.types.len() as u32);
        self.types.push(TypeDef {
            name: name.to_string(),
            kind,
        });
        self.origins.push(origin);
        id
    }

    pub fn structural_type(&mut self, key: String, name: &str, kind: TypeKind) -> TypeId {
        if let Some(id) = self.structural.get(&key) {
            return *id;
        }
        let id = self.push_type(name, kind, None);
        self.structural.insert(key, id);
        id
    }

    pub fn primitive(&mut self, kind: TypeKind, name: &str) -> TypeId {
        self.structural_type(format!("primitive {name}"), name, kind)
    }

    pub fn literal_type(&mut self, literal: &Literal) -> TypeId {
        match literal {
            Literal::Bool(_) => self.bool_type(),
            Literal::Int(_) => self.int_type(),
            Literal::Float(_) => self.primitive(TypeKind::Float, "Float"),
            Literal::Decimal(_) => self.primitive(TypeKind::Decimal, "Decimal"),
            Literal::String(_) => self.string_type(),
            Literal::Unit => self.unit_type(),
            Literal::Time(value) => {
                let (kind, name) = match value {
                    tero_base::TimeValue::Instant { .. } => {
                        (tero_core::TimeKind::Instant, "Instant")
                    }
                    tero_base::TimeValue::ZonedDateTime { .. } => {
                        (tero_core::TimeKind::ZonedDateTime, "ZonedDateTime")
                    }
                    tero_base::TimeValue::DateTime(..) => {
                        (tero_core::TimeKind::DateTime, "DateTime")
                    }
                    tero_base::TimeValue::Date(_) => (tero_core::TimeKind::Date, "Date"),
                    tero_base::TimeValue::Time(_) => (tero_core::TimeKind::Time, "Time"),
                    tero_base::TimeValue::YearMonth { .. } => {
                        (tero_core::TimeKind::YearMonth, "YearMonth")
                    }
                    tero_base::TimeValue::MonthDay { .. } => {
                        (tero_core::TimeKind::MonthDay, "MonthDay")
                    }
                    tero_base::TimeValue::Duration(_) => {
                        (tero_core::TimeKind::Duration, "Duration")
                    }
                    tero_base::TimeValue::TimeZone(_) => {
                        (tero_core::TimeKind::TimeZone, "TimeZone")
                    }
                };
                self.primitive(TypeKind::Time(kind), name)
            }
        }
    }

    pub fn literal_operand(&mut self, literal: Literal) -> Operand {
        self.literal_type(&literal);
        Operand::Literal(literal)
    }

    pub fn string_type(&mut self) -> TypeId {
        self.primitive(TypeKind::String, "String")
    }

    pub fn bool_type(&mut self) -> TypeId {
        self.primitive(TypeKind::Bool, "Bool")
    }

    pub fn int_type(&mut self) -> TypeId {
        self.primitive(TypeKind::Int, "Int")
    }

    pub fn unit_type(&mut self) -> TypeId {
        self.primitive(TypeKind::Unit, "Unit")
    }

    pub fn array_of(&mut self, item: TypeId) -> TypeId {
        self.structural_type(format!("array {}", item.0), "Array", TypeKind::Array(item))
    }

    pub fn function_type(&mut self, params: Vec<TypeId>, result: TypeId) -> TypeId {
        let key = format!("function {params:?} {}", result.0);
        self.structural_type(key, "Function", TypeKind::Function { params, result })
    }

    pub fn template_match_type(&mut self) -> TypeId {
        if let Some(id) = self.structural.get("template match") {
            return *id;
        }
        let string = self.string_type();
        let captures = self.array_of(string);
        let id = self.push_type(
            "Option",
            TypeKind::Sum {
                variants: vec![
                    VariantDef {
                        name: "Some".into(),
                        fields: vec![FieldDef {
                            name: "value".into(),
                            ty: captures,
                        }],
                    },
                    VariantDef {
                        name: "None".into(),
                        fields: vec![],
                    },
                ],
            },
            None,
        );
        self.structural.insert("template match".into(), id);
        id
    }

    pub fn ty(&mut self, ty: TyId, subst: &Subst) -> Lowered<TypeId> {
        let typed = self.input.typed;
        match typed.types.get(ty).clone() {
            Ty::Named { def, args } => {
                let mut lowered = Vec::with_capacity(args.len());
                for arg in args {
                    lowered.push(self.ty(arg, subst)?);
                }
                self.named_type(def, lowered)
            }
            Ty::Function { params, result } => {
                let mut lowered = Vec::with_capacity(params.len());
                for param in params {
                    lowered.push(self.ty(param, subst)?);
                }
                let result = self.ty(result, subst)?;
                Ok(self.function_type(lowered, result))
            }
            Ty::Param { owner, index } => match subst.get(owner, index) {
                Some(found) => Ok(found),
                None => internal(format!(
                    "type parameter {index} of {} has no argument",
                    self.def(owner).name
                )),
            },
            Ty::Union(members) => {
                let mut lowered = Vec::with_capacity(members.len());
                for member in members {
                    lowered.push(self.ty(member, subst)?);
                }
                Ok(self.union_type(lowered))
            }
            Ty::FinalSnapshot { machine } => self.snapshot_type(machine),
            Ty::Error => internal("a type with an error reached lowering"),
        }
    }

    pub fn machine_id(&mut self, def: DefId) -> MachineId {
        if let Some(id) = self.machine_ids.get(&def) {
            return *id;
        }
        let id = MachineId(self.machines.len() as u32);
        self.machines.push(MachineSlot { def, machine: None });
        self.machine_ids.insert(def, id);
        self.pending_machines.push_back(id);
        id
    }

    fn machine_of_state_type(&mut self, state: Option<TypeId>) -> Lowered<MachineId> {
        let Some((def, _)) = state.and_then(|state| self.origins[state.0 as usize].clone()) else {
            return internal("an address of a type that is not a machine");
        };
        Ok(self.machine_id(def))
    }

    pub fn snapshot_type(&mut self, machine: DefId) -> Lowered<TypeId> {
        let Some(info) = self.input.typed.machines.get(&machine) else {
            return internal("a snapshot of a type that is not a machine");
        };
        let context = info.context;
        let state = self.named_type(machine, Vec::new())?;
        let context = self.ty(context, &Subst::default())?;
        let key = format!("snapshot {}", machine.0);
        Ok(self.structural_type(
            key,
            "Snapshot",
            TypeKind::Record {
                fields: vec![
                    FieldDef {
                        name: "state".into(),
                        ty: state,
                    },
                    FieldDef {
                        name: "context".into(),
                        ty: context,
                    },
                ],
            },
        ))
    }

    pub fn machine_handler(&mut self, def: DefId, capability: CapabilityId) -> HandlerId {
        if let Some(id) = self.handler_ids.get(&(def, capability)) {
            return *id;
        }
        let machine = self.machine_id(def);
        let id = HandlerId(self.handlers.len() as u32);
        let definition = self.def(def);
        self.handlers.push(HandlerEntry {
            def,
            capability,
            name: format!("{}.run", definition.name),
            span: definition.span,
            host: None,
            machine: Some(machine),
            setup: None,
            environment: None,
            operations: HashMap::new(),
            cleanup: None,
        });
        self.handler_ids.insert((def, capability), id);
        id
    }

    pub fn union_type(&mut self, members: Vec<TypeId>) -> TypeId {
        let key = format!("union {members:?}");
        self.structural_type(key, "Union", TypeKind::Union { members })
    }

    pub fn named_type(&mut self, def: DefId, args: Vec<TypeId>) -> Lowered<TypeId> {
        if let Some(found) = self.named.get(&(def, args.clone())) {
            return Ok(*found);
        }
        let definition = self.def(def);
        let name = definition.name.clone();
        if let Some(Intrinsic::Type(intrinsic)) = definition.intrinsic {
            let kind = match intrinsic {
                IntrinsicType::NonZero => {
                    let inner = args.first().copied();
                    return match inner {
                        Some(inner) => {
                            self.named.insert((def, args), inner);
                            Ok(inner)
                        }
                        None => internal("NonZero without an argument"),
                    };
                }
                IntrinsicType::Bool => TypeKind::Bool,
                IntrinsicType::Int => TypeKind::Int,
                IntrinsicType::Float => TypeKind::Float,
                IntrinsicType::Decimal => TypeKind::Decimal,
                IntrinsicType::String => TypeKind::String,
                IntrinsicType::Unit => TypeKind::Unit,
                IntrinsicType::Never => TypeKind::Never,
                IntrinsicType::Array => TypeKind::Array(args[0]),
                IntrinsicType::Map => TypeKind::Map(args[0], args[1]),
                IntrinsicType::Set => TypeKind::Set(args[0]),
                IntrinsicType::Instant => TypeKind::Time(TimeKind::Instant),
                IntrinsicType::ZonedDateTime => TypeKind::Time(TimeKind::ZonedDateTime),
                IntrinsicType::DateTime => TypeKind::Time(TimeKind::DateTime),
                IntrinsicType::Date => TypeKind::Time(TimeKind::Date),
                IntrinsicType::Time => TypeKind::Time(TimeKind::Time),
                IntrinsicType::YearMonth => TypeKind::Time(TimeKind::YearMonth),
                IntrinsicType::MonthDay => TypeKind::Time(TimeKind::MonthDay),
                IntrinsicType::Duration => TypeKind::Time(TimeKind::Duration),
                IntrinsicType::TimeZone => TypeKind::Time(TimeKind::TimeZone),
                IntrinsicType::Machine => {
                    return unsupported("machine types", Some(definition.span));
                }
                IntrinsicType::Address => {
                    let machine = self.machine_of_state_type(args.first().copied())?;
                    let id = self.structural_type(
                        format!("address {}", machine.0),
                        "Address",
                        TypeKind::Address(machine),
                    );
                    self.named.insert((def, args), id);
                    return Ok(id);
                }
                IntrinsicType::Snapshot | IntrinsicType::FinalSnapshot => {
                    let Some((machine, _)) = args
                        .first()
                        .and_then(|state| self.origins[state.0 as usize].clone())
                    else {
                        return internal("a snapshot of a type that is not a machine");
                    };
                    let id = self.snapshot_type(machine)?;
                    self.named.insert((def, args), id);
                    return Ok(id);
                }
                IntrinsicType::Bytes
                | IntrinsicType::Connection
                | IntrinsicType::Listener
                | IntrinsicType::ReadFile
                | IntrinsicType::WriteFile => {
                    return unsupported("host handle types", Some(definition.span));
                }
            };
            let id = match &kind {
                TypeKind::Array(item) => self.array_of(*item),
                TypeKind::Map(key, value) => {
                    self.structural_type(format!("map {} {}", key.0, value.0), "Map", kind.clone())
                }
                TypeKind::Set(item) => {
                    self.structural_type(format!("set {}", item.0), "Set", kind.clone())
                }
                _ => self.primitive(kind.clone(), &name),
            };
            self.named.insert((def, args), id);
            return Ok(id);
        }
        let Some(info) = self.input.typed.type_defs.get(&def).cloned() else {
            return internal(format!("type {name} has no definition"));
        };
        let subst = Subst::of(def, args.clone());
        match info.kind {
            TypeDefKind::Brand(inner) => {
                let inner = self.ty(inner, &subst)?;
                let kind = self.types[inner.0 as usize].kind.clone();
                let id = self.push_type(&name, kind, None);
                self.brands.push((id, inner));
                self.named.insert((def, args), id);
                Ok(id)
            }
            TypeDefKind::Intrinsic => {
                internal(format!("type {name} is intrinsic without a table entry"))
            }
            TypeDefKind::Record(fields) => {
                let id = self.push_type(
                    &name,
                    TypeKind::Record { fields: vec![] },
                    Some((def, args.clone())),
                );
                self.named.insert((def, args), id);
                let mut lowered = Vec::new();
                for field in fields {
                    lowered.push(FieldDef {
                        name: field.name.clone(),
                        ty: self.ty(field.ty, &subst)?,
                    });
                }
                self.types[id.0 as usize].kind = TypeKind::Record { fields: lowered };
                Ok(id)
            }
            TypeDefKind::Sum(variants) => {
                let id = self.push_type(
                    &name,
                    TypeKind::Sum { variants: vec![] },
                    Some((def, args.clone())),
                );
                self.named.insert((def, args), id);
                let mut lowered = Vec::new();
                for variant in variants {
                    let mut fields = Vec::new();
                    for field in variant.fields.iter().flatten() {
                        fields.push(FieldDef {
                            name: field.name.clone(),
                            ty: self.ty(field.ty, &subst)?,
                        });
                    }
                    lowered.push(VariantDef {
                        name: variant.name.clone(),
                        fields,
                    });
                }
                self.types[id.0 as usize].kind = TypeKind::Sum { variants: lowered };
                Ok(id)
            }
        }
    }

    pub fn failures_in_order(&mut self, failures: &[TyId], subst: &Subst) -> Lowered<Vec<TypeId>> {
        let mut lowered = Vec::new();
        for failure in failures {
            lowered.push(self.ty(*failure, subst)?);
        }
        self.sort_failures(&mut lowered);
        lowered.dedup();
        Ok(lowered)
    }

    pub fn sort_failures(&self, failures: &mut [TypeId]) {
        failures.sort_by_key(|ty| {
            self.origins[ty.0 as usize]
                .clone()
                .unwrap_or((DefId(u32::MAX), vec![*ty]))
        });
    }

    pub fn signature_key(&self, ty: TypeId) -> String {
        match &self.types[ty.0 as usize].kind {
            TypeKind::Function { params, result } => {
                let params: Vec<String> = params.iter().map(|p| self.signature_key(*p)).collect();
                format!("({}) => {}", params.join(","), self.signature_key(*result))
            }
            TypeKind::Array(item) => format!("Array<{}>", self.signature_key(*item)),
            TypeKind::Set(item) => format!("Set<{}>", self.signature_key(*item)),
            TypeKind::Map(key, value) => {
                format!(
                    "Map<{},{}>",
                    self.signature_key(*key),
                    self.signature_key(*value)
                )
            }
            TypeKind::Union { members } => {
                let members: Vec<String> = members.iter().map(|m| self.signature_key(*m)).collect();
                members.join("|")
            }
            _ => match &self.origins[ty.0 as usize] {
                Some((def, args)) => {
                    let args: Vec<String> = args.iter().map(|a| self.signature_key(*a)).collect();
                    format!(
                        "{}#{}<{}>",
                        self.types[ty.0 as usize].name,
                        def.0,
                        args.join(",")
                    )
                }
                None => self.types[ty.0 as usize].name.clone(),
            },
        }
    }

    pub fn type_label(&self, ty: TypeId) -> String {
        match &self.types[ty.0 as usize].kind {
            TypeKind::Array(item) => format!("Array<{}>", self.type_label(*item)),
            TypeKind::Set(item) => format!("Set<{}>", self.type_label(*item)),
            TypeKind::Map(key, value) => {
                format!(
                    "Map<{}, {}>",
                    self.type_label(*key),
                    self.type_label(*value)
                )
            }
            TypeKind::Function { params, result } => {
                let params: Vec<String> = params.iter().map(|p| self.type_label(*p)).collect();
                format!("({}) => {}", params.join(", "), self.type_label(*result))
            }
            TypeKind::Union { members } => {
                let members: Vec<String> = members.iter().map(|m| self.type_label(*m)).collect();
                members.join(" | ")
            }
            _ => match &self.origins[ty.0 as usize] {
                Some((_, args)) if !args.is_empty() => {
                    let args: Vec<String> = args.iter().map(|a| self.type_label(*a)).collect();
                    format!("{}<{}>", self.types[ty.0 as usize].name, args.join(", "))
                }
                _ => self.types[ty.0 as usize].name.clone(),
            },
        }
    }

    pub fn handler_need_set(&self, def: DefId) -> Lowered<BTreeSet<CapRef>> {
        match self.input.typed.signatures.get(&def) {
            Some(signature) => Ok(signature.needs.clone()),
            None => internal(format!("handler {} has no signature", self.def(def).name)),
        }
    }

    pub fn host_of(&self, effect: DefId) -> Option<HostCapability> {
        let def = self.def(effect);
        let path = &self.input.sources.get(def.file).path;
        if path.starts_with("@tero/host/") {
            return match def.name.as_str() {
                "Console" => Some(HostCapability::Console),
                "Clock" => Some(HostCapability::Clock),
                "Args" => Some(HostCapability::Args),
                "Env" => Some(HostCapability::Env),
                "Fs" => Some(HostCapability::Fs),
                "Http" => Some(HostCapability::Http),
                "Net" => Some(HostCapability::Net),
                "Random" => Some(HostCapability::Random),
                _ => None,
            };
        }
        if path.starts_with("#prelude/") && def.name == "Tasks" {
            return Some(HostCapability::Tasks);
        }
        None
    }

    pub fn capability(&mut self, cap: CapRef) -> CapabilityId {
        if let Some(id) = self.capability_ids.get(&cap) {
            return *id;
        }
        let id = CapabilityId(self.capabilities.len() as u32);
        let effect = self.def(cap.capability);
        let tag = cap.tag.map(|tag| self.def(tag).name.clone());
        let host = self.host_of(cap.capability);
        self.capabilities.push(CapabilityEntry {
            capability: Capability {
                name: effect.name.clone(),
                tag,
                host,
                operations: Vec::new(),
            },
            keys: Vec::new(),
        });
        self.capability_ids.insert(cap, id);
        id
    }

    pub fn capability_set(&mut self, caps: &BTreeSet<CapRef>) -> Vec<CapabilityId> {
        caps.iter().map(|cap| self.capability(*cap)).collect()
    }

    pub fn operation_slot(
        &mut self,
        capability: CapabilityId,
        operation: DefId,
        type_args: Vec<TypeId>,
        implicit: Vec<CapabilityId>,
        subst_signature: impl FnOnce(&mut Self) -> Lowered<(Vec<TypeId>, TypeId, Vec<TypeId>)>,
    ) -> Lowered<u32> {
        let DefKind::Operation { index, .. } = self.def(operation).kind else {
            return internal("an operation call that is not an operation");
        };
        let key = (index, type_args.clone());
        if let Some(position) = self.capabilities[capability.0 as usize]
            .keys
            .iter()
            .position(|existing| *existing == key)
        {
            return Ok(position as u32);
        }
        let (params, result, fails) = subst_signature(self)?;
        let name = self.def(operation).name.clone();
        let entry = &mut self.capabilities[capability.0 as usize];
        entry.keys.push(key);
        entry.capability.operations.push(OperationSig {
            name,
            declaration_index: index,
            type_args,
            implicit_evidence: implicit,
            params,
            result,
            fails,
        });
        Ok((entry.keys.len() - 1) as u32)
    }

    pub fn constant(&mut self, def: DefId) -> Lowered<ConstantId> {
        if let Some(id) = self.constant_ids.get(&def) {
            return Ok(*id);
        }
        let typed = self.input.typed;
        let Some(value) = typed.constants.get(&def) else {
            return internal(format!("constant {} has no value", self.def(def).name));
        };
        let Some(ty) = typed.constant_types.get(&def).copied() else {
            return internal(format!("constant {} has no type", self.def(def).name));
        };
        let ty = self.ty(ty, &Subst::default())?;
        let id = ConstantId(self.constants.len() as u32);
        self.constants.push(Constant {
            name: self.def(def).name.clone(),
            ty,
            value: value.clone(),
        });
        self.constant_ids.insert(def, id);
        Ok(id)
    }

    pub fn handler(&mut self, def: DefId, capability: CapabilityId) -> Lowered<HandlerId> {
        if let Some(id) = self.handler_ids.get(&(def, capability)) {
            return Ok(*id);
        }
        let id = HandlerId(self.handlers.len() as u32);
        let definition = self.def(def);
        let host = match definition.intrinsic {
            Some(Intrinsic::NativeHandler(host)) => Some(host),
            _ => None,
        };
        self.handlers.push(HandlerEntry {
            def,
            capability,
            name: definition.name.clone(),
            span: definition.span,
            host,
            machine: None,
            setup: None,
            environment: None,
            operations: HashMap::new(),
            cleanup: None,
        });
        self.handler_ids.insert((def, capability), id);
        if host.is_none() {
            crate::handlers::lower_handler_setup(self, id)?;
        }
        Ok(id)
    }

    pub fn forward_failure(&mut self, ty: TypeId, span: Span) -> tero_core::FailAction {
        use tero_core::{
            Block, BlockEnd, Expr, FailAction, FailExit, FunctionKind, LocalDecl, LocalId, Operand,
            Ownership, ScopeKind,
        };

        let instance = InstanceKey {
            source: "$forward_failure".into(),
            definition: None,
            type_args: vec![ty],
            callback_suspends: Vec::new(),
        };
        let mapper = if let Some(id) = self.instances.get(&instance) {
            *id
        } else {
            let local = LocalId(0);
            let id = self.reserve_function(Some(Function {
                name: format!("forward_failure<{}>", self.type_label(ty)),
                instance: instance.clone(),
                kind: FunctionKind::FunctionValue,
                span,
                params: vec![local],
                captures: Vec::new(),
                evidence: Vec::new(),
                result: ty,
                fails: Vec::new(),
                suspends: false,
                tail_group: None,
                locals: vec![LocalDecl {
                    name: "failure".into(),
                    ty,
                    ownership: Ownership::Borrowed,
                    span,
                }],
                body: Block {
                    scope: ScopeKind::Source,
                    statements: Vec::new(),
                    end: BlockEnd::Yield(Box::new(Expr::Operand(Operand::Local {
                        local,
                        last_use: true,
                    }))),
                    span,
                },
            }));
            self.instances.insert(instance, id);
            id
        };
        FailAction::Map {
            mapper,
            captures: Vec::new(),
            evidence: Vec::new(),
            mapped: ty,
            exit: FailExit::Function,
            suspends: false,
        }
    }

    pub fn reserve_function(&mut self, function: Option<Function>) -> FunctionId {
        let id = FunctionId(self.functions.len() as u32);
        self.functions.push(function);
        id
    }
}

pub struct GroupLines<'a> {
    pub params: Vec<&'a Binder>,
    pub lines: Vec<&'a WithClause>,
}

impl<'a> Lowering<'a> {
    pub fn group_lines(&self, def: DefId) -> Lowered<GroupLines<'a>> {
        match self.item(def) {
            Item::HandlerGroup(group) => Ok(GroupLines {
                params: group.params.iter().map(|param| &param.binder).collect(),
                lines: group.installs.iter().collect(),
            }),
            _ => internal("a handler group is not a handler group"),
        }
    }
}

impl Lowering<'_> {
    pub fn load_reachable(&mut self) -> Lowered<()> {
        for instance in &self.input.typed.reachable {
            let mut args = Vec::new();
            for arg in &instance.type_args {
                args.push(self.ty(*arg, &Subst::default())?);
            }
            self.reachable.insert((instance.def, args));
        }
        Ok(())
    }
}
