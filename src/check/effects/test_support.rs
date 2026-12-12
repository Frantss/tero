use std::collections::HashMap;

use crate::check::program::{
    EffectInfo, Environment, FunctionSignature, HandlerGroupSignature, HandlerSignature,
    MachineSignature, OperationSignature, TypeInfo, TypeKind, VariantInfo,
};
use crate::check::types::{EffectInstance, EffectSet, FunctionType, Type, TypeArgument};
use crate::project::{ModuleOrigin, ModulePath};
use crate::resolve::{
    Definition, DefinitionId, DefinitionKind, ItemIndex, ModuleId, ModuleInfo, ParsedFile,
    ResolvedProgram, Scope,
};
use crate::source::{FileId, SourceMap};
use crate::span::Span;
use crate::syntax::ast;

pub(crate) fn std_module() -> ModuleId {
    ModuleId(0)
}

pub(crate) fn project_module() -> ModuleId {
    ModuleId(1)
}

pub(crate) fn host_module() -> ModuleId {
    ModuleId(2)
}

pub(crate) struct Fixture {
    pub program: ResolvedProgram,
    pub environment: Environment,
    pub file: FileId,
    pub host_file: FileId,
    pub source: String,
    next_node: u32,
}

impl Fixture {
    pub fn new(source: &str) -> Self {
        let mut sources = SourceMap::default();
        let file = sources.add("main.tero", source);
        let host_file = sources.add("host.tero", "");
        let modules = vec![
            ModuleInfo {
                id: std_module(),
                path: ModulePath("std".to_string()),
                origin: ModuleOrigin::Std,
                layer: None,
                files: Vec::new(),
                exports: Vec::new(),
            },
            ModuleInfo {
                id: project_module(),
                path: ModulePath("/app".to_string()),
                origin: ModuleOrigin::Project,
                layer: None,
                files: vec![file],
                exports: Vec::new(),
            },
            ModuleInfo {
                id: host_module(),
                path: ModulePath("host".to_string()),
                origin: ModuleOrigin::Host,
                layer: None,
                files: vec![host_file],
                exports: Vec::new(),
            },
        ];
        let files = vec![
            ParsedFile {
                id: file,
                module: project_module(),
                role: crate::resolve::FileRole::Code,
                ast: ast::File {
                    id: file,
                    items: Vec::new(),
                    span: Span::new(file, 0, source.len()),
                },
                scope: Scope::default(),
            },
            ParsedFile {
                id: host_file,
                module: host_module(),
                role: crate::resolve::FileRole::Code,
                ast: ast::File {
                    id: host_file,
                    items: Vec::new(),
                    span: Span::new(host_file, 0, 0),
                },
                scope: Scope::default(),
            },
        ];
        let program = ResolvedProgram {
            sources,
            entry: crate::project::EntryModule::Standalone,
            files,
            modules,
            definitions: Vec::new(),
            namespaces: HashMap::new(),
            main: DefinitionId(0),
            node_count: 0,
        };
        Self {
            program,
            environment: Environment::default(),
            file,
            host_file,
            source: source.to_string(),
            next_node: 1,
        }
    }

    pub fn node(&mut self) -> ast::NodeId {
        let node = ast::NodeId(self.next_node);
        self.next_node += 1;
        node
    }

    pub fn whole_span(&self) -> Span {
        Span::new(self.file, 0, self.source.len())
    }

    pub fn span(&self, needle: &str) -> Span {
        match self.source.find(needle) {
            Some(start) => Span::new(self.file, start, start + needle.len()),
            None => Span::new(self.file, 0, 0),
        }
    }

    pub fn define(
        &mut self,
        name: &str,
        module: ModuleId,
        kind: DefinitionKind,
        span: Option<Span>,
    ) -> DefinitionId {
        let id = DefinitionId(self.program.definitions.len() as u32);
        self.program.definitions.push(Definition {
            id,
            name: name.to_string(),
            module,
            kind,
            span,
        });
        id
    }

    pub fn bind(&mut self, name: &str, definition: DefinitionId) {
        self.program.files[0]
            .scope
            .values
            .insert(name.to_string(), definition);
    }

    pub fn bind_type(&mut self, name: &str, definition: DefinitionId) {
        self.program.files[0]
            .scope
            .types
            .insert(name.to_string(), definition);
    }

    pub fn define_type(&mut self, name: &str, module: ModuleId, kind: TypeKind) -> DefinitionId {
        let span = Some(self.span(name));
        let id = self.define(
            name,
            module,
            DefinitionKind::Variant {
                parent: DefinitionId(0),
                index: 0,
            },
            span,
        );
        self.program.definitions[id.0 as usize].kind = DefinitionKind::Variant {
            parent: id,
            index: 0,
        };
        self.environment.types.insert(
            id,
            TypeInfo {
                type_parameters: Vec::new(),
                kind,
            },
        );
        self.bind_type(name, id);
        id
    }

    pub fn define_sum(&mut self, name: &str, variants: &[&str]) -> DefinitionId {
        let id = self.define_type(name, project_module(), TypeKind::Sum(Vec::new()));
        let mut variant_ids = Vec::new();
        for (index, variant) in variants.iter().enumerate() {
            let variant_id = self.define(
                variant,
                project_module(),
                DefinitionKind::Variant {
                    parent: id,
                    index: index as u32,
                },
                Some(self.span(variant)),
            );
            self.environment.variants.insert(
                variant_id,
                VariantInfo {
                    parent: id,
                    index: index as u32,
                    payload: crate::check::program::VariantPayloadType::None,
                },
            );
            self.bind(variant, variant_id);
            variant_ids.push(variant_id);
        }
        if let Some(info) = self.environment.types.get_mut(&id) {
            info.kind = TypeKind::Sum(variant_ids);
        }
        id
    }

    pub fn define_effect(
        &mut self,
        name: &str,
        module: ModuleId,
        operations: Vec<OperationSignature>,
    ) -> DefinitionId {
        self.define_generic_effect(name, module, Vec::new(), operations)
    }

    pub fn define_generic_effect(
        &mut self,
        name: &str,
        module: ModuleId,
        type_parameters: Vec<crate::check::types::TypeParameterId>,
        operations: Vec<OperationSignature>,
    ) -> DefinitionId {
        let span = Some(self.span(name));
        let id = self.define(
            name,
            module,
            DefinitionKind::BuiltinType(crate::resolve::BuiltinType::Unit),
            span,
        );
        self.environment.effects.insert(
            id,
            EffectInfo {
                type_parameters,
                operations,
            },
        );
        self.bind_type(name, id);
        id
    }

    pub fn add_item(&mut self, item: ast::Item) -> ItemIndex {
        let file = &mut self.program.files[0];
        let index = file.ast.items.len();
        file.ast.items.push(item);
        ItemIndex {
            file: self.file,
            index,
        }
    }

    pub fn add_function(
        &mut self,
        declaration: ast::FunctionDeclaration,
        signature: FunctionSignature,
    ) -> DefinitionId {
        let span = Some(declaration.span);
        let index = self.add_item(ast::Item::Function(declaration.clone()));
        let id = self.define(
            &written_name(&declaration),
            project_module(),
            DefinitionKind::Function {
                item: index,
                namespace: None,
            },
            span,
        );
        self.environment.functions.insert(id, signature);
        self.bind(&declaration.name.name.name, id);
        id
    }

    pub fn add_handler(
        &mut self,
        declaration: ast::HandlerDeclaration,
        signature: HandlerSignature,
    ) -> DefinitionId {
        let span = Some(declaration.span);
        let index = self.add_item(ast::Item::Handler(declaration.clone()));
        let id = self.define(
            &declaration.name.name,
            project_module(),
            DefinitionKind::Handler(index),
            span,
        );
        self.environment.handlers.insert(id, signature);
        self.bind(&declaration.name.name, id);
        id
    }

    pub fn add_machine(
        &mut self,
        declaration: ast::MachineDeclaration,
        signature: MachineSignature,
    ) -> DefinitionId {
        let span = Some(declaration.span);
        let index = self.add_item(ast::Item::Machine(declaration.clone()));
        let id = self.define(
            &declaration.name.name,
            project_module(),
            DefinitionKind::Machine(index),
            span,
        );
        self.environment.machines.insert(id, signature);
        self.bind(&declaration.name.name, id);
        id
    }

    pub fn add_group(&mut self, declaration: ast::HandlerGroupDeclaration) -> DefinitionId {
        let span = Some(declaration.span);
        let index = self.add_item(ast::Item::HandlerGroup(declaration.clone()));
        let id = self.define(
            &declaration.name.name,
            project_module(),
            DefinitionKind::HandlerGroup(index),
            span,
        );
        self.environment.handler_groups.insert(
            id,
            HandlerGroupSignature {
                parameters: Vec::new(),
            },
        );
        self.bind(&declaration.name.name, id);
        id
    }

    pub fn add_host_handler(&mut self, name: &str, signature: HandlerSignature) -> DefinitionId {
        let span = Some(self.span(name));
        let file = &mut self.program.files[1];
        let index = file.ast.items.len();
        let item_span = Span::new(self.host_file, 0, 0);
        file.ast
            .items
            .push(ast::Item::Handler(ast::HandlerDeclaration {
                id: ast::NodeId(0),
                name: identifier(name, item_span),
                type_parameters: Vec::new(),
                parameters: Vec::new(),
                needs: None,
                effect: ast::EffectReference {
                    name: identifier("Unused", item_span),
                    arguments: Vec::new(),
                    span: item_span,
                },
                body: None,
                span: item_span,
            }));
        let id = self.define(
            name,
            host_module(),
            DefinitionKind::Handler(ItemIndex {
                file: self.host_file,
                index,
            }),
            span,
        );
        self.environment.handlers.insert(id, signature);
        self.bind(name, id);
        id
    }

    pub fn set_main(&mut self, definition: DefinitionId) {
        self.program.main = definition;
    }
}

fn written_name(declaration: &ast::FunctionDeclaration) -> String {
    match &declaration.name.namespace {
        Some(namespace) => format!("{}.{}", namespace.name, declaration.name.name.name),
        None => declaration.name.name.name.clone(),
    }
}

pub(crate) fn empty_effects() -> EffectSet {
    EffectSet::default()
}

pub(crate) fn effect(definition: DefinitionId) -> EffectInstance {
    EffectInstance {
        effect: definition,
        arguments: Vec::new(),
    }
}

pub(crate) fn effect_of(definition: DefinitionId, argument: Type) -> EffectInstance {
    EffectInstance {
        effect: definition,
        arguments: vec![TypeArgument::Type(argument)],
    }
}

pub(crate) fn function_signature(
    parameters: Vec<Type>,
    effects: EffectSet,
    result: Type,
) -> FunctionSignature {
    FunctionSignature {
        type_parameters: Vec::new(),
        parameters,
        effects,
        result,
        native: false,
    }
}

pub(crate) fn handler_signature(provides: EffectInstance, effects: EffectSet) -> HandlerSignature {
    HandlerSignature {
        type_parameters: Vec::new(),
        parameters: Vec::new(),
        effects,
        provides,
        native: false,
        aborts: false,
        has_finally: false,
        abort_type: None,
    }
}

pub(crate) fn machine_signature(provides: EffectInstance, effects: EffectSet) -> MachineSignature {
    MachineSignature {
        type_parameters: Vec::new(),
        parameters: Vec::new(),
        effects,
        provides,
        state: Type::Unit,
        event: Type::Unit,
        uses_then: false,
    }
}

pub(crate) fn operation(name: &str, parameters: Vec<Type>) -> OperationSignature {
    OperationSignature {
        name: name.to_string(),
        type_parameters: Vec::new(),
        parameters,
        effects: EffectSet::default(),
        result: Type::Unit,
    }
}

pub(crate) fn function_type(parameters: Vec<Type>, effects: EffectSet, result: Type) -> Type {
    Type::Function(Box::new(FunctionType {
        parameters,
        effects,
        result,
    }))
}

pub(crate) fn type_expression(name: &str, span: Span) -> ast::TypeExpression {
    ast::TypeExpression {
        kind: ast::TypeExpressionKind::Named {
            name: identifier(name, span),
            arguments: Vec::new(),
        },
        span,
    }
}

pub(crate) fn identifier(name: &str, span: Span) -> ast::Identifier {
    ast::Identifier {
        name: name.to_string(),
        span,
    }
}

pub(crate) fn binding_pattern(name: &str, span: Span) -> ast::Pattern {
    ast::Pattern {
        id: ast::NodeId(0),
        kind: ast::PatternKind::Binding(identifier(name, span)),
        span,
    }
}

pub(crate) fn parameter(fixture: &Fixture, name: &str, type_name: &str) -> ast::Parameter {
    let pattern_span = fixture.span(name);
    let type_span = fixture.span(type_name);
    ast::Parameter {
        id: ast::NodeId(0),
        pattern: binding_pattern(name, pattern_span),
        parameter_type: type_expression(type_name, type_span),
        span: pattern_span.to(type_span),
    }
}

pub(crate) fn handler_application(
    fixture: &mut Fixture,
    name: &str,
    arguments: Vec<ast::Expression>,
) -> ast::HandlerApplication {
    let span = fixture.span(name);
    let id = fixture.node();
    ast::HandlerApplication {
        id,
        handler: identifier(name, span),
        type_arguments: Vec::new(),
        arguments,
        span,
    }
}

pub(crate) fn with_statement(fixture: &mut Fixture, name: &str) -> ast::Statement {
    let application = handler_application(fixture, name, Vec::new());
    ast::Statement::With(ast::WithStatement {
        id: fixture.node(),
        span: application.span,
        handler: application,
    })
}

pub(crate) fn simple_function(
    fixture: &mut Fixture,
    name: &str,
    statements: Vec<ast::Statement>,
    signature: FunctionSignature,
) -> DefinitionId {
    let name_span = fixture.span(name);
    let declaration_id = fixture.node();
    let block_id = fixture.node();
    let whole = fixture.whole_span();
    let declaration = ast::FunctionDeclaration {
        id: declaration_id,
        name: ast::QualifiedName {
            namespace: None,
            name: identifier(name, name_span),
            span: name_span,
        },
        type_parameters: Vec::new(),
        parameters: Vec::new(),
        needs: None,
        result: type_expression("Unit", name_span),
        body: Some(ast::Block {
            id: block_id,
            statements,
            span: whole,
        }),
        span: whole,
    };
    fixture.add_function(declaration, signature)
}

pub(crate) fn operation_implementation(
    fixture: &mut Fixture,
    name: &str,
    parameters: usize,
) -> ast::OperationImplementation {
    let span = fixture.span(name);
    let id = fixture.node();
    let patterns = (0..parameters)
        .map(|index| {
            let name = format!("argument{index}");
            binding_pattern(&name, span)
        })
        .collect();
    ast::OperationImplementation {
        id,
        name: identifier(name, span),
        parameters: patterns,
        body: ast::Block {
            id: fixture.node(),
            statements: Vec::new(),
            span,
        },
        span,
    }
}

pub(crate) fn machine_operation(
    fixture: &mut Fixture,
    name: &str,
    parameters: usize,
) -> ast::MachineOperation {
    let span = fixture.span(name);
    let id = fixture.node();
    let patterns = (0..parameters)
        .map(|index| binding_pattern(&format!("argument{index}"), span))
        .collect();
    ast::MachineOperation {
        id,
        name: identifier(name, span),
        parameters: patterns,
        body: ast::Block {
            id: fixture.node(),
            statements: Vec::new(),
            span,
        },
        span,
    }
}

pub(crate) fn handler_declaration(
    fixture: &mut Fixture,
    name: &str,
    effect: &str,
    operations: Vec<(&str, usize)>,
) -> ast::HandlerDeclaration {
    let span = fixture.span(name);
    let id = fixture.node();
    let effect_span = fixture.span(effect);
    let operations = operations
        .into_iter()
        .map(|(operation, parameters)| operation_implementation(fixture, operation, parameters))
        .collect();
    ast::HandlerDeclaration {
        id,
        name: identifier(name, span),
        type_parameters: Vec::new(),
        parameters: Vec::new(),
        needs: None,
        effect: ast::EffectReference {
            name: identifier(effect, effect_span),
            arguments: Vec::new(),
            span: effect_span,
        },
        body: Some(ast::HandlerBody {
            setup: Vec::new(),
            operations,
            finally: None,
        }),
        span,
    }
}

pub(crate) fn machine_declaration(
    fixture: &mut Fixture,
    name: &str,
    effect: &str,
    initial_parameters: usize,
    transition_parameters: usize,
) -> ast::MachineDeclaration {
    let span = fixture.span(name);
    let id = fixture.node();
    let effect_span = fixture.span(effect);
    let initial = machine_operation(fixture, "initial", initial_parameters);
    let transition = machine_operation(fixture, "transition", transition_parameters);
    ast::MachineDeclaration {
        id,
        name: identifier(name, span),
        type_parameters: Vec::new(),
        parameters: Vec::new(),
        needs: None,
        machine: ast::EffectReference {
            name: identifier(effect, effect_span),
            arguments: Vec::new(),
            span: effect_span,
        },
        initial,
        transition,
        span,
    }
}

pub(crate) fn effect_declaration(
    fixture: &mut Fixture,
    name: &str,
    operations: Vec<ast::OperationDeclaration>,
) -> ast::EffectDeclaration {
    let span = fixture.span(name);
    let id = fixture.node();
    ast::EffectDeclaration {
        id,
        name: identifier(name, span),
        type_parameters: Vec::new(),
        operations,
        span,
    }
}

pub(crate) fn operation_declaration(
    fixture: &mut Fixture,
    name: &str,
    type_parameters: Vec<ast::TypeParameter>,
) -> ast::OperationDeclaration {
    let span = fixture.span(name);
    let id = fixture.node();
    ast::OperationDeclaration {
        id,
        name: identifier(name, span),
        type_parameters,
        parameters: Vec::new(),
        needs: None,
        result: type_expression("Unit", span),
        span,
    }
}

pub(crate) fn type_parameter(fixture: &mut Fixture, name: &str) -> ast::TypeParameter {
    let span = fixture.span(name);
    let id = fixture.node();
    ast::TypeParameter {
        id,
        name: identifier(name, span),
        constraint: None,
        span,
    }
}
