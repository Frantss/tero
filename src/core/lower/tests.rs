use std::collections::{HashMap, HashSet};

use crate::check::program::{
    CheckedProgram, EffectInfo, Environment, FunctionSignature, HandlerSignature, MachineSignature,
    OperationSignature, Provide, Reference, TypeInfo, TypeKind, VariantInfo, VariantPayloadType,
};
use crate::check::types::{
    Constraint, EffectInstance, EffectSet, FunctionType, Type, TypeArgument, TypeParameterId,
    TypeParameterInfo,
};
use crate::core::ir::{self, Atom, BinaryOperator, Comparison, Equality, KeyPart};
use crate::project::{ModuleOrigin, ModulePath};
use crate::resolve::{
    Definition, DefinitionId, DefinitionKind, FileRole, ItemIndex, ModuleId, ModuleInfo,
    ParsedFile, ResolvedProgram, Scope,
};
use crate::source::{FileId, SourceMap};
use crate::span::Span;
use crate::syntax::ast::{self, NodeId};

const USER: ModuleId = ModuleId(0);
const STD_CORE: ModuleId = ModuleId(1);
const STD_TASK: ModuleId = ModuleId(2);
const STD_MACHINE: ModuleId = ModuleId(3);

fn node(id: u32) -> NodeId {
    NodeId(id)
}

fn span() -> Span {
    Span::new(FileId(0), 0, 0)
}

fn identifier(name: &str) -> ast::Identifier {
    ast::Identifier {
        name: name.to_string(),
        span: span(),
    }
}

fn type_expression() -> ast::TypeExpression {
    ast::TypeExpression {
        kind: ast::TypeExpressionKind::Named {
            name: identifier("Int"),
            arguments: Vec::new(),
        },
        span: span(),
    }
}

fn module(id: u32, path: &str, origin: ModuleOrigin) -> ModuleInfo {
    ModuleInfo {
        id: ModuleId(id),
        path: ModulePath(path.to_string()),
        origin,
        layer: None,
        files: Vec::new(),
        exports: Vec::new(),
    }
}

struct Fixture {
    sources: SourceMap,
    items: Vec<ast::Item>,
    definitions: Vec<Definition>,
    modules: Vec<ModuleInfo>,
    environment: Environment,
    types: HashMap<NodeId, Type>,
    references: HashMap<NodeId, Reference>,
    instantiations: HashMap<NodeId, Vec<TypeArgument>>,
    operations: HashMap<NodeId, crate::check::program::OperationUse>,
    lambda_effects: HashMap<NodeId, EffectSet>,
    provides: HashMap<NodeId, Provide>,
    key_relevant: HashSet<TypeParameterId>,
    main: Option<DefinitionId>,
    file: FileId,
}

impl Fixture {
    fn new() -> Self {
        let mut sources = SourceMap::default();
        let file = sources.add("test.tero", "");
        let mut modules = vec![
            module(0, "", ModuleOrigin::Standalone),
            module(1, "std/core", ModuleOrigin::Std),
            module(2, "std/task", ModuleOrigin::Std),
            module(3, "std/machine", ModuleOrigin::Std),
        ];
        modules[0].files.push(file);
        Self {
            sources,
            items: Vec::new(),
            definitions: Vec::new(),
            modules,
            environment: Environment::default(),
            types: HashMap::new(),
            references: HashMap::new(),
            instantiations: HashMap::new(),
            operations: HashMap::new(),
            lambda_effects: HashMap::new(),
            provides: HashMap::new(),
            key_relevant: HashSet::new(),
            main: None,
            file,
        }
    }

    fn push_definition(
        &mut self,
        name: &str,
        module: ModuleId,
        kind: DefinitionKind,
    ) -> DefinitionId {
        let id = DefinitionId(self.definitions.len() as u32);
        self.definitions.push(Definition {
            id,
            name: name.to_string(),
            module,
            kind,
            span: None,
        });
        id
    }

    fn declare_function(&mut self, name: &str) -> DefinitionId {
        let index = ItemIndex {
            file: self.file,
            index: self.items.len(),
        };
        self.items
            .push(ast::Item::Function(ast::FunctionDeclaration {
                id: node(0),
                name: ast::QualifiedName {
                    namespace: None,
                    name: identifier(name),
                    span: span(),
                },
                type_parameters: Vec::new(),
                parameters: Vec::new(),
                needs: None,
                result: type_expression(),
                body: None,
                span: span(),
            }));
        self.push_definition(
            name,
            USER,
            DefinitionKind::Function {
                item: index,
                namespace: None,
            },
        )
    }

    fn define_function(&mut self, id: DefinitionId, declaration: ast::FunctionDeclaration) {
        let index = match self.definitions[id.0 as usize].kind {
            DefinitionKind::Function { item, .. } => item,
            _ => panic!("not a function"),
        };
        self.items[index.index] = ast::Item::Function(declaration);
    }

    fn add_handler(&mut self, declaration: ast::HandlerDeclaration) -> DefinitionId {
        let name = declaration.name.name.clone();
        let index = ItemIndex {
            file: self.file,
            index: self.items.len(),
        };
        self.items.push(ast::Item::Handler(declaration));
        self.push_definition(&name, USER, DefinitionKind::Handler(index))
    }

    fn add_machine(&mut self, declaration: ast::MachineDeclaration) -> DefinitionId {
        let name = declaration.name.name.clone();
        let index = ItemIndex {
            file: self.file,
            index: self.items.len(),
        };
        self.items.push(ast::Item::Machine(declaration));
        self.push_definition(&name, USER, DefinitionKind::Machine(index))
    }

    fn add_library_definition(
        &mut self,
        name: &str,
        module: ModuleId,
        kind: DefinitionKind,
    ) -> DefinitionId {
        self.push_definition(name, module, kind)
    }

    fn add_type(&mut self, name: &str, module: ModuleId) -> DefinitionId {
        self.push_definition(
            name,
            module,
            DefinitionKind::Type(ItemIndex {
                file: self.file,
                index: usize::MAX,
            }),
        )
    }

    fn record_type(&mut self, name: &str, fields: Vec<(&str, Type)>) -> DefinitionId {
        let definition = self.add_type(name, USER);
        self.environment.types.insert(
            definition,
            TypeInfo {
                type_parameters: Vec::new(),
                kind: TypeKind::Record(
                    fields
                        .into_iter()
                        .map(|(name, value)| (name.to_string(), value))
                        .collect(),
                ),
            },
        );
        definition
    }

    fn sum_type(&mut self, name: &str, variants: Vec<(&str, VariantPayloadType)>) -> DefinitionId {
        let definition = self.add_type(name, USER);
        let mut members = Vec::new();
        for (index, (variant_name, payload)) in variants.into_iter().enumerate() {
            let variant = self.push_definition(
                variant_name,
                USER,
                DefinitionKind::Variant {
                    parent: definition,
                    index: index as u32,
                },
            );
            self.environment.variants.insert(
                variant,
                VariantInfo {
                    parent: definition,
                    index: index as u32,
                    payload,
                },
            );
            members.push(variant);
        }
        self.environment.types.insert(
            definition,
            TypeInfo {
                type_parameters: Vec::new(),
                kind: TypeKind::Sum(members),
            },
        );
        definition
    }

    fn add_effect(
        &mut self,
        name: &str,
        module: ModuleId,
        type_parameters: Vec<TypeParameterId>,
    ) -> DefinitionId {
        let definition = self.add_library_definition(
            name,
            module,
            DefinitionKind::Effect(ItemIndex {
                file: self.file,
                index: usize::MAX,
            }),
        );
        self.environment.effects.insert(
            definition,
            EffectInfo {
                type_parameters,
                operations: Vec::new(),
            },
        );
        definition
    }

    fn add_type_parameter(
        &mut self,
        name: &str,
        constraint: Constraint,
        owner: DefinitionId,
    ) -> TypeParameterId {
        let id = TypeParameterId(self.environment.type_parameters.len() as u32);
        self.environment.type_parameters.push(TypeParameterInfo {
            id,
            name: name.to_string(),
            constraint,
            owner,
        });
        id
    }

    fn expression(
        &mut self,
        id: u32,
        kind: ast::ExpressionKind,
        value_type: Type,
    ) -> ast::Expression {
        self.types.insert(node(id), value_type);
        ast::Expression {
            id: node(id),
            kind,
            span: span(),
        }
    }

    fn pattern(&mut self, id: u32, kind: ast::PatternKind, value_type: Type) -> ast::Pattern {
        self.types.insert(node(id), value_type);
        ast::Pattern {
            id: node(id),
            kind,
            span: span(),
        }
    }

    fn block(&mut self, id: u32, value_type: Type, statements: Vec<ast::Statement>) -> ast::Block {
        self.types.insert(node(id), value_type);
        ast::Block {
            id: node(id),
            statements,
            span: span(),
        }
    }

    fn parameter(&mut self, id: u32, pattern: ast::Pattern, value_type: Type) -> ast::Parameter {
        self.types.insert(node(id), value_type);
        ast::Parameter {
            id: node(id),
            pattern,
            parameter_type: type_expression(),
            span: span(),
        }
    }

    fn parameter_binding(
        &mut self,
        id: u32,
        pattern_id: u32,
        name: &str,
        value_type: Type,
    ) -> ast::Parameter {
        let pattern = self.pattern(
            pattern_id,
            ast::PatternKind::Binding(identifier(name)),
            value_type.clone(),
        );
        self.parameter(id, pattern, value_type)
    }

    fn local(&mut self, id: u32, binder: u32, name: &str, value_type: Type) -> ast::Expression {
        self.references
            .insert(node(id), Reference::Local(node(binder)));
        self.expression(id, ast::ExpressionKind::Name(identifier(name)), value_type)
    }

    fn finish(self) -> CheckedProgram {
        let main = self.main.expect("a fixture names its entry");
        let file = ParsedFile {
            id: self.file,
            module: USER,
            role: FileRole::Code,
            ast: ast::File {
                id: self.file,
                items: self.items,
                span: span(),
            },
            scope: Scope::default(),
        };
        let program = ResolvedProgram {
            sources: self.sources,
            entry: crate::project::EntryModule::Standalone,
            files: vec![file],
            modules: self.modules,
            definitions: self.definitions,
            namespaces: HashMap::new(),
            main,
            node_count: 0,
        };
        CheckedProgram {
            program,
            environment: self.environment,
            types: self.types,
            references: self.references,
            instantiations: self.instantiations,
            operations: self.operations,
            lambda_effects: self.lambda_effects,
            provides: self.provides,
            key_relevant: self.key_relevant,
        }
    }
}

fn return_statement(id: u32, value: ast::Expression) -> ast::Statement {
    ast::Statement::Return(ast::ReturnStatement {
        id: node(id),
        value,
        span: span(),
    })
}

fn expression_statement(id: u32, expression: ast::Expression) -> ast::Statement {
    ast::Statement::Expression(ast::ExpressionStatement {
        id: node(id),
        expression,
        span: span(),
    })
}

fn let_statement(
    fixture: &mut Fixture,
    id: u32,
    pattern: ast::Pattern,
    value: ast::Expression,
    value_type: Type,
) -> ast::Statement {
    fixture.types.insert(node(id), value_type);
    ast::Statement::Let(Box::new(ast::LetStatement {
        id: node(id),
        pattern,
        annotation: None,
        value,
        span: span(),
    }))
}

fn function_named(
    name: &str,
    declaration_id: u32,
    parameters: Vec<ast::Parameter>,
    body: ast::Block,
) -> ast::FunctionDeclaration {
    ast::FunctionDeclaration {
        id: node(declaration_id),
        name: ast::QualifiedName {
            namespace: None,
            name: identifier(name),
            span: span(),
        },
        type_parameters: Vec::new(),
        parameters,
        needs: None,
        result: type_expression(),
        body: Some(body),
        span: span(),
    }
}

fn find_function<'a>(program: &'a ir::Program, name: &str) -> &'a ir::Function {
    program
        .functions
        .iter()
        .find(|function| function.name == name)
        .expect("the lowered program holds the function")
}

fn find_provide(block: &ir::Block) -> &ir::Value {
    block
        .statements
        .iter()
        .find_map(|statement| match statement {
            ir::Statement::Let { value, .. } if matches!(value, ir::Value::Provide { .. }) => {
                Some(value)
            }
            _ => None,
        })
        .expect("the block holds a provide")
}

fn with_line(application: NodeId, handler: &str) -> ast::Statement {
    ast::Statement::With(ast::WithStatement {
        id: application,
        handler: ast::HandlerApplication {
            id: application,
            handler: identifier(handler),
            type_arguments: Vec::new(),
            arguments: Vec::new(),
            span: span(),
        },
        span: span(),
    })
}

#[test]
fn self_tail_call_becomes_restart() {
    let mut fixture = Fixture::new();
    let function = fixture.declare_function("sum_to");
    let parameters = vec![
        fixture.parameter_binding(10, 20, "count", Type::Int),
        fixture.parameter_binding(11, 21, "total", Type::Int),
    ];

    let scrutinee = fixture.local(30, 20, "count", Type::Int);
    let zero_pattern = fixture.pattern(31, ast::PatternKind::Integer("0".to_string()), Type::Int);
    let total = fixture.local(32, 21, "total", Type::Int);
    let arm_zero = ast::MatchArm {
        id: node(33),
        patterns: vec![zero_pattern],
        guard: None,
        body: ast::Body::Expression(Box::new(total)),
        span: span(),
    };

    let next_pattern =
        fixture.pattern(40, ast::PatternKind::Binding(identifier("next")), Type::Int);
    let count_name = fixture.local(41, 20, "count", Type::Int);
    let one = fixture.expression(42, ast::ExpressionKind::Integer("1".to_string()), Type::Int);
    let subtract = fixture.expression(
        43,
        ast::ExpressionKind::Binary {
            operator: ast::BinaryOperator::Subtract,
            left: Box::new(count_name),
            right: Box::new(one),
        },
        Type::Int,
    );
    let next_let = let_statement(&mut fixture, 44, next_pattern, subtract, Type::Int);

    let sum_pattern = fixture.pattern(50, ast::PatternKind::Binding(identifier("sum")), Type::Int);
    let total_name = fixture.local(51, 21, "total", Type::Int);
    let count_again = fixture.local(52, 20, "count", Type::Int);
    let add = fixture.expression(
        53,
        ast::ExpressionKind::Binary {
            operator: ast::BinaryOperator::Add,
            left: Box::new(total_name),
            right: Box::new(count_again),
        },
        Type::Int,
    );
    let sum_let = let_statement(&mut fixture, 54, sum_pattern, add, Type::Int);

    let next_argument = fixture.local(60, 40, "next", Type::Int);
    let sum_argument = fixture.local(61, 50, "sum", Type::Int);
    let call = fixture.expression(
        62,
        ast::ExpressionKind::Call {
            callee: ast::Callee::Name(identifier("sum_to")),
            arguments: vec![next_argument, sum_argument],
        },
        Type::Int,
    );
    fixture
        .references
        .insert(node(62), Reference::Definition(function));

    let arm_block = fixture.block(
        70,
        Type::Int,
        vec![next_let, sum_let, return_statement(71, call)],
    );
    let wildcard = fixture.pattern(72, ast::PatternKind::Wildcard, Type::Int);
    let arm_rest = ast::MatchArm {
        id: node(73),
        patterns: vec![wildcard],
        guard: None,
        body: ast::Body::Block(arm_block),
        span: span(),
    };

    let matched = fixture.expression(
        80,
        ast::ExpressionKind::Match {
            scrutinees: vec![scrutinee],
            arms: vec![arm_zero, arm_rest],
        },
        Type::Int,
    );
    let body = fixture.block(90, Type::Int, vec![return_statement(91, matched)]);
    fixture.define_function(function, function_named("sum_to", 1, parameters, body));
    fixture.main = Some(function);
    fixture.environment.functions.insert(
        function,
        FunctionSignature {
            type_parameters: Vec::new(),
            parameters: vec![Type::Int, Type::Int],
            effects: EffectSet::default(),
            result: Type::Int,
            native: false,
        },
    );

    let lowered = super::lower(&fixture.finish());
    let function = find_function(&lowered, "sum_to");
    assert!(function.loops);
    assert!(!function.waits);
    assert!(function.evidence.is_none());
    assert_eq!(function.parameters.len(), 2);
    let arms = match &function.body.statements[0] {
        ir::Statement::Let {
            value: ir::Value::Match { arms },
            ..
        } => arms,
        other => panic!("the body starts with the match, found {other:?}"),
    };
    assert_eq!(arms.len(), 2);
    assert!(
        arms[0]
            .statements
            .iter()
            .any(|statement| matches!(statement, ir::Statement::Check { .. }))
    );
    assert!(
        !arms[1]
            .statements
            .iter()
            .any(|statement| matches!(statement, ir::Statement::Check { .. }))
    );
    assert!(arms[1].statements.iter().any(|statement| matches!(
        statement,
        ir::Statement::Let {
            value: ir::Value::Restart { .. },
            ..
        }
    )));
}

#[test]
fn with_line_records_available_keys_and_provider_key() {
    let mut fixture = Fixture::new();
    let api_error = fixture.record_type("ApiError", vec![("message", Type::String)]);
    let fail = fixture.add_effect("Fail", STD_CORE, Vec::new());
    let log = fixture.add_effect("Log", STD_CORE, Vec::new());
    let api_error_type = Type::Named {
        definition: api_error,
        arguments: Vec::new(),
    };
    let fail_instance = EffectInstance {
        effect: fail,
        arguments: vec![TypeArgument::Type(api_error_type)],
    };
    let log_instance = EffectInstance {
        effect: log,
        arguments: Vec::new(),
    };

    let handler = fixture.add_handler(ast::HandlerDeclaration {
        id: node(200),
        name: identifier("fail_to_result"),
        type_parameters: Vec::new(),
        parameters: Vec::new(),
        needs: None,
        effect: ast::EffectReference {
            name: identifier("Fail"),
            arguments: Vec::new(),
            span: span(),
        },
        body: Some(ast::HandlerBody {
            setup: Vec::new(),
            operations: Vec::new(),
            finally: None,
        }),
        span: span(),
    });
    fixture.environment.handlers.insert(
        handler,
        HandlerSignature {
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            effects: EffectSet::default(),
            provides: fail_instance.clone(),
            native: false,
            aborts: true,
            has_finally: false,
            abort_type: None,
        },
    );

    let main = fixture.declare_function("main");
    let application = node(210);
    fixture.provides.insert(
        application,
        Provide {
            handler,
            instance: Some(fail_instance),
            available: Some(vec![log_instance]),
        },
    );
    let unit = fixture.expression(214, ast::ExpressionKind::Unit, Type::Unit);
    let body = fixture.block(
        220,
        Type::Unit,
        vec![
            with_line(application, "fail_to_result"),
            expression_statement(212, unit),
        ],
    );
    fixture.define_function(main, function_named("main", 201, Vec::new(), body));
    fixture.main = Some(main);
    fixture.environment.functions.insert(
        main,
        FunctionSignature {
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            effects: EffectSet::default(),
            result: Type::Unit,
            native: false,
        },
    );

    let lowered = super::lower(&fixture.finish());
    let main = find_function(&lowered, "main");
    assert!(main.waits);
    assert!(main.evidence.is_some());
    let ir::Value::Provide {
        evidence,
        handler,
        available,
        ..
    } = find_provide(&main.body)
    else {
        panic!("expected a provide")
    };
    assert!(evidence.is_some());
    assert!(handler.aborts);
    assert!(!handler.has_finally);
    assert_eq!(
        handler.key.parts,
        vec![KeyPart::Text(format!("Fail<ApiError#{}>", api_error.0))]
    );
    assert_eq!(
        available
            .as_ref()
            .map(|keys| keys.iter().map(|key| key.parts.clone()).collect::<Vec<_>>()),
        Some(vec![vec![KeyPart::Text("Log".to_string())]])
    );
    assert!(matches!(handler.handler, ir::HandlerReference::Declared(_)));
}

#[test]
fn generic_witness_routes_the_fail_key() {
    let mut fixture = Fixture::new();
    let fail = fixture.add_effect("Fail", STD_CORE, Vec::new());
    let handler = fixture.add_handler(ast::HandlerDeclaration {
        id: node(300),
        name: identifier("fail_to_result"),
        type_parameters: Vec::new(),
        parameters: Vec::new(),
        needs: None,
        effect: ast::EffectReference {
            name: identifier("Fail"),
            arguments: Vec::new(),
            span: span(),
        },
        body: Some(ast::HandlerBody {
            setup: Vec::new(),
            operations: Vec::new(),
            finally: None,
        }),
        span: span(),
    });
    let attempt = fixture.declare_function("attempt");
    let value_parameter = fixture.add_type_parameter("T", Constraint::None, attempt);
    let error_parameter = fixture.add_type_parameter("E", Constraint::None, attempt);
    let effect_parameter = fixture.add_type_parameter("R", Constraint::Effects, attempt);
    fixture.key_relevant.insert(error_parameter);
    let fail_instance = EffectInstance {
        effect: fail,
        arguments: vec![TypeArgument::Type(Type::Parameter(error_parameter))],
    };
    fixture.environment.handlers.insert(
        handler,
        HandlerSignature {
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            effects: EffectSet::default(),
            provides: fail_instance.clone(),
            native: false,
            aborts: true,
            has_finally: false,
            abort_type: None,
        },
    );

    let application = node(310);
    fixture.provides.insert(
        application,
        Provide {
            handler,
            instance: Some(fail_instance.clone()),
            available: None,
        },
    );
    fixture.instantiations.insert(
        application,
        vec![TypeArgument::Type(Type::Parameter(error_parameter))],
    );
    let unit = fixture.expression(314, ast::ExpressionKind::Unit, Type::Unit);
    let body = fixture.block(
        320,
        Type::Unit,
        vec![
            with_line(application, "fail_to_result"),
            expression_statement(312, unit),
        ],
    );
    fixture.define_function(attempt, function_named("attempt", 301, Vec::new(), body));
    fixture.main = Some(attempt);
    fixture.environment.functions.insert(
        attempt,
        FunctionSignature {
            type_parameters: vec![value_parameter, error_parameter, effect_parameter],
            parameters: Vec::new(),
            effects: EffectSet {
                instances: vec![fail_instance],
                variables: vec![crate::check::types::EffectVariable::Parameter(
                    effect_parameter,
                )],
            },
            result: Type::Unit,
            native: false,
        },
    );

    let lowered = super::lower(&fixture.finish());
    let function = find_function(&lowered, "attempt");
    assert!(function.waits);
    assert_eq!(function.witnesses.len(), 1);
    let witness = &function.witnesses[0];
    assert_eq!(witness.name, "type_E");
    let ir::Value::Provide {
        handler, available, ..
    } = find_provide(&function.body)
    else {
        panic!("expected a provide")
    };
    assert_eq!(
        handler.key.parts,
        vec![
            KeyPart::Text("Fail<".to_string()),
            KeyPart::TypeName(witness.id),
            KeyPart::Text(">".to_string())
        ]
    );
    assert_eq!(*available, None);
}

#[test]
fn task_join_becomes_all_over_the_actions() {
    let mut fixture = Fixture::new();
    let api_error = fixture.record_type("ApiError", vec![("message", Type::String)]);
    let fail = fixture.add_effect("Fail", STD_CORE, Vec::new());
    let task = fixture.add_effect("Task", STD_TASK, Vec::new());
    let api_error_type = Type::Named {
        definition: api_error,
        arguments: Vec::new(),
    };
    let fail_instance = EffectInstance {
        effect: fail,
        arguments: vec![TypeArgument::Type(api_error_type)],
    };
    let task_instance = EffectInstance {
        effect: task,
        arguments: Vec::new(),
    };
    let function_type = |result: Type| {
        Type::Function(Box::new(FunctionType {
            parameters: Vec::new(),
            effects: EffectSet {
                instances: vec![fail_instance.clone()],
                variables: Vec::new(),
            },
            result,
        }))
    };
    let user_type = function_type(Type::Int);
    let orders_type = function_type(Type::String);
    let results_type = Type::AnonymousRecord(vec![
        ("user".to_string(), Type::Int),
        ("orders".to_string(), Type::String),
    ]);

    let main = fixture.declare_function("main");
    let parameters = vec![
        fixture.parameter_binding(400, 410, "user_action", user_type.clone()),
        fixture.parameter_binding(401, 411, "orders_action", orders_type.clone()),
    ];
    let user = fixture.local(420, 410, "user_action", user_type.clone());
    let orders = fixture.local(421, 411, "orders_action", orders_type.clone());
    let record = fixture.expression(
        430,
        ast::ExpressionKind::Record {
            name: None,
            fields: vec![
                ast::FieldInitializer::Field {
                    name: identifier("user"),
                    value: user,
                },
                ast::FieldInitializer::Field {
                    name: identifier("orders"),
                    value: orders,
                },
            ],
        },
        results_type.clone(),
    );
    let call = fixture.expression(
        440,
        ast::ExpressionKind::Call {
            callee: ast::Callee::Qualified {
                namespace: identifier("Task"),
                type_arguments: Vec::new(),
                name: identifier("join"),
            },
            arguments: vec![record],
        },
        results_type.clone(),
    );
    fixture.references.insert(node(440), Reference::TaskJoin);
    let body = fixture.block(450, results_type.clone(), vec![return_statement(451, call)]);
    fixture.define_function(main, function_named("main", 402, parameters, body));
    fixture.main = Some(main);
    fixture.environment.functions.insert(
        main,
        FunctionSignature {
            type_parameters: Vec::new(),
            parameters: vec![user_type, orders_type],
            effects: EffectSet {
                instances: vec![task_instance],
                variables: Vec::new(),
            },
            result: results_type,
            native: false,
        },
    );

    let lowered = super::lower(&fixture.finish());
    let main = find_function(&lowered, "main");
    assert!(main.waits);
    let statements = &main.body.statements;
    assert!(matches!(
        &statements[0],
        ir::Statement::Let {
            local,
            value: ir::Value::Array { .. },
        } if local.name == "actions"
    ));
    match &statements[1] {
        ir::Statement::Let {
            local,
            value:
                ir::Value::Perform {
                    key,
                    operation,
                    passes_evidence,
                    witnesses,
                    ..
                },
        } => {
            assert_eq!(local.name, "results");
            assert_eq!(key.parts, vec![KeyPart::Text("Task".to_string())]);
            assert_eq!(operation, "all");
            assert!(*passes_evidence);
            assert_eq!(
                witnesses,
                &vec![ir::Witness::TypeName(ir::Key {
                    parts: vec![KeyPart::Text(format!("ApiError#{}", api_error.0))]
                })]
            );
        }
        other => panic!("expected the Task.all perform, found {other:?}"),
    }
    assert!(matches!(
        &statements[2],
        ir::Statement::Let {
            local,
            value: ir::Value::ArrayElement { index: 0, .. },
        } if local.name == "user"
    ));
    assert!(matches!(
        &statements[3],
        ir::Statement::Let {
            local,
            value: ir::Value::ArrayElement { index: 1, .. },
        } if local.name == "orders"
    ));
    match &statements[4] {
        ir::Statement::Let {
            local,
            value: ir::Value::Record { fields },
        } => {
            assert_eq!(local.name, "loaded");
            assert_eq!(
                fields
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>(),
                vec!["user", "orders"]
            );
        }
        other => panic!("expected the joined record, found {other:?}"),
    }
}

#[test]
fn machine_transition_holds_then() {
    let mut fixture = Fixture::new();
    let machine_effect = fixture.add_effect("Machine", STD_MACHINE, Vec::new());
    let machine_instance = EffectInstance {
        effect: machine_effect,
        arguments: vec![TypeArgument::Type(Type::Int), TypeArgument::Type(Type::Int)],
    };

    let state_pattern = fixture.pattern(
        500,
        ast::PatternKind::Binding(identifier("state")),
        Type::Int,
    );
    let event_pattern = fixture.pattern(
        501,
        ast::PatternKind::Binding(identifier("event")),
        Type::Int,
    );
    let state = fixture.local(510, 500, "state", Type::Int);
    let event = fixture.local(511, 501, "event", Type::Int);
    let then = fixture.expression(
        520,
        ast::ExpressionKind::Then {
            state: Box::new(state),
            action: Box::new(event),
        },
        Type::Int,
    );
    let initial_value = fixture.expression(
        530,
        ast::ExpressionKind::Integer("0".to_string()),
        Type::Int,
    );
    let transition_body = fixture.block(540, Type::Int, vec![return_statement(541, then)]);
    let initial_body = fixture.block(552, Type::Int, vec![return_statement(553, initial_value)]);
    let machine = fixture.add_machine(ast::MachineDeclaration {
        id: node(550),
        name: identifier("counter"),
        type_parameters: Vec::new(),
        parameters: Vec::new(),
        needs: None,
        machine: ast::EffectReference {
            name: identifier("Machine"),
            arguments: Vec::new(),
            span: span(),
        },
        initial: ast::MachineOperation {
            id: node(551),
            name: identifier("initial"),
            parameters: Vec::new(),
            body: initial_body,
            span: span(),
        },
        transition: ast::MachineOperation {
            id: node(554),
            name: identifier("transition"),
            parameters: vec![state_pattern, event_pattern],
            body: transition_body,
            span: span(),
        },
        span: span(),
    });
    fixture.environment.machines.insert(
        machine,
        MachineSignature {
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            effects: EffectSet::default(),
            provides: machine_instance.clone(),
            state: Type::Int,
            event: Type::Int,
            uses_then: true,
        },
    );

    let main = fixture.declare_function("main");
    let application = node(560);
    fixture.provides.insert(
        application,
        Provide {
            handler: machine,
            instance: Some(machine_instance),
            available: Some(Vec::new()),
        },
    );
    let unit = fixture.expression(561, ast::ExpressionKind::Unit, Type::Unit);
    let body = fixture.block(
        570,
        Type::Unit,
        vec![
            with_line(application, "counter"),
            expression_statement(563, unit),
        ],
    );
    fixture.define_function(main, function_named("main", 564, Vec::new(), body));
    fixture.main = Some(main);
    fixture.environment.functions.insert(
        main,
        FunctionSignature {
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            effects: EffectSet::default(),
            result: Type::Unit,
            native: false,
        },
    );

    let lowered = super::lower(&fixture.finish());
    assert_eq!(lowered.machines.len(), 1);
    let machine = &lowered.machines[0];
    assert_eq!(machine.name, "counter");
    assert_eq!(machine.state.name, "state");
    assert_eq!(machine.event.name, "event");
    assert!(
        machine
            .transition
            .statements
            .iter()
            .any(|statement| matches!(
                statement,
                ir::Statement::Let {
                    value: ir::Value::Then { .. },
                    ..
                }
            ))
    );
    let main = find_function(&lowered, "main");
    let ir::Value::Provide { handler, .. } = find_provide(&main.body) else {
        panic!("expected a provide")
    };
    assert!(matches!(handler.handler, ir::HandlerReference::Machine(_)));
    assert!(handler.has_finally);
}

#[test]
fn match_arms_test_tags_and_bind_payloads() {
    let mut fixture = Fixture::new();
    let option = fixture.sum_type(
        "Option",
        vec![
            ("Some", VariantPayloadType::Positional(Type::Int)),
            ("None", VariantPayloadType::None),
        ],
    );
    let some = fixture
        .definitions
        .iter()
        .find(|definition| definition.name == "Some")
        .map(|definition| definition.id)
        .expect("Some is declared");
    let none = fixture
        .definitions
        .iter()
        .find(|definition| definition.name == "None")
        .map(|definition| definition.id)
        .expect("None is declared");
    let option_type = Type::Named {
        definition: option,
        arguments: Vec::new(),
    };

    let function = fixture.declare_function("describe");
    let parameters = vec![fixture.parameter_binding(600, 601, "option", option_type.clone())];
    let scrutinee = fixture.local(610, 601, "option", option_type.clone());
    let payload = fixture.pattern(
        621,
        ast::PatternKind::Binding(identifier("value")),
        Type::Int,
    );
    let some_pattern = fixture.pattern(
        620,
        ast::PatternKind::Constructor {
            name: identifier("Some"),
            payload: ast::PatternPayload::Positional(Box::new(payload)),
        },
        option_type.clone(),
    );
    fixture
        .references
        .insert(node(620), Reference::Definition(some));
    let value = fixture.local(622, 621, "value", Type::Int);
    let arm_some = ast::MatchArm {
        id: node(623),
        patterns: vec![some_pattern],
        guard: None,
        body: ast::Body::Expression(Box::new(value)),
        span: span(),
    };
    let none_pattern = fixture.pattern(
        630,
        ast::PatternKind::Constructor {
            name: identifier("None"),
            payload: ast::PatternPayload::None,
        },
        option_type.clone(),
    );
    fixture
        .references
        .insert(node(630), Reference::Definition(none));
    let zero = fixture.expression(
        631,
        ast::ExpressionKind::Integer("0".to_string()),
        Type::Int,
    );
    let arm_none = ast::MatchArm {
        id: node(632),
        patterns: vec![none_pattern],
        guard: None,
        body: ast::Body::Expression(Box::new(zero)),
        span: span(),
    };
    let matched = fixture.expression(
        640,
        ast::ExpressionKind::Match {
            scrutinees: vec![scrutinee],
            arms: vec![arm_some, arm_none],
        },
        Type::Int,
    );
    let body = fixture.block(650, Type::Int, vec![return_statement(651, matched)]);
    fixture.define_function(function, function_named("describe", 602, parameters, body));
    fixture.main = Some(function);
    fixture.environment.functions.insert(
        function,
        FunctionSignature {
            type_parameters: Vec::new(),
            parameters: vec![option_type],
            effects: EffectSet::default(),
            result: Type::Int,
            native: false,
        },
    );

    let lowered = super::lower(&fixture.finish());
    let function = find_function(&lowered, "describe");
    let arms = match &function.body.statements[0] {
        ir::Statement::Let {
            value: ir::Value::Match { arms },
            ..
        } => arms,
        other => panic!("expected the match, found {other:?}"),
    };
    assert_eq!(arms.len(), 2);
    assert!(arms[0].statements.iter().any(|statement| matches!(
        statement,
        ir::Statement::Let {
            value: ir::Value::HasTag { tag: 0, .. },
            ..
        }
    )));
    assert!(
        arms[0]
            .statements
            .iter()
            .any(|statement| matches!(statement, ir::Statement::Check { .. }))
    );
    assert!(arms[0].statements.iter().any(|statement| matches!(
        statement,
        ir::Statement::Let {
            local,
            value: ir::Value::Field { field, .. },
        } if local.name == "value" && field == "value"
    )));
    assert!(
        !arms[1]
            .statements
            .iter()
            .any(|statement| matches!(statement, ir::Statement::Check { .. }))
    );
    assert!(matches!(arms[1].result, ir::Atom::Int(_)));
}

#[test]
fn equality_and_comparison_follow_the_operand_type() {
    let mut fixture = Fixture::new();
    let money = fixture.record_type("Money", vec![("total", Type::Decimal)]);
    let flag = fixture.sum_type(
        "Flag",
        vec![
            ("On", VariantPayloadType::None),
            ("Off", VariantPayloadType::None),
        ],
    );
    let money_type = Type::Named {
        definition: money,
        arguments: Vec::new(),
    };
    let flag_type = Type::Named {
        definition: flag,
        arguments: Vec::new(),
    };
    let nonzero_type = Type::NonZero(Box::new(Type::Int));

    let function = fixture.declare_function("equalities");
    let parameters = vec![
        fixture.parameter_binding(700, 710, "a", Type::Bool),
        fixture.parameter_binding(701, 711, "b", Type::Int),
        fixture.parameter_binding(702, 712, "c", Type::Decimal),
        fixture.parameter_binding(703, 713, "z", nonzero_type.clone()),
        fixture.parameter_binding(704, 714, "r", money_type.clone()),
        fixture.parameter_binding(705, 715, "s", flag_type.clone()),
    ];

    let operands = [
        (720, 710, "a", Type::Bool),
        (721, 711, "b", Type::Int),
        (722, 712, "c", Type::Decimal),
        (723, 713, "z", nonzero_type.clone()),
        (724, 714, "r", money_type.clone()),
        (725, 715, "s", flag_type.clone()),
    ];
    let mut statements = Vec::new();
    for (index, (id, binder, name, value_type)) in operands.into_iter().enumerate() {
        let left = fixture.local(id * 10, binder, name, value_type.clone());
        let right = fixture.local(id * 10 + 1, binder, name, value_type.clone());
        let value = fixture.expression(
            id * 10 + 2,
            ast::ExpressionKind::Binary {
                operator: ast::BinaryOperator::Equal,
                left: Box::new(left),
                right: Box::new(right),
            },
            Type::Bool,
        );
        let pattern = fixture.pattern(
            id * 10 + 3,
            ast::PatternKind::Binding(identifier("same")),
            Type::Bool,
        );
        statements.push(let_statement(
            &mut fixture,
            7000 + index as u32,
            pattern,
            value,
            Type::Bool,
        ));
    }

    let left = fixture.local(800, 711, "b", Type::Int);
    let right = fixture.local(801, 711, "b", Type::Int);
    let less = fixture.expression(
        802,
        ast::ExpressionKind::Binary {
            operator: ast::BinaryOperator::Less,
            left: Box::new(left),
            right: Box::new(right),
        },
        Type::Bool,
    );
    let pattern = fixture.pattern(
        804,
        ast::PatternKind::Binding(identifier("smaller")),
        Type::Bool,
    );
    statements.push(let_statement(&mut fixture, 803, pattern, less, Type::Bool));

    let left = fixture.local(810, 712, "c", Type::Decimal);
    let right = fixture.local(811, 712, "c", Type::Decimal);
    let less_decimal = fixture.expression(
        812,
        ast::ExpressionKind::Binary {
            operator: ast::BinaryOperator::Less,
            left: Box::new(left),
            right: Box::new(right),
        },
        Type::Bool,
    );
    let pattern = fixture.pattern(
        814,
        ast::PatternKind::Binding(identifier("smaller_decimal")),
        Type::Bool,
    );
    statements.push(let_statement(
        &mut fixture,
        813,
        pattern,
        less_decimal,
        Type::Bool,
    ));

    let unit = fixture.expression(820, ast::ExpressionKind::Unit, Type::Unit);
    statements.push(return_statement(821, unit));
    let body = fixture.block(830, Type::Unit, statements);
    fixture.define_function(
        function,
        function_named("equalities", 706, parameters, body),
    );
    fixture.main = Some(function);
    fixture.environment.functions.insert(
        function,
        FunctionSignature {
            type_parameters: Vec::new(),
            parameters: vec![
                Type::Bool,
                Type::Int,
                Type::Decimal,
                nonzero_type,
                money_type,
                flag_type,
            ],
            effects: EffectSet::default(),
            result: Type::Unit,
            native: false,
        },
    );

    let lowered = super::lower(&fixture.finish());
    let function = find_function(&lowered, "equalities");
    let mut operators = Vec::new();
    for statement in &function.body.statements {
        if let ir::Statement::Let {
            value: ir::Value::Binary { operator, .. },
            ..
        } = statement
        {
            operators.push(*operator);
        }
    }
    assert_eq!(
        operators,
        vec![
            BinaryOperator::Equal(Equality::Primitive),
            BinaryOperator::Equal(Equality::Primitive),
            BinaryOperator::Equal(Equality::Decimal),
            BinaryOperator::Equal(Equality::Primitive),
            BinaryOperator::Equal(Equality::Structural),
            BinaryOperator::Equal(Equality::Tag),
            BinaryOperator::Compare(Comparison::Primitive, ir::Ordering::Less),
            BinaryOperator::Compare(Comparison::Decimal, ir::Ordering::Less),
        ]
    );
    assert_eq!(function.body.result, Atom::Unit);
}

#[test]
fn handler_marks_abort_and_keeps_setup_operations_and_finally() {
    let mut fixture = Fixture::new();
    let fail = fixture.add_effect("Fail", STD_CORE, Vec::new());
    fixture
        .environment
        .effects
        .get_mut(&fail)
        .expect("the effect is declared")
        .operations
        .push(OperationSignature {
            name: "fail".to_string(),
            type_parameters: Vec::new(),
            parameters: vec![Type::Int],
            effects: EffectSet::default(),
            result: Type::Never,
        });
    let fail_instance = EffectInstance {
        effect: fail,
        arguments: vec![TypeArgument::Type(Type::Int)],
    };

    let line_pattern = fixture.pattern(
        902,
        ast::PatternKind::Binding(identifier("line")),
        Type::String,
    );
    let line_value = fixture.expression(
        903,
        ast::ExpressionKind::String(vec![ast::StringPart::Literal("boom".to_string())]),
        Type::String,
    );
    let setup = ast::LetStatement {
        id: node(901),
        pattern: line_pattern,
        annotation: None,
        value: line_value,
        span: span(),
    };
    fixture.types.insert(node(901), Type::String);
    let error_pattern = fixture.pattern(
        911,
        ast::PatternKind::Binding(identifier("error")),
        Type::Int,
    );
    let error = fixture.local(915, 911, "error", Type::Int);
    let abort = fixture.expression(
        914,
        ast::ExpressionKind::Abort(Box::new(error)),
        Type::Never,
    );
    let operation_body = fixture.block(912, Type::Unit, vec![expression_statement(913, abort)]);
    let unit = fixture.expression(922, ast::ExpressionKind::Unit, Type::Unit);
    let finally_body = fixture.block(921, Type::Unit, vec![expression_statement(923, unit)]);

    let handler = fixture.add_handler(ast::HandlerDeclaration {
        id: node(900),
        name: identifier("fail_to_result"),
        type_parameters: Vec::new(),
        parameters: Vec::new(),
        needs: None,
        effect: ast::EffectReference {
            name: identifier("Fail"),
            arguments: Vec::new(),
            span: span(),
        },
        body: Some(ast::HandlerBody {
            setup: vec![setup],
            operations: vec![ast::OperationImplementation {
                id: node(910),
                name: identifier("fail"),
                parameters: vec![error_pattern],
                body: operation_body,
                span: span(),
            }],
            finally: Some(ast::FinallyBlock {
                id: node(920),
                body: finally_body,
                span: span(),
            }),
        }),
        span: span(),
    });
    fixture.environment.handlers.insert(
        handler,
        HandlerSignature {
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            effects: EffectSet::default(),
            provides: fail_instance.clone(),
            native: false,
            aborts: true,
            has_finally: true,
            abort_type: None,
        },
    );

    let main = fixture.declare_function("main");
    let application = node(930);
    fixture.provides.insert(
        application,
        Provide {
            handler,
            instance: Some(fail_instance),
            available: Some(Vec::new()),
        },
    );
    let unit = fixture.expression(931, ast::ExpressionKind::Unit, Type::Unit);
    let body = fixture.block(
        932,
        Type::Unit,
        vec![
            with_line(application, "fail_to_result"),
            expression_statement(933, unit),
        ],
    );
    fixture.define_function(main, function_named("main", 934, Vec::new(), body));
    fixture.main = Some(main);
    fixture.environment.functions.insert(
        main,
        FunctionSignature {
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            effects: EffectSet::default(),
            result: Type::Unit,
            native: false,
        },
    );

    let lowered = super::lower(&fixture.finish());
    assert_eq!(lowered.handlers.len(), 1);
    let handler = &lowered.handlers[0];
    assert_eq!(handler.name, "fail_to_result");
    let marker = handler
        .marker
        .as_ref()
        .expect("an aborting handler has a marker");
    assert_eq!(handler.operations.len(), 1);
    assert_eq!(handler.operations[0].name, "fail");
    assert_eq!(handler.operations[0].parameters[0].name, "error");
    assert!(
        handler.operations[0]
            .body
            .statements
            .iter()
            .any(|statement| matches!(
                statement,
                ir::Statement::Run {
                    value: ir::Value::Abort { marker: used, .. },
                } if *used == marker.id
            ))
    );
    assert!(matches!(
        &handler.setup[0],
        ir::Statement::Let { local, .. } if local.name == "line"
    ));
    assert!(handler.finally.is_some());
}

#[test]
fn with_block_form_nests_providers_in_list_order() {
    let mut fixture = Fixture::new();
    let fail = fixture.add_effect("Fail", STD_CORE, Vec::new());
    let log = fixture.add_effect("Log", STD_CORE, Vec::new());
    let fail_instance = EffectInstance {
        effect: fail,
        arguments: vec![TypeArgument::Type(Type::Int)],
    };
    let log_instance = EffectInstance {
        effect: log,
        arguments: Vec::new(),
    };

    let empty_body = || {
        Some(ast::HandlerBody {
            setup: Vec::new(),
            operations: Vec::new(),
            finally: None,
        })
    };
    let fail_handler = fixture.add_handler(ast::HandlerDeclaration {
        id: node(1000),
        name: identifier("fail_to_result"),
        type_parameters: Vec::new(),
        parameters: Vec::new(),
        needs: None,
        effect: ast::EffectReference {
            name: identifier("Fail"),
            arguments: Vec::new(),
            span: span(),
        },
        body: empty_body(),
        span: span(),
    });
    fixture.environment.handlers.insert(
        fail_handler,
        HandlerSignature {
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            effects: EffectSet::default(),
            provides: fail_instance.clone(),
            native: false,
            aborts: true,
            has_finally: false,
            abort_type: None,
        },
    );
    let log_handler = fixture.add_handler(ast::HandlerDeclaration {
        id: node(1001),
        name: identifier("quiet_log"),
        type_parameters: Vec::new(),
        parameters: Vec::new(),
        needs: None,
        effect: ast::EffectReference {
            name: identifier("Log"),
            arguments: Vec::new(),
            span: span(),
        },
        body: empty_body(),
        span: span(),
    });
    fixture.environment.handlers.insert(
        log_handler,
        HandlerSignature {
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            effects: EffectSet::default(),
            provides: log_instance.clone(),
            native: false,
            aborts: false,
            has_finally: false,
            abort_type: None,
        },
    );

    let main = fixture.declare_function("main");
    let fail_application = node(1010);
    let log_application = node(1011);
    fixture.provides.insert(
        fail_application,
        Provide {
            handler: fail_handler,
            instance: Some(fail_instance),
            available: Some(Vec::new()),
        },
    );
    fixture.provides.insert(
        log_application,
        Provide {
            handler: log_handler,
            instance: Some(log_instance),
            available: Some(vec![EffectInstance {
                effect: fail,
                arguments: vec![TypeArgument::Type(Type::Int)],
            }]),
        },
    );
    let inner_unit = fixture.expression(1020, ast::ExpressionKind::Unit, Type::Unit);
    let with_body = fixture.block(
        1021,
        Type::Unit,
        vec![expression_statement(1022, inner_unit)],
    );
    let application = |id: u32, handler: &str| ast::HandlerApplication {
        id: node(id),
        handler: identifier(handler),
        type_arguments: Vec::new(),
        arguments: Vec::new(),
        span: span(),
    };
    let with = fixture.expression(
        1030,
        ast::ExpressionKind::With {
            handlers: vec![
                application(1010, "fail_to_result"),
                application(1011, "quiet_log"),
            ],
            body: with_body,
        },
        Type::Unit,
    );
    let outer_unit = fixture.expression(1031, ast::ExpressionKind::Unit, Type::Unit);
    let body = fixture.block(
        1032,
        Type::Unit,
        vec![
            expression_statement(1033, with),
            expression_statement(1034, outer_unit),
        ],
    );
    fixture.define_function(main, function_named("main", 1035, Vec::new(), body));
    fixture.main = Some(main);
    fixture.environment.functions.insert(
        main,
        FunctionSignature {
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            effects: EffectSet::default(),
            result: Type::Unit,
            native: false,
        },
    );

    let lowered = super::lower(&fixture.finish());
    let main = find_function(&lowered, "main");
    let outer = match &main.body.statements[0] {
        ir::Statement::Run {
            value:
                ir::Value::Provide {
                    evidence,
                    handler,
                    inner_evidence,
                    available,
                    body,
                },
        } => {
            assert_eq!(
                handler.key.parts,
                vec![KeyPart::Text("Fail<Int>".to_string())]
            );
            assert_eq!(*available, Some(Vec::new()));
            assert!(evidence.is_some());
            let inner = match &body.statements[0] {
                ir::Statement::Let {
                    value:
                        ir::Value::Provide {
                            evidence,
                            handler,
                            available,
                            ..
                        },
                    ..
                } => {
                    assert_eq!(evidence, &Some(inner_evidence.id));
                    assert_eq!(handler.key.parts, vec![KeyPart::Text("Log".to_string())]);
                    assert_eq!(
                        available.as_ref().map(|keys| keys
                            .iter()
                            .map(|key| key.parts.clone())
                            .collect::<Vec<_>>()),
                        Some(vec![vec![KeyPart::Text("Fail<Int>".to_string())]])
                    );
                    true
                }
                other => panic!("expected the inner provide, found {other:?}"),
            };
            assert!(inner);
            true
        }
        other => panic!("expected the outer provide, found {other:?}"),
    };
    assert!(outer);
}
