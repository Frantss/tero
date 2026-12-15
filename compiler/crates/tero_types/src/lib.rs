mod plan;

use std::collections::{BTreeSet, HashMap, HashSet};

use tero_ast::NodeId;
use tero_base::{Span, Value};
use tero_resolve::{DefId, LocalId, MachineOp};
use tero_rules::RuleId;

pub use plan::{
    Binding, Constructor, Decision, DecisionPlan, Place, Projection, TemplatePiece, Test,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TyId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Named { def: DefId, args: Vec<TyId> },
    Function { params: Vec<TyId>, result: TyId },
    Param { owner: DefId, index: u32 },
    Union(Vec<TyId>),
    FinalSnapshot { machine: DefId },
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnionError {
    Duplicate(TyId),
    NotASumType(TyId),
}

#[derive(Clone, Debug, Default)]
pub struct TypeTable {
    types: Vec<Ty>,
    index: HashMap<Ty, TyId>,
}

impl TypeTable {
    pub fn intern(&mut self, ty: Ty) -> TyId {
        if let Ty::Union(members) = &ty {
            assert!(
                members
                    .windows(2)
                    .all(|pair| self.union_key(pair[0]) < self.union_key(pair[1])),
                "unions are made with TypeTable::union"
            );
        }
        if let Some(id) = self.index.get(&ty) {
            return *id;
        }
        let id = TyId(self.types.len() as u32);
        self.types.push(ty.clone());
        self.index.insert(ty, id);
        id
    }

    pub fn union(&mut self, members: &[TyId]) -> Result<TyId, UnionError> {
        let mut sorted = Vec::with_capacity(members.len());
        for member in members {
            if !matches!(self.get(*member), Ty::Named { .. }) {
                return Err(UnionError::NotASumType(*member));
            }
            if sorted.contains(member) {
                return Err(UnionError::Duplicate(*member));
            }
            sorted.push(*member);
        }
        if sorted.len() == 1 {
            return Ok(sorted[0]);
        }
        sorted.sort_by_key(|member| self.union_key(*member));
        Ok(self.intern(Ty::Union(sorted)))
    }

    pub fn union_key(&self, member: TyId) -> (DefId, Vec<TyId>) {
        match self.get(member) {
            Ty::Named { def, args } => (*def, args.clone()),
            _ => (DefId(u32::MAX), vec![member]),
        }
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
    pub instant: DefId,
    pub zoned_date_time: DefId,
    pub date_time: DefId,
    pub date: DefId,
    pub time: DefId,
    pub year_month: DefId,
    pub month_day: DefId,
    pub duration: DefId,
    pub time_zone: DefId,
    pub machine: DefId,
    pub address: DefId,
    pub snapshot: DefId,
    pub final_snapshot: DefId,
    pub tasks: DefId,
    pub timed_out: DefId,
    pub machine_ended: DefId,
    pub temporal_failure: DefId,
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
pub struct StateInfo {
    pub def: DefId,
    pub name: String,
    pub is_start: bool,
    pub is_final: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineInfo {
    pub parameters: Vec<TyId>,
    pub context: TyId,
    pub event: TyId,
    pub rejection: TyId,
    pub states: Vec<StateInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeDefInfo {
    pub params: u32,
    pub opaque: bool,
    pub kind: TypeDefKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FieldRef {
    pub owner: DefId,
    pub index: u32,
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
    pub implicit_needs: Vec<CapRef>,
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
    pub error: TyId,
    pub result: TyId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatchError {
    NothingToCatch,
    NotFailedWith(Vec<TyId>),
    Union(UnionError),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BodyFacts {
    pub uses: BTreeSet<CapRef>,
    pub fails: BTreeSet<TyId>,
    pub cases: Vec<BTreeSet<TyId>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ObligationKind {
    NoFunctionInside,
    NoAddressInside,
    SumType,
    NoForeignOpaque,
    Generatable,
    NonZeroArgument,
    BuiltinOrdering,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Obligation {
    pub kind: ObligationKind,
    pub ty: TyId,
    pub rule: RuleId,
    pub owner: DefId,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamObligation {
    pub kind: ObligationKind,
    pub param: u32,
    pub rule: RuleId,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Instance {
    pub def: DefId,
    pub type_args: Vec<TyId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub instance: Instance,
    pub caller: DefId,
    pub site: NodeId,
    pub span: Span,
}

#[derive(Clone, Debug, Default)]
pub struct TypedProgram {
    pub types: TypeTable,
    pub builtins: Option<Builtins>,
    pub type_defs: HashMap<DefId, TypeDefInfo>,
    pub machines: HashMap<DefId, MachineInfo>,
    pub machine_outcomes: HashSet<NodeId>,
    pub signatures: HashMap<DefId, FnSig>,
    pub constant_types: HashMap<DefId, TyId>,
    pub expr_types: HashMap<NodeId, TyId>,
    pub pattern_types: HashMap<NodeId, TyId>,
    pub local_types: HashMap<LocalId, TyId>,
    pub fields: HashMap<NodeId, FieldRef>,
    pub calls: HashMap<NodeId, CallInfo>,
    pub withs: HashMap<NodeId, WithInfo>,
    pub catches: HashMap<NodeId, CatchInfo>,
    pub operation_impls: HashMap<NodeId, DefId>,
    pub matches: HashMap<NodeId, DecisionPlan>,
    pub bodies: HashMap<DefId, BodyFacts>,
    pub function_values: HashMap<NodeId, BodyFacts>,
    pub constants: HashMap<DefId, Value>,
    pub obligations: Vec<Obligation>,
    pub param_obligations: HashMap<DefId, Vec<ParamObligation>>,
    pub uses: Vec<Use>,
    pub reachable: Vec<Instance>,
}
