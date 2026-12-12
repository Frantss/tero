use std::collections::HashMap;

use crate::check::environment;
use crate::check::program::{BodyResults, Environment};
use crate::check::types::Type;
use crate::diagnostic::Diagnostic;
use crate::project::{ModuleOrigin, ModulePath};
use crate::resolve::{
    BuiltinConstraint, BuiltinType, Definition, DefinitionId, DefinitionKind, ItemIndex, ModuleId,
    ModuleInfo, ParsedFile, ResolvedProgram, Scope,
};
use crate::source::{FileId, SourceMap};
use crate::span::Span;
use crate::syntax::ast::{
    AliasTarget, BinaryOperator, Block, Body, Callee, ConstraintExpression, EffectDeclaration,
    EffectReference, Element, Expression, ExpressionKind, FieldDeclaration, FieldInitializer,
    FieldPattern, File, FunctionDeclaration, FunctionTypeExpression, HandlerApplication,
    HandlerBody, HandlerDeclaration, HandlerGroupDeclaration, Identifier, Item, Lambda,
    LetStatement, MachineDeclaration, MachineOperation, MapElement, MatchArm, Needs, NodeId,
    OperationDeclaration, OperationImplementation, Parameter, Pattern, PatternKind, PatternPayload,
    PipeStep, QualifiedName, ReturnStatement, Statement, StringPart, TypeAliasDeclaration,
    TypeArgumentExpression, TypeDeclaration, TypeDefinition, TypeExpression, TypeExpressionKind,
    TypeParameter, UnaryOperator, VariantDeclaration, VariantPayload, WithStatement,
};

pub const STANDARD: u32 = 0;
pub const USER: u32 = 1;

pub struct Fixture {
    factory: Factory,
    std_items: Vec<Item>,
    user_items: Vec<Item>,
    definitions: Vec<Definition>,
    namespaces: HashMap<DefinitionId, HashMap<String, DefinitionId>>,
    std_scope: Scope,
    user_scope: Scope,
    next_definition: u32,
    main: Option<DefinitionId>,
}

pub struct Factory {
    next_node: std::cell::Cell<u32>,
}

fn identifier(name: &str) -> Identifier {
    Identifier {
        name: name.to_string(),
        span: span(),
    }
}

fn span() -> Span {
    Span::new(FileId(1), 0, 0)
}

impl Factory {
    fn id(&self) -> NodeId {
        let id = NodeId(self.next_node.get());
        self.next_node.set(self.next_node.get() + 1);
        id
    }

    fn block(&self, statements: Vec<Statement>) -> Block {
        Block {
            id: self.id(),
            statements,
            span: span(),
        }
    }
}

impl Default for Fixture {
    fn default() -> Self {
        Self::new()
    }
}

impl Fixture {
    pub fn new() -> Self {
        let mut fixture = Self {
            factory: Factory {
                next_node: std::cell::Cell::new(0),
            },
            std_items: Vec::new(),
            user_items: Vec::new(),
            definitions: Vec::new(),
            namespaces: HashMap::new(),
            std_scope: Scope::default(),
            user_scope: Scope::default(),
            next_definition: 0,
            main: None,
        };
        fixture.install_builtins();
        fixture.install_option();
        fixture.install_result();
        fixture.install_fail();
        fixture.install_fail_to_result();
        fixture.install_duration();
        fixture.install_task();
        fixture.install_machine();
        fixture.install_array_functions();
        fixture.install_non_zero();
        fixture
    }

    fn define(
        &mut self,
        name: &str,
        module: u32,
        kind: DefinitionKind,
        span: Option<Span>,
    ) -> DefinitionId {
        let id = DefinitionId(self.next_definition);
        self.next_definition += 1;
        self.definitions.push(Definition {
            id,
            name: name.to_string(),
            module: ModuleId(module),
            kind,
            span,
        });
        id
    }

    fn push_item(&mut self, module: u32, item: Item) -> ItemIndex {
        if module == STANDARD {
            self.std_items.push(item);
            ItemIndex {
                file: FileId(0),
                index: self.std_items.len() - 1,
            }
        } else {
            self.user_items.push(item);
            ItemIndex {
                file: FileId(1),
                index: self.user_items.len() - 1,
            }
        }
    }

    fn scope_mut(&mut self, module: u32) -> &mut Scope {
        if module == STANDARD {
            &mut self.std_scope
        } else {
            &mut self.user_scope
        }
    }

    fn install_builtins(&mut self) {
        for (name, builtin) in [
            ("Bool", BuiltinType::Bool),
            ("Int", BuiltinType::Int),
            ("Float", BuiltinType::Float),
            ("Decimal", BuiltinType::Decimal),
            ("String", BuiltinType::String),
            ("Unit", BuiltinType::Unit),
            ("Never", BuiltinType::Never),
            ("NonZero", BuiltinType::NonZero),
            ("Array", BuiltinType::Array),
            ("Map", BuiltinType::Map),
            ("Set", BuiltinType::Set),
        ] {
            let definition =
                self.define(name, STANDARD, DefinitionKind::BuiltinType(builtin), None);
            self.std_scope.types.insert(name.to_string(), definition);
        }
        for (name, constraint) in [
            ("Effects", BuiltinConstraint::Effects),
            ("Key", BuiltinConstraint::Key),
            ("Ordered", BuiltinConstraint::Ordered),
            ("Printable", BuiltinConstraint::Printable),
            ("Number", BuiltinConstraint::Number),
        ] {
            let definition =
                self.define(name, STANDARD, DefinitionKind::Constraint(constraint), None);
            self.std_scope.types.insert(name.to_string(), definition);
        }
    }

    fn install_option(&mut self) {
        let parameter = self.type_parameter_named("T", None);
        let payload = self.plain_type("T");
        let some = self.variant("Some", VariantPayload::Positional(payload));
        let none = self.variant("None", VariantPayload::None);
        self.add_sum("Option", vec![parameter], vec![some, none], STANDARD);
    }

    fn install_result(&mut self) {
        let value = self.type_parameter_named("T", None);
        let error = self.type_parameter_named("E", None);
        let ok_payload = self.plain_type("T");
        let err_payload = self.plain_type("E");
        let ok = self.variant("Ok", VariantPayload::Positional(ok_payload));
        let err = self.variant("Err", VariantPayload::Positional(err_payload));
        self.add_sum("Result", vec![value, error], vec![ok, err], STANDARD);
    }

    fn install_fail(&mut self) {
        let error = self.type_parameter_named("E", None);
        let error_type = self.plain_type("E");
        let error_argument = self.type_argument(error_type);
        let fail = self.effect_ref("Fail", vec![error_argument]);
        let never = self.plain_type("Never");
        let error_parameter = self.plain_type("E");
        let operation = self.operation(
            "fail",
            Vec::new(),
            vec![("error", error_parameter)],
            None,
            never,
        );
        let _ = fail;
        self.add_effect("Fail", vec![error], vec![operation], STANDARD);
    }

    fn install_fail_to_result(&mut self) {
        let error = self.type_parameter_named("E", None);
        let error_type = self.plain_type("E");
        let error_argument = self.type_argument(error_type);
        let target = self.effect_ref("Fail", vec![error_argument]);
        let parameter = self.pattern_binding("error");
        let name = self.name("error");
        let err = self.call_constructor("Err", vec![name]);
        let abort = self.abort(err);
        let statement = self.add_expression(abort);
        let body = self.block_statement(statement);
        let implementation = self.operation_implementation("fail", vec![parameter], body);
        let handler_body = self.handler_body(Vec::new(), vec![implementation], None);
        self.add_handler(
            "fail_to_result",
            vec![error],
            Vec::new(),
            target,
            Some(handler_body),
            STANDARD,
        );
    }

    fn install_duration(&mut self) {
        let milliseconds = self.plain_type("Int");
        let field = self.field_declaration("milliseconds", milliseconds);
        self.add_record("Duration", Vec::new(), vec![field], STANDARD);
    }

    fn install_task(&mut self) {
        self.add_effect("Task", Vec::new(), Vec::new(), STANDARD);
    }

    fn install_machine(&mut self) {
        let state = self.type_parameter_named("S", None);
        let event = self.type_parameter_named("E", None);
        let state_type = self.plain_type("S");
        let event_type = self.plain_type("E");
        let send_parameter = self.parameter("event", event_type);
        let send = self.operation(
            "send",
            Vec::new(),
            vec![("event", self.plain_type("E"))],
            None,
            self.plain_type("S"),
        );
        let current = self.operation(
            "current",
            Vec::new(),
            Vec::new(),
            None,
            self.plain_type("S"),
        );
        let _ = (state_type, send_parameter);
        self.add_effect("Machine", vec![state, event], vec![send, current], STANDARD);
    }

    fn install_non_zero(&mut self) {
        let number = self.type_parameter_named("T", Some("Number"));
        let value = self.plain_type("T");
        let parameter = self.parameter("value", value);
        let inner = self.plain_type("T");
        let nonzero = self.type_arguments("NonZero", vec![inner]);
        let option = self.type_arguments("Option", vec![nonzero]);
        self.add_std_native("NonZero", "of", vec![number], vec![parameter], None, option);
    }

    fn install_array_functions(&mut self) {
        let element = self.type_parameter_named("T", None);
        let mapped = self.type_parameter_named("U", None);
        let effects = self.type_parameter_named("R", Some("Effects"));
        let effect_ref = self.effect_ref("R", Vec::new());
        let action_needs = self.needs(vec![effect_ref]);
        let parameter_type = self.plain_type("T");
        let result_type = self.plain_type("U");
        let action = self.function_type(vec![parameter_type], Some(action_needs), result_type);
        let items_type = self.array_of("T");
        let items_parameter = self.parameter("items", items_type);
        let action_parameter = self.parameter("f", action);
        let map_needs_ref = self.effect_ref("R", Vec::new());
        let map_needs = self.needs(vec![map_needs_ref]);
        let map_result = self.array_of("U");
        self.add_std_native(
            "Array",
            "map",
            vec![element, mapped, effects],
            vec![items_parameter, action_parameter],
            Some(map_needs),
            map_result,
        );

        let number = self.type_parameter_named("T", Some("Number"));
        let items_type = self.array_of("T");
        let items = self.parameter_named("items", items_type);
        let result = self.plain_type("T");
        self.add_std_native("Array", "sum", vec![number], vec![items], None, result);

        let element = self.type_parameter_named("T", None);
        let key = self.type_parameter_named("K", Some("Ordered"));
        let items_type = self.array_of("T");
        let items = self.parameter_named("items", items_type);
        let key_type = self.plain_type("T");
        let key_result = self.plain_type("K");
        let key_function = self.function_type(vec![key_type], None, key_result);
        let key_parameter = self.parameter("key", key_function);
        let result = self.array_of("T");
        self.add_std_native(
            "Array",
            "sort",
            vec![element, key],
            vec![items, key_parameter],
            None,
            result,
        );

        let element = self.type_parameter_named("T", None);
        let items_type = self.array_of("T");
        let items = self.parameter_named("items", items_type);
        let int = self.plain_type("Int");
        self.add_std_native("Array", "length", vec![element], vec![items], None, int);
    }

    fn parameter_named(&self, name: &str, parameter_type: TypeExpression) -> Parameter {
        self.factory_parameter(name, parameter_type)
    }

    fn factory_parameter(&self, name: &str, parameter_type: TypeExpression) -> Parameter {
        let pattern = self.pattern_binding(name);
        Parameter {
            id: self.factory.id(),
            pattern,
            parameter_type,
            span: span(),
        }
    }

    pub fn variant(&self, name: &str, payload: VariantPayload) -> VariantDeclaration {
        VariantDeclaration {
            id: self.factory.id(),
            name: identifier(name),
            payload,
            span: span(),
        }
    }

    fn operation(
        &mut self,
        name: &str,
        type_parameters: Vec<TypeParameter>,
        parameters: Vec<(&str, TypeExpression)>,
        needs: Option<Needs>,
        result: TypeExpression,
    ) -> OperationDeclaration {
        let parameters = parameters
            .into_iter()
            .map(|(parameter, parameter_type)| self.factory_parameter(parameter, parameter_type))
            .collect();
        OperationDeclaration {
            id: self.factory.id(),
            name: identifier(name),
            type_parameters,
            parameters,
            needs,
            result,
            span: span(),
        }
    }

    fn array_of(&self, name: &str) -> TypeExpression {
        let element = self.plain_type(name);
        self.type_arguments("Array", vec![element])
    }

    fn add_std_native(
        &mut self,
        namespace: &str,
        name: &str,
        type_parameters: Vec<TypeParameter>,
        parameters: Vec<Parameter>,
        needs: Option<Needs>,
        result: TypeExpression,
    ) -> DefinitionId {
        let target = *self
            .std_scope
            .types
            .get(namespace)
            .expect("a standard namespace type");
        self.add_function_item(
            STANDARD,
            Some(target),
            namespace,
            name,
            type_parameters,
            parameters,
            needs,
            result,
            None,
        )
    }

    pub fn add_namespace_function(
        &mut self,
        namespace: &str,
        name: &str,
        parameters: Vec<Parameter>,
        result: TypeExpression,
        body: Option<Block>,
        module: u32,
    ) -> DefinitionId {
        let target = match module {
            STANDARD => *self
                .std_scope
                .types
                .get(namespace)
                .expect("a standard type"),
            _ => *self
                .user_scope
                .types
                .get(namespace)
                .expect("a declared type"),
        };
        self.add_function_item(
            module,
            Some(target),
            namespace,
            name,
            Vec::new(),
            parameters,
            None,
            result,
            body,
        )
    }

    pub fn operation_declaration(
        &mut self,
        name: &str,
        type_parameters: Vec<TypeParameter>,
        parameters: Vec<Parameter>,
        needs: Option<Needs>,
        result: TypeExpression,
    ) -> OperationDeclaration {
        OperationDeclaration {
            id: self.factory.id(),
            name: identifier(name),
            type_parameters,
            parameters,
            needs,
            result,
            span: span(),
        }
    }

    pub fn operation_declaration_for_test(
        &mut self,
        name: &str,
        parameter_types: Vec<TypeExpression>,
        result: TypeExpression,
    ) -> OperationDeclaration {
        let mut parameters = Vec::new();
        for (index, parameter_type) in parameter_types.into_iter().enumerate() {
            let parameter_name = format!("value{index}");
            let parameter = self.parameter(&parameter_name, parameter_type);
            parameters.push(parameter);
        }
        self.operation_declaration(name, Vec::new(), parameters, None, result)
    }
    pub fn callee_name(&self, name: &str) -> Callee {
        Callee::Name(identifier(name))
    }

    pub fn callee_qualified(&self, namespace: &str, name: &str) -> Callee {
        Callee::Qualified {
            namespace: identifier(namespace),
            type_arguments: Vec::new(),
            name: identifier(name),
        }
    }

    pub fn callee_constructor(&self, name: &str) -> Callee {
        Callee::Constructor(identifier(name))
    }

    pub fn add_sum(
        &mut self,
        name: &str,
        type_parameters: Vec<TypeParameter>,
        variants: Vec<VariantDeclaration>,
        module: u32,
    ) -> DefinitionId {
        let span = span();
        let declaration = TypeDeclaration {
            id: self.factory.id(),
            name: identifier(name),
            type_parameters,
            definition: TypeDefinition::Sum(variants.clone()),
            span,
        };
        let index = self.push_item(module, Item::Type(declaration));
        let parent = self.define(name, module, DefinitionKind::Type(index), Some(span));
        self.scope_mut(module)
            .types
            .insert(name.to_string(), parent);
        self.scope_mut(module)
            .values
            .insert(name.to_string(), parent);
        self.namespaces.insert(parent, HashMap::new());
        for (variant_index, variant) in variants.iter().enumerate() {
            let definition = self.define(
                &variant.name.name,
                module,
                DefinitionKind::Variant {
                    parent,
                    index: variant_index as u32,
                },
                Some(variant.span),
            );
            self.scope_mut(module)
                .values
                .insert(variant.name.name.clone(), definition);
        }
        parent
    }

    pub fn add_record(
        &mut self,
        name: &str,
        type_parameters: Vec<TypeParameter>,
        fields: Vec<FieldDeclaration>,
        module: u32,
    ) -> DefinitionId {
        let span = span();
        let declaration = TypeDeclaration {
            id: self.factory.id(),
            name: identifier(name),
            type_parameters,
            definition: TypeDefinition::Record(fields),
            span,
        };
        let index = self.push_item(module, Item::Type(declaration));
        let definition = self.define(name, module, DefinitionKind::Type(index), Some(span));
        self.scope_mut(module)
            .types
            .insert(name.to_string(), definition);
        self.scope_mut(module)
            .values
            .insert(name.to_string(), definition);
        self.namespaces.insert(definition, HashMap::new());
        definition
    }

    pub fn add_brand(&mut self, name: &str, underlying: TypeExpression) -> DefinitionId {
        let span = span();
        let declaration = TypeDeclaration {
            id: self.factory.id(),
            name: identifier(name),
            type_parameters: Vec::new(),
            definition: TypeDefinition::Brand(underlying),
            span,
        };
        let index = self.push_item(USER, Item::Type(declaration));
        let definition = self.define(name, USER, DefinitionKind::Type(index), Some(span));
        self.user_scope.types.insert(name.to_string(), definition);
        self.user_scope.values.insert(name.to_string(), definition);
        definition
    }

    pub fn add_alias(&mut self, name: &str, target: AliasTarget) -> DefinitionId {
        let span = span();
        let declaration = TypeAliasDeclaration {
            id: self.factory.id(),
            name: identifier(name),
            target,
            span,
        };
        let index = self.push_item(USER, Item::TypeAlias(declaration));
        let definition = self.define(name, USER, DefinitionKind::TypeAlias(index), Some(span));
        self.user_scope.types.insert(name.to_string(), definition);
        definition
    }

    pub fn add_effect(
        &mut self,
        name: &str,
        type_parameters: Vec<TypeParameter>,
        operations: Vec<OperationDeclaration>,
        module: u32,
    ) -> DefinitionId {
        let span = span();
        let declaration = EffectDeclaration {
            id: self.factory.id(),
            name: identifier(name),
            type_parameters,
            operations,
            span,
        };
        let index = self.push_item(module, Item::Effect(declaration));
        let definition = self.define(name, module, DefinitionKind::Effect(index), Some(span));
        self.scope_mut(module)
            .types
            .insert(name.to_string(), definition);
        definition
    }

    pub fn add_function(
        &mut self,
        name: &str,
        type_parameters: Vec<TypeParameter>,
        parameters: Vec<Parameter>,
        needs: Option<Needs>,
        result: TypeExpression,
        body: Option<Block>,
    ) -> DefinitionId {
        self.add_function_item(
            USER,
            None,
            "",
            name,
            type_parameters,
            parameters,
            needs,
            result,
            body,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn add_function_item(
        &mut self,
        module: u32,
        namespace: Option<DefinitionId>,
        namespace_name: &str,
        name: &str,
        type_parameters: Vec<TypeParameter>,
        parameters: Vec<Parameter>,
        needs: Option<Needs>,
        result: TypeExpression,
        body: Option<Block>,
    ) -> DefinitionId {
        let span = span();
        let qualified = match namespace {
            Some(_) => QualifiedName {
                namespace: Some(identifier(namespace_name)),
                name: identifier(name),
                span,
            },
            None => QualifiedName {
                namespace: None,
                name: identifier(name),
                span,
            },
        };
        let declaration = FunctionDeclaration {
            id: self.factory.id(),
            name: qualified,
            type_parameters,
            parameters,
            needs,
            result,
            body,
            span,
        };
        let index = self.push_item(module, Item::Function(declaration));
        let full_name = match namespace {
            Some(_) => format!("{namespace_name}.{name}"),
            None => name.to_string(),
        };
        let definition = self.define(
            &full_name,
            module,
            DefinitionKind::Function {
                item: index,
                namespace,
            },
            Some(span),
        );
        match namespace {
            Some(target) => {
                self.namespaces
                    .entry(target)
                    .or_default()
                    .insert(name.to_string(), definition);
            }
            None => {
                self.scope_mut(module)
                    .values
                    .insert(name.to_string(), definition);
                if module == USER && name == "main" {
                    self.main = Some(definition);
                }
            }
        }
        definition
    }

    pub fn add_handler(
        &mut self,
        name: &str,
        type_parameters: Vec<TypeParameter>,
        parameters: Vec<Parameter>,
        effect: EffectReference,
        body: Option<HandlerBody>,
        module: u32,
    ) -> DefinitionId {
        let span = span();
        let declaration = HandlerDeclaration {
            id: self.factory.id(),
            name: identifier(name),
            type_parameters,
            parameters,
            needs: None,
            effect,
            body,
            span,
        };
        let index = self.push_item(module, Item::Handler(declaration));
        let definition = self.define(name, module, DefinitionKind::Handler(index), Some(span));
        self.scope_mut(module)
            .values
            .insert(name.to_string(), definition);
        definition
    }

    pub fn add_group(
        &mut self,
        name: &str,
        parameters: Vec<Parameter>,
        handlers: Vec<HandlerApplication>,
    ) -> DefinitionId {
        let span = span();
        let declaration = HandlerGroupDeclaration {
            id: self.factory.id(),
            name: identifier(name),
            parameters,
            handlers,
            span,
        };
        let index = self.push_item(USER, Item::HandlerGroup(declaration));
        let definition = self.define(name, USER, DefinitionKind::HandlerGroup(index), Some(span));
        self.user_scope.values.insert(name.to_string(), definition);
        definition
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_machine(
        &mut self,
        name: &str,
        type_parameters: Vec<TypeParameter>,
        parameters: Vec<Parameter>,
        needs: Option<Needs>,
        target: EffectReference,
        initial: (Vec<Pattern>, Block),
        transition: (Vec<Pattern>, Block),
    ) -> DefinitionId {
        let declaration_span = span();
        let declaration_id = self.factory.id();
        let initial_id = self.factory.id();
        let transition_id = self.factory.id();
        let declaration = MachineDeclaration {
            id: declaration_id,
            name: identifier(name),
            type_parameters,
            parameters,
            needs,
            machine: target,
            initial: MachineOperation {
                id: initial_id,
                name: identifier("initial"),
                parameters: initial.0,
                body: initial.1,
                span: span(),
            },
            transition: MachineOperation {
                id: transition_id,
                name: identifier("transition"),
                parameters: transition.0,
                body: transition.1,
                span: span(),
            },
            span: declaration_span,
        };
        let index = self.push_item(USER, Item::Machine(declaration));
        let definition = self.define(
            name,
            USER,
            DefinitionKind::Machine(index),
            Some(declaration_span),
        );
        self.user_scope.values.insert(name.to_string(), definition);
        definition
    }

    pub fn add_let(&self, pattern: Pattern, value: Expression) -> Statement {
        Statement::Let(Box::new(LetStatement {
            id: self.factory.id(),
            pattern,
            annotation: None,
            value,
            span: span(),
        }))
    }

    pub fn add_let_annotated(
        &mut self,
        pattern: Pattern,
        annotation: TypeExpression,
        value: Expression,
    ) -> Statement {
        Statement::Let(Box::new(LetStatement {
            id: self.factory.id(),
            pattern,
            annotation: Some(annotation),
            value,
            span: span(),
        }))
    }

    pub fn add_return(&self, value: Expression) -> Statement {
        Statement::Return(ReturnStatement {
            id: self.factory.id(),
            value,
            span: span(),
        })
    }

    pub fn add_expression(&self, expression: Expression) -> Statement {
        Statement::Expression(crate::syntax::ast::ExpressionStatement {
            id: self.factory.id(),
            expression,
            span: span(),
        })
    }

    pub fn add_with_line(&self, handler: HandlerApplication) -> Statement {
        Statement::With(WithStatement {
            id: self.factory.id(),
            handler,
            span: span(),
        })
    }

    pub fn block(&self, statements: Vec<Statement>) -> Block {
        self.factory.block(statements)
    }

    pub fn type_parameter_named(&self, name: &str, constraint: Option<&str>) -> TypeParameter {
        let constraint =
            constraint.map(|constraint| ConstraintExpression::Named(identifier(constraint)));
        TypeParameter {
            id: self.factory.id(),
            name: identifier(name),
            constraint,
            span: span(),
        }
    }

    pub fn shape_constraint(&self, fields: Vec<(&str, TypeExpression)>) -> TypeParameter {
        let mut declarations = Vec::new();
        for (name, field_type) in fields {
            declarations.push(self.field_declaration(name, field_type));
        }
        TypeParameter {
            id: self.factory.id(),
            name: identifier("T"),
            constraint: Some(ConstraintExpression::Shape(declarations)),
            span: span(),
        }
    }

    pub fn span(&self) -> Span {
        span()
    }

    pub fn plain_type(&self, name: &str) -> TypeExpression {
        TypeExpression {
            kind: TypeExpressionKind::Named {
                name: identifier(name),
                arguments: Vec::new(),
            },
            span: span(),
        }
    }

    pub fn type_arguments(&self, name: &str, arguments: Vec<TypeExpression>) -> TypeExpression {
        let arguments = arguments
            .into_iter()
            .map(TypeArgumentExpression::Type)
            .collect();
        TypeExpression {
            kind: TypeExpressionKind::Named {
                name: identifier(name),
                arguments,
            },
            span: span(),
        }
    }

    pub fn function_type(
        &mut self,
        parameters: Vec<TypeExpression>,
        needs: Option<Needs>,
        result: TypeExpression,
    ) -> TypeExpression {
        TypeExpression {
            kind: TypeExpressionKind::Function(FunctionTypeExpression {
                parameters,
                needs,
                result: Box::new(result),
                span: span(),
            }),
            span: span(),
        }
    }

    pub fn needs(&self, references: Vec<EffectReference>) -> Needs {
        Needs {
            effects: references,
            span: span(),
        }
    }

    pub fn effect_ref(
        &self,
        name: &str,
        arguments: Vec<TypeArgumentExpression>,
    ) -> EffectReference {
        EffectReference {
            name: identifier(name),
            arguments,
            span: span(),
        }
    }

    pub fn type_argument(&self, value: TypeExpression) -> TypeArgumentExpression {
        TypeArgumentExpression::Type(value)
    }

    pub fn effect_list_argument(&self, references: Vec<EffectReference>) -> TypeArgumentExpression {
        TypeArgumentExpression::Effects(references, span())
    }

    pub fn field_declaration(&self, name: &str, field_type: TypeExpression) -> FieldDeclaration {
        FieldDeclaration {
            name: identifier(name),
            field_type,
            span: span(),
        }
    }

    pub fn parameter(&self, name: &str, parameter_type: TypeExpression) -> Parameter {
        self.factory_parameter(name, parameter_type)
    }

    pub fn pattern_binding(&self, name: &str) -> Pattern {
        Pattern {
            id: self.factory.id(),
            kind: PatternKind::Binding(identifier(name)),
            span: span(),
        }
    }

    pub fn pattern_wildcard(&self) -> Pattern {
        Pattern {
            id: self.factory.id(),
            kind: PatternKind::Wildcard,
            span: span(),
        }
    }

    pub fn pattern_constructor(&self, name: &str, payload: PatternPayload) -> Pattern {
        Pattern {
            id: self.factory.id(),
            kind: PatternKind::Constructor {
                name: identifier(name),
                payload,
            },
            span: span(),
        }
    }

    pub fn pattern_constructor_fields(
        &self,
        name: &str,
        fields: Vec<(&str, Pattern)>,
        rest: bool,
    ) -> Pattern {
        let fields = fields
            .into_iter()
            .map(|(field, pattern)| FieldPattern {
                name: identifier(field),
                pattern,
            })
            .collect();
        Pattern {
            id: self.factory.id(),
            kind: PatternKind::Constructor {
                name: identifier(name),
                payload: PatternPayload::Fields { fields, rest },
            },
            span: span(),
        }
    }

    pub fn pattern_record(&self, fields: Vec<(&str, Pattern)>, rest: bool) -> Pattern {
        let fields = fields
            .into_iter()
            .map(|(name, pattern)| FieldPattern {
                name: identifier(name),
                pattern,
            })
            .collect();
        Pattern {
            id: self.factory.id(),
            kind: PatternKind::AnonymousRecord { fields, rest },
            span: span(),
        }
    }

    pub fn pattern_array(
        &self,
        items: Vec<Pattern>,
        rest: Option<crate::syntax::ast::ArrayRest>,
    ) -> Pattern {
        Pattern {
            id: self.factory.id(),
            kind: PatternKind::Array { items, rest },
            span: span(),
        }
    }

    pub fn integer(&self, text: &str) -> Expression {
        self.expression(ExpressionKind::Integer(text.to_string()))
    }

    pub fn decimal(&self, text: &str) -> Expression {
        self.expression(ExpressionKind::Decimal(text.to_string()))
    }

    pub fn float(&self, text: &str) -> Expression {
        self.expression(ExpressionKind::Float(text.to_string()))
    }

    pub fn boolean(&self, value: bool) -> Expression {
        self.expression(ExpressionKind::Boolean(value))
    }

    pub fn unit(&self) -> Expression {
        self.expression(ExpressionKind::Unit)
    }

    pub fn string(&self, text: &str) -> Expression {
        self.expression(ExpressionKind::String(vec![StringPart::Literal(
            text.to_string(),
        )]))
    }

    pub fn interpolation(&self, value: Expression) -> Expression {
        self.expression(ExpressionKind::String(vec![StringPart::Interpolation(
            value,
        )]))
    }

    pub fn expression(&self, kind: ExpressionKind) -> Expression {
        Expression {
            id: self.factory.id(),
            kind,
            span: span(),
        }
    }

    pub fn name(&self, name: &str) -> Expression {
        self.expression(ExpressionKind::Name(identifier(name)))
    }

    pub fn constructor_value(&self, name: &str) -> Expression {
        self.expression(ExpressionKind::Constructor(identifier(name)))
    }

    pub fn field_access(&self, record: Expression, field: &str) -> Expression {
        self.expression(ExpressionKind::Field {
            record: Box::new(record),
            field: identifier(field),
        })
    }

    pub fn call_name(&self, name: &str, arguments: Vec<Expression>) -> Expression {
        self.call(Callee::Name(identifier(name)), arguments)
    }

    pub fn call_constructor(&self, name: &str, arguments: Vec<Expression>) -> Expression {
        self.call(Callee::Constructor(identifier(name)), arguments)
    }

    pub fn call_qualified(
        &self,
        namespace: &str,
        name: &str,
        arguments: Vec<Expression>,
    ) -> Expression {
        self.call(
            Callee::Qualified {
                namespace: identifier(namespace),
                type_arguments: Vec::new(),
                name: identifier(name),
            },
            arguments,
        )
    }

    pub fn call(&self, callee: Callee, arguments: Vec<Expression>) -> Expression {
        self.expression(ExpressionKind::Call { callee, arguments })
    }

    pub fn unary(&self, operator: UnaryOperator, operand: Expression) -> Expression {
        self.expression(ExpressionKind::Unary {
            operator,
            operand: Box::new(operand),
        })
    }

    pub fn binary(
        &self,
        operator: BinaryOperator,
        left: Expression,
        right: Expression,
    ) -> Expression {
        self.expression(ExpressionKind::Binary {
            operator,
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    pub fn named_record(&self, name: &str, fields: Vec<(&str, Expression)>) -> Expression {
        let fields = fields
            .into_iter()
            .map(|(field, value)| FieldInitializer::Field {
                name: identifier(field),
                value,
            })
            .collect();
        self.expression(ExpressionKind::Record {
            name: Some(identifier(name)),
            fields,
        })
    }

    pub fn named_record_with_spread(
        &mut self,
        name: &str,
        spread: Expression,
        fields: Vec<(&str, Expression)>,
    ) -> Expression {
        let mut initializers = vec![FieldInitializer::Spread(spread)];
        initializers.extend(
            fields
                .into_iter()
                .map(|(field, value)| FieldInitializer::Field {
                    name: identifier(field),
                    value,
                }),
        );
        self.expression(ExpressionKind::Record {
            name: Some(identifier(name)),
            fields: initializers,
        })
    }

    pub fn anonymous_record(&self, fields: Vec<(&str, Expression)>) -> Expression {
        let fields = fields
            .into_iter()
            .map(|(field, value)| FieldInitializer::Field {
                name: identifier(field),
                value,
            })
            .collect();
        self.expression(ExpressionKind::Record { name: None, fields })
    }

    pub fn array(&self, elements: Vec<Expression>) -> Expression {
        self.expression(ExpressionKind::Array(
            elements.into_iter().map(Element::Item).collect(),
        ))
    }

    pub fn set(&self, elements: Vec<Expression>) -> Expression {
        self.expression(ExpressionKind::Set(
            elements.into_iter().map(Element::Item).collect(),
        ))
    }

    pub fn map(&self, entries: Vec<(Expression, Expression)>) -> Expression {
        self.expression(ExpressionKind::Map(
            entries
                .into_iter()
                .map(|(key, value)| MapElement::Entry { key, value })
                .collect(),
        ))
    }

    pub fn lambda(&self, parameters: Vec<Pattern>, body: Body) -> Expression {
        self.expression(ExpressionKind::Lambda(Lambda { parameters, body }))
    }

    pub fn match_expression(&self, scrutinees: Vec<Expression>, arms: Vec<MatchArm>) -> Expression {
        self.expression(ExpressionKind::Match { scrutinees, arms })
    }

    pub fn arm(&self, patterns: Vec<Pattern>, guard: Option<Expression>, body: Body) -> MatchArm {
        MatchArm {
            id: self.factory.id(),
            patterns,
            guard,
            body,
            span: span(),
        }
    }

    pub fn with_expression(&self, handlers: Vec<HandlerApplication>, body: Block) -> Expression {
        self.expression(ExpressionKind::With { handlers, body })
    }

    pub fn abort(&self, value: Expression) -> Expression {
        self.expression(ExpressionKind::Abort(Box::new(value)))
    }

    pub fn then(&self, state: Expression, action: Expression) -> Expression {
        self.expression(ExpressionKind::Then {
            state: Box::new(state),
            action: Box::new(action),
        })
    }

    pub fn pipe(&self, head: Expression, steps: Vec<(Callee, Vec<Expression>)>) -> Expression {
        let steps = steps
            .into_iter()
            .map(|(callee, arguments)| PipeStep {
                id: self.factory.id(),
                callee,
                arguments,
                span: span(),
            })
            .collect();
        self.expression(ExpressionKind::Pipe {
            head: Box::new(head),
            steps,
        })
    }

    pub fn body_expression(&self, expression: Expression) -> Body {
        Body::Expression(Box::new(expression))
    }

    pub fn handler_application(
        &self,
        name: &str,
        arguments: Vec<Expression>,
    ) -> HandlerApplication {
        HandlerApplication {
            id: self.factory.id(),
            handler: identifier(name),
            type_arguments: Vec::new(),
            arguments,
            span: span(),
        }
    }

    pub fn handler_application_explicit(
        &mut self,
        name: &str,
        type_arguments: Vec<TypeArgumentExpression>,
        arguments: Vec<Expression>,
    ) -> HandlerApplication {
        HandlerApplication {
            id: self.factory.id(),
            handler: identifier(name),
            type_arguments,
            arguments,
            span: span(),
        }
    }

    pub fn operation_implementation(
        &mut self,
        name: &str,
        parameters: Vec<Pattern>,
        body: Block,
    ) -> OperationImplementation {
        OperationImplementation {
            id: self.factory.id(),
            name: identifier(name),
            parameters,
            body,
            span: span(),
        }
    }

    pub fn handler_body(
        &mut self,
        setup: Vec<LetStatement>,
        operations: Vec<OperationImplementation>,
        finally: Option<Block>,
    ) -> HandlerBody {
        HandlerBody {
            setup,
            operations,
            finally: finally.map(|body| crate::syntax::ast::FinallyBlock {
                id: self.factory.id(),
                body,
                span: span(),
            }),
        }
    }

    pub fn let_statement_object(&self, pattern: Pattern, value: Expression) -> LetStatement {
        LetStatement {
            id: self.factory.id(),
            pattern,
            annotation: None,
            value,
            span: span(),
        }
    }

    pub fn block_statement(&self, statement: Statement) -> Block {
        self.factory.block(vec![statement])
    }

    pub fn build_program(&self) -> ResolvedProgram {
        let mut sources = SourceMap::default();
        sources.add("std/core.tero", "");
        sources.add("main.tero", "");
        let void = Span::new(FileId(0), 0, 0);
        let mut merged = self.std_scope.clone();
        merged.types.extend(self.user_scope.types.clone());
        merged.values.extend(self.user_scope.values.clone());
        let files = vec![
            ParsedFile {
                id: FileId(0),
                module: ModuleId(STANDARD),
                role: crate::resolve::FileRole::Code,
                ast: File {
                    id: FileId(0),
                    items: self.std_items.clone(),
                    span: void,
                },
                scope: merged.clone(),
            },
            ParsedFile {
                id: FileId(1),
                module: ModuleId(USER),
                role: crate::resolve::FileRole::Code,
                ast: File {
                    id: FileId(1),
                    items: self.user_items.clone(),
                    span: void,
                },
                scope: merged,
            },
        ];
        let modules = vec![
            ModuleInfo {
                id: ModuleId(STANDARD),
                path: ModulePath("std/core".to_string()),
                origin: ModuleOrigin::Std,
                layer: None,
                files: vec![FileId(0)],
                exports: Vec::new(),
            },
            ModuleInfo {
                id: ModuleId(USER),
                path: ModulePath(String::new()),
                origin: ModuleOrigin::Standalone,
                layer: None,
                files: vec![FileId(1)],
                exports: Vec::new(),
            },
        ];
        ResolvedProgram {
            sources,
            entry: crate::project::EntryModule::Standalone,
            files,
            modules,
            definitions: self.definitions.clone(),
            namespaces: self.namespaces.clone(),
            main: self.main.unwrap_or(DefinitionId(0)),
            node_count: self.factory.next_node.get(),
        }
    }

    pub fn collect_environment(&self) -> Result<Environment, Vec<Diagnostic>> {
        let program = self.build_program();
        environment::collect(&program)
    }

    pub fn check(&self) -> Vec<Diagnostic> {
        let program = self.build_program();
        let mut environment = match environment::collect(&program) {
            Ok(environment) => environment,
            Err(diagnostics) => return sorted(diagnostics),
        };
        match crate::check::body::check_bodies_without_effects(&program, &mut environment) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => sorted(diagnostics),
        }
    }

    pub fn check_results(&self) -> Result<(BodyResults, Environment), Vec<Diagnostic>> {
        let program = self.build_program();
        let mut environment = environment::collect(&program)?;
        let results = crate::check::body::check_bodies_without_effects(&program, &mut environment)?;
        Ok((results, environment))
    }

    pub fn check_results_with_effect_scopes(
        &self,
    ) -> Result<(BodyResults, Environment), Vec<Diagnostic>> {
        let program = self.build_program();
        let mut environment = environment::collect(&program)?;
        let results = crate::check::body::check_bodies(&program, &mut environment)?;
        Ok((results, environment))
    }

    pub fn assert_error(&self, message: &str) {
        let diagnostics = self.check();
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains(message)),
            "expected a diagnostic containing {message:?}, got {:#?}",
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.clone())
                .collect::<Vec<_>>()
        );
    }

    pub fn assert_ok(&self) -> BodyResults {
        match self.check_results() {
            Ok((results, _)) => results,
            Err(diagnostics) => panic!(
                "expected the program to check, got {:#?}",
                diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.message.clone())
                    .collect::<Vec<_>>()
            ),
        }
    }

    pub fn type_of(results: &BodyResults, node: NodeId) -> Type {
        results.types.get(&node).cloned().expect("a recorded type")
    }
}

fn sorted(mut diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics.sort_by_key(|diagnostic| diagnostic.span.map(|span| (span.file, span.start)));
    diagnostics.dedup();
    diagnostics
}
