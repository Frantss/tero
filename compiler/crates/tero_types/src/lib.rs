use std::collections::{BTreeSet, HashMap};

use tero_ast::NodeId;
use tero_base::Value;
use tero_resolve::{DefId, LocalId, MachineOp};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TyId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VarId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Named { def: DefId, args: Vec<TyId> },
    Function { params: Vec<TyId>, result: TyId },
    Param { owner: DefId, index: u32 },
    Var(VarId),
    Union(Vec<TyId>),
    Error,
}

#[derive(Clone, Debug, Default)]
pub struct TypeTable {
    types: Vec<Ty>,
    index: HashMap<Ty, TyId>,
}

impl TypeTable {
    pub fn intern(&mut self, ty: Ty) -> TyId {
        if let Some(id) = self.index.get(&ty) {
            return *id;
        }
        let id = TyId(self.types.len() as u32);
        self.types.push(ty.clone());
        self.index.insert(ty, id);
        id
    }

    pub fn get(&self, id: TyId) -> &Ty {
        &self.types[id.0 as usize]
    }

    pub fn len(&self) -> usize {
        self.types.len()
    }

    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Builtins {
    pub bool: DefId,
    pub int: DefId,
    pub float: DefId,
    pub decimal: DefId,
    pub string: DefId,
    pub unit: DefId,
    pub never: DefId,
    pub array: DefId,
    pub map: DefId,
    pub set: DefId,
    pub non_zero: DefId,
    pub option: DefId,
    pub result: DefId,
    pub ordering: DefId,
    pub exit_code: DefId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CapRef {
    pub capability: DefId,
    pub tag: Option<DefId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnSig {
    pub type_params: u32,
    pub params: Vec<TyId>,
    pub result: TyId,
    pub needs: BTreeSet<CapRef>,
    pub fails: Vec<TyId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldInfo {
    pub name: String,
    pub ty: TyId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariantInfo {
    pub def: DefId,
    pub name: String,
    pub fields: Option<Vec<FieldInfo>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeDefKind {
    Record(Vec<FieldInfo>),
    Sum(Vec<VariantInfo>),
    Brand(TyId),
    Intrinsic,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeDefInfo {
    pub params: u32,
    pub opaque: bool,
    pub kind: TypeDefKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CallTarget {
    Function(DefId),
    Operation {
        operation: DefId,
        capability: CapRef,
    },
    Value(LocalId),
    Machine {
        machine: DefId,
        op: MachineOp,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallInfo {
    pub target: CallTarget,
    pub type_args: Vec<TyId>,
    pub fails: Vec<TyId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WithSource {
    Handler(DefId),
    HandlerGroup(DefId),
    MachineRun(DefId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WithInfo {
    pub source: WithSource,
    pub provides: Vec<CapRef>,
    pub setup_fails: Vec<TyId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatchInfo {
    pub handled: Vec<TyId>,
    pub rest: Vec<TyId>,
    pub result: TyId,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BodyFacts {
    pub uses: BTreeSet<CapRef>,
    pub fails: BTreeSet<TyId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Instance {
    pub def: DefId,
    pub type_args: Vec<TyId>,
}

#[derive(Clone, Debug, Default)]
pub struct TypedProgram {
    pub types: TypeTable,
    pub builtins: Option<Builtins>,
    pub type_defs: HashMap<DefId, TypeDefInfo>,
    pub signatures: HashMap<DefId, FnSig>,
    pub expr_types: HashMap<NodeId, TyId>,
    pub pattern_types: HashMap<NodeId, TyId>,
    pub local_types: HashMap<LocalId, TyId>,
    pub calls: HashMap<NodeId, CallInfo>,
    pub withs: HashMap<NodeId, WithInfo>,
    pub catches: HashMap<NodeId, CatchInfo>,
    pub bodies: HashMap<DefId, BodyFacts>,
    pub function_values: HashMap<NodeId, BodyFacts>,
    pub constants: HashMap<DefId, Value>,
    pub instances: Vec<Instance>,
}
