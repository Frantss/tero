use std::collections::{HashMap, HashSet};

use crate::check::types::{
    EffectInstance, EffectSet, FunctionType, Type, TypeArgument, TypeNames, TypeParameterId,
    TypeParameterInfo,
};
use crate::resolve::{BuiltinType, DefinitionId, ResolvedProgram};
use crate::span::Span;
use crate::syntax::ast::NodeId;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Environment {
    pub type_parameters: Vec<TypeParameterInfo>,
    pub types: HashMap<DefinitionId, TypeInfo>,
    pub variants: HashMap<DefinitionId, VariantInfo>,
    pub aliases: HashMap<DefinitionId, AliasInfo>,
    pub effects: HashMap<DefinitionId, EffectInfo>,
    pub functions: HashMap<DefinitionId, FunctionSignature>,
    pub handlers: HashMap<DefinitionId, HandlerSignature>,
    pub handler_groups: HashMap<DefinitionId, HandlerGroupSignature>,
    pub machines: HashMap<DefinitionId, MachineSignature>,
    pub to_string: HashMap<DefinitionId, DefinitionId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeInfo {
    pub type_parameters: Vec<TypeParameterId>,
    pub kind: TypeKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeKind {
    Builtin(BuiltinType),
    Record(Vec<(String, Type)>),
    Sum(Vec<DefinitionId>),
    Brand(Type),
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariantInfo {
    pub parent: DefinitionId,
    pub index: u32,
    pub payload: VariantPayloadType,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VariantPayloadType {
    None,
    Positional(Type),
    Fields(Vec<(String, Type)>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum AliasInfo {
    Effects(EffectSet),
    Function(FunctionType),
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectInfo {
    pub type_parameters: Vec<TypeParameterId>,
    pub operations: Vec<OperationSignature>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OperationSignature {
    pub name: String,
    pub type_parameters: Vec<TypeParameterId>,
    pub parameters: Vec<Type>,
    pub effects: EffectSet,
    pub result: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionSignature {
    pub type_parameters: Vec<TypeParameterId>,
    pub parameters: Vec<Type>,
    pub effects: EffectSet,
    pub result: Type,
    pub native: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandlerSignature {
    pub type_parameters: Vec<TypeParameterId>,
    pub parameters: Vec<Type>,
    pub effects: EffectSet,
    pub provides: EffectInstance,
    pub native: bool,
    pub aborts: bool,
    pub has_finally: bool,
    pub abort_type: Option<AbortType>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AbortType {
    pub free: Vec<TypeParameterId>,
    pub value: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandlerGroupSignature {
    pub parameters: Vec<Type>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MachineSignature {
    pub type_parameters: Vec<TypeParameterId>,
    pub parameters: Vec<Type>,
    pub effects: EffectSet,
    pub provides: EffectInstance,
    pub state: Type,
    pub event: Type,
    pub uses_then: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reference {
    Local(NodeId),
    Definition(DefinitionId),
    Operation {
        effect: DefinitionId,
        operation: u32,
    },
    TaskJoin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationUse {
    pub instance: EffectInstance,
    pub operation: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provide {
    pub handler: DefinitionId,
    pub instance: Option<EffectInstance>,
    pub available: Option<Vec<EffectInstance>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BodyResults {
    pub types: HashMap<NodeId, Type>,
    pub references: HashMap<NodeId, Reference>,
    pub instantiations: HashMap<NodeId, Vec<TypeArgument>>,
    pub operations: HashMap<NodeId, OperationUse>,
    pub lambda_effects: HashMap<NodeId, EffectSet>,
    pub provides: HashMap<NodeId, Provide>,
    pub provider_uses: HashMap<NodeId, Vec<Span>>,
    pub key_relevant: HashSet<TypeParameterId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CheckedProgram {
    pub program: ResolvedProgram,
    pub environment: Environment,
    pub types: HashMap<NodeId, Type>,
    pub references: HashMap<NodeId, Reference>,
    pub instantiations: HashMap<NodeId, Vec<TypeArgument>>,
    pub operations: HashMap<NodeId, OperationUse>,
    pub lambda_effects: HashMap<NodeId, EffectSet>,
    pub provides: HashMap<NodeId, Provide>,
    pub key_relevant: HashSet<TypeParameterId>,
}

impl Environment {
    pub fn names<'a>(&'a self, program: &'a ResolvedProgram) -> TypeNames<'a> {
        TypeNames {
            program,
            type_parameters: &self.type_parameters,
        }
    }
}

impl CheckedProgram {
    pub fn names(&self) -> TypeNames<'_> {
        self.environment.names(&self.program)
    }
}
