use std::collections::HashMap;

use tero_base::Span;
use tero_core::{
    Block, BlockEnd, Expr, LocalDecl, LocalId, Ownership, RegionId, ScopeKind, Stmt, TypeDef,
    TypeId,
};
use tero_types::TyId;

#[derive(Debug, Default)]
pub struct TypeMap {
    pub types: Vec<TypeDef>,
    pub by_front_type: HashMap<TyId, TypeId>,
}

impl TypeMap {
    pub fn get(&self, ty: TyId) -> Option<TypeId> {
        self.by_front_type.get(&ty).copied()
    }

    pub fn add(&mut self, ty: TyId, definition: TypeDef) -> TypeId {
        let id = TypeId(self.types.len() as u32);
        self.types.push(definition);
        self.by_front_type.insert(ty, id);
        id
    }
}

#[derive(Debug, Default)]
pub struct FunctionBuilder {
    pub locals: Vec<LocalDecl>,
    next_region: u32,
}

impl FunctionBuilder {
    pub fn local(&mut self, name: &str, ty: TypeId, ownership: Ownership, span: Span) -> LocalId {
        let id = LocalId(self.locals.len() as u32);
        self.locals.push(LocalDecl {
            name: name.to_string(),
            ty,
            ownership,
            span,
        });
        id
    }

    pub fn region(&mut self) -> RegionId {
        let id = RegionId(self.next_region);
        self.next_region += 1;
        id
    }
}

#[derive(Debug)]
pub struct BlockBuilder {
    scope: ScopeKind,
    statements: Vec<Stmt>,
    diverged: Option<Span>,
    span: Span,
}

impl BlockBuilder {
    pub fn new(scope: ScopeKind, span: Span) -> BlockBuilder {
        BlockBuilder {
            scope,
            statements: Vec::new(),
            diverged: None,
            span,
        }
    }

    pub fn bind(
        &mut self,
        function: &mut FunctionBuilder,
        name: &str,
        ty: TypeId,
        ownership: Ownership,
        value: Expr,
        span: Span,
    ) -> LocalId {
        let local = function.local(name, ty, ownership, span);
        if self.diverged.is_none() {
            self.statements.push(Stmt::Let { local, value, span });
        }
        local
    }

    pub fn run(&mut self, value: Expr, span: Span) {
        if self.diverged.is_none() {
            self.statements.push(Stmt::Do { value, span });
        }
    }

    pub fn diverge(&mut self, value: Expr, span: Span) {
        self.run(value, span);
        self.diverged.get_or_insert(span);
    }

    pub fn finish(self, end: BlockEnd) -> Block {
        Block {
            scope: self.scope,
            statements: self.statements,
            end: self.diverged.map_or(end, BlockEnd::Unreachable),
            span: self.span,
        }
    }
}
