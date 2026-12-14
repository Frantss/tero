use std::collections::HashMap;

use tero_ast::{NodeId, Program};
use tero_base::{Diagnostic, Diagnostics, FileId, Pass, SourceMap, Span};
use tero_library::Intrinsic;
use tero_project::{ModuleId, ProjectGraph};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DefId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemRef {
    pub file_index: u32,
    pub item_index: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DefKind {
    Type,
    Variant { parent: DefId, index: u32 },
    Function,
    Constant,
    Effect,
    Operation { effect: DefId, index: u32 },
    Handler,
    HandlerGroup,
    Machine,
    State { machine: DefId, index: u32 },
    Test,
    Suite,
}

#[derive(Clone, Debug)]
pub struct Def {
    pub id: DefId,
    pub kind: DefKind,
    pub name: String,
    pub namespace: Option<DefId>,
    pub module: ModuleId,
    pub file: FileId,
    pub item: ItemRef,
    pub span: Span,
    pub intrinsic: Option<Intrinsic>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LocalKind {
    Parameter,
    Let,
    PatternBinding,
    FunctionValueParameter,
    OperationParameter,
    HandlerSetup,
    StateField,
}

#[derive(Clone, Debug)]
pub struct LocalInfo {
    pub id: LocalId,
    pub name: String,
    pub kind: LocalKind,
    pub owner: DefId,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Res {
    Def(DefId),
    Local(LocalId),
    TypeParam { owner: DefId, index: u32 },
    Field { owner: DefId, index: u32 },
    MachineOp(MachineOp),
    Context,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MachineOp {
    Start,
    Send,
    Wait,
    Snapshot,
    Done,
    Run,
}

#[derive(Clone, Debug, Default)]
pub struct Resolved {
    pub defs: Vec<Def>,
    pub locals: Vec<LocalInfo>,
    pub names: HashMap<NodeId, Res>,
    pub members: HashMap<(DefId, String), DefId>,
    pub binders: HashMap<NodeId, LocalId>,
    pub main: Option<DefId>,
}

impl Resolved {
    pub fn def(&self, id: DefId) -> &Def {
        &self.defs[id.0 as usize]
    }

    pub fn local(&self, id: LocalId) -> &LocalInfo {
        &self.locals[id.0 as usize]
    }

    pub fn res(&self, node: NodeId) -> Option<Res> {
        self.names.get(&node).copied()
    }

    pub fn member(&self, namespace: DefId, name: &str) -> Option<DefId> {
        self.members.get(&(namespace, name.to_string())).copied()
    }

    pub fn find_in_module(&self, module: ModuleId, name: &str) -> Option<DefId> {
        self.defs
            .iter()
            .find(|def| def.module == module && def.namespace.is_none() && def.name == name)
            .map(|def| def.id)
    }
}

pub fn resolve(
    sources: &SourceMap,
    program: &Program,
    graph: &ProjectGraph,
    diagnostics: &mut Diagnostics,
) -> Resolved {
    let _ = (program, graph);
    diagnostics.push(Diagnostic::not_implemented(
        Pass::Resolve,
        Span::start_of(sources.project_file().id),
    ));
    Resolved::default()
}
