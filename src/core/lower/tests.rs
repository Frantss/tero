use std::collections::HashMap;

use crate::check::types::{
    CheckedProgram, ConstructorInfo, EffectKey, HandlerKind, ProvideResolution, Type,
};
use crate::core::ir::{
    Atom, EvidenceId, HandlerReference, InterpolationPart, LocalId, Statement, Value,
};
use crate::core::lower::lower;
use crate::span::Span;
use crate::syntax::ast::{
    Binder, Block, Callee, Declaration, EffectReference, Expression, ExpressionKind,
    FunctionDeclaration, HandlerDeclaration, Identifier, LetStatement, MatchArm, NodeId,
    OperationHandler, Parameter, Pattern, PatternKind, PipeStep, Program, ProvideStatement,
    Statement as AstStatement, TextPart, TypeExpression,
};

struct ProgramBuilder {
    next_id: u32,
    checked: CheckedProgram,
}

impl ProgramBuilder {
    fn new() -> Self {
        Self {
            next_id: 0,
            checked: CheckedProgram {
                program: Program {
                    file: "test.tero".to_string(),
                    imports: Vec::new(),
                    declarations: Vec::new(),
                },
                types: HashMap::new(),
                resolved_names: HashMap::new(),
                operations: HashMap::new(),
                provides: HashMap::new(),
                constructors: HashMap::new(),
            },
        }
    }

    fn id(&mut self, value_type: Type) -> NodeId {
        let id = NodeId(self.next_id);
        self.next_id += 1;
        self.checked.types.insert(id, value_type);
        id
    }

    fn identifier(name: &str) -> Identifier {
        Identifier {
            name: name.to_string(),
            span: Span::new(0, 0),
        }
    }

    fn type_expression(name: &str) -> TypeExpression {
        TypeExpression {
            name: Self::identifier(name),
            arguments: Vec::new(),
            span: Span::new(0, 0),
        }
    }

    fn expression(&mut self, value_type: Type, kind: ExpressionKind) -> Expression {
        Expression {
            id: self.id(value_type),
            kind,
            span: Span::new(0, 0),
        }
    }

    fn integer(&mut self, number: i64) -> Expression {
        self.expression(Type::Int, ExpressionKind::Integer(number))
    }

    fn name(&mut self, binder: NodeId, value_type: Type, name: &str) -> Expression {
        let expression = self.expression(value_type, ExpressionKind::Name(name.to_string()));
        self.checked.resolved_names.insert(expression.id, binder);
        expression
    }

    fn parameter(&mut self, name: &str, value_type: Type, type_name: &str) -> Parameter {
        Parameter {
            id: self.id(value_type),
            name: Self::identifier(name),
            parameter_type: Self::type_expression(type_name),
            span: Span::new(0, 0),
        }
    }

    fn let_statement(&mut self, name: &str, value: Expression) -> LetStatement {
        let value_type = self.checked.types[&value.id].clone();
        LetStatement {
            id: self.id(value_type),
            name: Self::identifier(name),
            value,
            span: Span::new(0, 0),
        }
    }

    fn block(&mut self, statements: Vec<AstStatement>, result: Expression) -> Block {
        Block {
            statements,
            result: Box::new(result),
            span: Span::new(0, 0),
        }
    }

    fn function(&mut self, name: &str, parameters: Vec<Parameter>, return_type: &str, body: Block) {
        self.checked
            .program
            .declarations
            .push(Declaration::Function(FunctionDeclaration {
                name: Self::identifier(name),
                parameters,
                needs: Vec::new(),
                return_type: Self::type_expression(return_type),
                body,
                span: Span::new(0, 0),
            }));
    }

    fn pattern(&mut self, value_type: Type, kind: PatternKind) -> Pattern {
        Pattern {
            id: self.id(value_type),
            kind,
            span: Span::new(0, 0),
        }
    }
}

fn shape_constructor(program: &mut ProgramBuilder) {
    program.checked.constructors.insert(
        "Circle".to_string(),
        ConstructorInfo {
            type_name: "Shape".to_string(),
            tag: Some("Circle".to_string()),
            fields: vec!["radius".to_string()],
        },
    );
    program.checked.constructors.insert(
        "Dot".to_string(),
        ConstructorInfo {
            type_name: "Shape".to_string(),
            tag: Some("Dot".to_string()),
            fields: Vec::new(),
        },
    );
}

#[test]
fn lets_calls_and_arithmetic_become_numbered_locals() {
    let mut program = ProgramBuilder::new();
    let amount = program.parameter("amount", Type::Int, "Int");
    let amount_id = amount.id;
    let left = program.name(amount_id, Type::Int, "amount");
    let right = program.integer(2);
    let doubled = program.expression(
        Type::Int,
        ExpressionKind::Binary {
            operator: crate::syntax::ast::BinaryOperator::Multiply,
            left: Box::new(left),
            right: Box::new(right),
        },
    );
    let let_doubled = program.let_statement("doubled", doubled);
    let doubled_id = let_doubled.id;
    let argument = program.name(doubled_id, Type::Int, "doubled");
    let call = program.expression(
        Type::Int,
        ExpressionKind::Call {
            callee: Callee::Function(ProgramBuilder::identifier("other")),
            arguments: vec![argument],
        },
    );
    let body = program.block(vec![AstStatement::Let(let_doubled)], call);
    program.function("twice", vec![amount], "Int", body);

    let module = lower(&program.checked);

    let function = &module.functions[0];
    assert_eq!(function.name, "twice");
    assert_eq!(function.parameters[0].name, "amount");
    assert_eq!(function.return_type, Type::Int);
    let statements = &function.body.statements;
    assert_eq!(statements.len(), 3);
    let Statement::Let {
        local: product,
        value: Value::Binary { left, right, .. },
    } = &statements[0]
    else {
        panic!("expected a binary value");
    };
    assert_eq!(*left, Atom::Local(function.parameters[0].id));
    assert_eq!(*right, Atom::Integer(2));
    let Statement::Let {
        local: doubled,
        value: Value::Atom(Atom::Local(source)),
    } = &statements[1]
    else {
        panic!("expected the let binding");
    };
    assert_eq!(doubled.name, "doubled");
    assert_eq!(*source, product.id);
    let Statement::Let {
        local: result,
        value:
            Value::Call {
                function: callee,
                evidence,
                arguments,
            },
    } = &statements[2]
    else {
        panic!("expected a call");
    };
    assert_eq!(callee, "other");
    assert_eq!(*evidence, EvidenceId(0));
    assert_eq!(*arguments, vec![Atom::Local(doubled.id)]);
    assert_eq!(function.body.result, Atom::Local(result.id));
}

#[test]
fn pipes_chain_the_previous_result_as_first_argument() {
    let mut program = ProgramBuilder::new();
    let head = program.integer(5);
    let extra = program.integer(3);
    let first_step = PipeStep {
        id: program.id(Type::Int),
        callee: Callee::Function(ProgramBuilder::identifier("double")),
        arguments: Vec::new(),
        span: Span::new(0, 0),
    };
    let second_step = PipeStep {
        id: program.id(Type::Result(Box::new(Type::Int), Box::new(Type::Text))),
        callee: Callee::Constructor(ProgramBuilder::identifier("Ok")),
        arguments: Vec::new(),
        span: Span::new(0, 0),
    };
    let third_step = PipeStep {
        id: program.id(Type::Int),
        callee: Callee::Function(ProgramBuilder::identifier("add")),
        arguments: vec![extra],
        span: Span::new(0, 0),
    };
    program.checked.constructors.insert(
        "Ok".to_string(),
        ConstructorInfo {
            type_name: "Result".to_string(),
            tag: Some("Ok".to_string()),
            fields: vec!["value".to_string()],
        },
    );
    let pipe = program.expression(
        Type::Int,
        ExpressionKind::Pipe {
            head: Box::new(head),
            steps: vec![first_step, second_step, third_step],
        },
    );
    let unit = program.expression(Type::Unit, ExpressionKind::Unit);
    let body = program.block(vec![AstStatement::Expression(pipe)], unit);
    program.function("main", Vec::new(), "Unit", body);

    let module = lower(&program.checked);

    let statements = &module.functions[0].body.statements;
    assert_eq!(statements.len(), 3);
    let Statement::Let {
        local: first,
        value: Value::Call { arguments, .. },
    } = &statements[0]
    else {
        panic!("expected first call");
    };
    assert_eq!(*arguments, vec![Atom::Integer(5)]);
    let Statement::Let {
        local: wrapped,
        value: Value::Construct { tag, fields },
    } = &statements[1]
    else {
        panic!("expected constructor");
    };
    assert_eq!(tag.as_deref(), Some("Ok"));
    assert_eq!(*fields, vec![("value".to_string(), Atom::Local(first.id))]);
    let Statement::Let {
        value: Value::Call { arguments, .. },
        ..
    } = &statements[2]
    else {
        panic!("expected last call");
    };
    assert_eq!(*arguments, vec![Atom::Local(wrapped.id), Atom::Integer(3)]);
}

#[test]
fn provide_wraps_the_rest_of_the_block_in_new_evidence() {
    let mut program = ProgramBuilder::new();
    let provide_id = program.id(Type::Unit);
    program.checked.provides.insert(
        provide_id,
        ProvideResolution {
            effect: EffectKey {
                effect: "Console".to_string(),
                argument: None,
            },
            handler: HandlerKind::Builtin,
        },
    );
    let provide = ProvideStatement {
        id: provide_id,
        handler: ProgramBuilder::identifier("terminal"),
        type_arguments: Vec::new(),
        arguments: Vec::new(),
        span: Span::new(0, 0),
    };
    let line = program.expression(
        Type::Text,
        ExpressionKind::Text(vec![TextPart::Literal("hello".to_string())]),
    );
    let print_id = program.id(Type::Unit);
    program.checked.operations.insert(
        print_id,
        EffectKey {
            effect: "Console".to_string(),
            argument: None,
        },
    );
    let print = Expression {
        id: print_id,
        kind: ExpressionKind::Call {
            callee: Callee::Operation {
                effect: ProgramBuilder::identifier("Console"),
                operation: ProgramBuilder::identifier("print"),
            },
            arguments: vec![line],
        },
        span: Span::new(0, 0),
    };
    let body = program.block(vec![AstStatement::Provide(provide)], print);
    program.function("main", Vec::new(), "Unit", body);

    let module = lower(&program.checked);

    let function = &module.functions[0];
    assert_eq!(function.body.statements.len(), 1);
    let Statement::Let {
        local,
        value:
            Value::Provide {
                evidence,
                effect,
                handler,
                inner_evidence,
                body,
                ..
            },
    } = &function.body.statements[0]
    else {
        panic!("expected a provide");
    };
    assert_eq!(*evidence, EvidenceId(0));
    assert_eq!(*inner_evidence, EvidenceId(1));
    assert_eq!(effect, "Console");
    assert_eq!(*handler, HandlerReference::Builtin("terminal".to_string()));
    assert_eq!(function.body.result, Atom::Local(local.id));
    let Statement::Let {
        value:
            Value::Perform {
                evidence,
                effect,
                operation,
                arguments,
            },
        ..
    } = &body.statements[0]
    else {
        panic!("expected a perform");
    };
    assert_eq!(*evidence, EvidenceId(1));
    assert_eq!(effect, "Console");
    assert_eq!(operation, "print");
    assert_eq!(*arguments, vec![Atom::Text("hello".to_string())]);
}

#[test]
fn match_arms_check_tags_bind_fields_and_guards() {
    let mut program = ProgramBuilder::new();
    shape_constructor(&mut program);
    let shape = program.parameter("shape", Type::Named("Shape".to_string()), "Shape");
    let shape_id = shape.id;
    let scrutinee = program.name(shape_id, Type::Named("Shape".to_string()), "shape");
    let radius_pattern = program.pattern(Type::Int, PatternKind::Binding("radius".to_string()));
    let radius_id = radius_pattern.id;
    let circle_pattern = program.pattern(
        Type::Named("Shape".to_string()),
        PatternKind::Constructor {
            constructor: ProgramBuilder::identifier("Circle"),
            fields: vec![crate::syntax::ast::FieldPattern {
                name: ProgramBuilder::identifier("radius"),
                pattern: radius_pattern,
            }],
            rest: false,
        },
    );
    let radius = program.name(radius_id, Type::Int, "radius");
    let limit = program.integer(10);
    let guard = program.expression(
        Type::Bool,
        ExpressionKind::Binary {
            operator: crate::syntax::ast::BinaryOperator::Greater,
            left: Box::new(radius),
            right: Box::new(limit),
        },
    );
    let big = program.expression(
        Type::Text,
        ExpressionKind::Text(vec![TextPart::Literal("big".to_string())]),
    );
    let dot_pattern = program.pattern(
        Type::Named("Shape".to_string()),
        PatternKind::Constructor {
            constructor: ProgramBuilder::identifier("Dot"),
            fields: Vec::new(),
            rest: false,
        },
    );
    let dot = program.expression(
        Type::Text,
        ExpressionKind::Text(vec![TextPart::Literal("dot".to_string())]),
    );
    let matched = program.expression(
        Type::Text,
        ExpressionKind::Match {
            scrutinee: Box::new(scrutinee),
            arms: vec![
                MatchArm {
                    pattern: circle_pattern,
                    guard: Some(guard),
                    body: big,
                    span: Span::new(0, 0),
                },
                MatchArm {
                    pattern: dot_pattern,
                    guard: None,
                    body: dot,
                    span: Span::new(0, 0),
                },
            ],
        },
    );
    let body = program.block(Vec::new(), matched);
    program.function("label", vec![shape], "Text", body);

    let module = lower(&program.checked);

    let function = &module.functions[0];
    let Statement::Let {
        value: Value::Match { arms },
        ..
    } = &function.body.statements[0]
    else {
        panic!("expected a match");
    };
    let shape_atom = Atom::Local(function.parameters[0].id);
    let circle = &arms[0].statements;
    let Statement::Let {
        local: tag_test,
        value: Value::HasTag { value, tag },
    } = &circle[0]
    else {
        panic!("expected a tag test");
    };
    assert_eq!(*value, shape_atom);
    assert_eq!(tag, "Circle");
    assert_eq!(
        circle[1],
        Statement::Check {
            condition: Atom::Local(tag_test.id)
        }
    );
    let Statement::Let {
        local: radius_local,
        value: Value::Field { field, .. },
    } = &circle[2]
    else {
        panic!("expected the bound field");
    };
    assert_eq!(radius_local.name, "radius");
    assert_eq!(field, "radius");
    let Statement::Let {
        local: guard_local,
        value: Value::Binary { left, .. },
    } = &circle[3]
    else {
        panic!("expected the guard");
    };
    assert_eq!(*left, Atom::Local(radius_local.id));
    assert_eq!(
        circle[4],
        Statement::Check {
            condition: Atom::Local(guard_local.id)
        }
    );
    assert_eq!(arms[0].result, Atom::Text("big".to_string()));
    assert_eq!(arms[1].statements.len(), 2);
    assert_eq!(arms[1].result, Atom::Text("dot".to_string()));
}

#[test]
fn interpolation_types_each_part() {
    let mut program = ProgramBuilder::new();
    let count = program.parameter("count", Type::Int, "Int");
    let count_id = count.id;
    let interpolated = program.name(count_id, Type::Int, "count");
    let text = program.expression(
        Type::Text,
        ExpressionKind::Text(vec![
            TextPart::Literal("n=".to_string()),
            TextPart::Interpolation(interpolated),
        ]),
    );
    let body = program.block(Vec::new(), text);
    program.function("describe", vec![count], "Text", body);

    let module = lower(&program.checked);

    let function = &module.functions[0];
    let Statement::Let {
        value: Value::Interpolate { parts },
        ..
    } = &function.body.statements[0]
    else {
        panic!("expected interpolation");
    };
    assert_eq!(
        *parts,
        vec![
            InterpolationPart::Literal("n=".to_string()),
            InterpolationPart::Integer(Atom::Local(LocalId(0))),
        ]
    );
}

#[test]
fn handler_operations_abort_and_keep_the_captured_evidence() {
    let mut program = ProgramBuilder::new();
    let binder = Binder {
        id: program.id(Type::Int),
        name: ProgramBuilder::identifier("value"),
    };
    let binder_id = binder.id;
    let value = program.name(binder_id, Type::Int, "value");
    let abort = program.expression(Type::Never, ExpressionKind::Abort(Box::new(value)));
    let body = program.block(Vec::new(), abort);
    program
        .checked
        .program
        .declarations
        .push(Declaration::Handler(HandlerDeclaration {
            name: ProgramBuilder::identifier("stop_at_first"),
            parameters: Vec::new(),
            needs: Vec::new(),
            effect: EffectReference {
                name: ProgramBuilder::identifier("Search"),
                arguments: Vec::new(),
                span: Span::new(0, 0),
            },
            operations: vec![OperationHandler {
                name: ProgramBuilder::identifier("found"),
                parameters: vec![binder],
                body,
                span: Span::new(0, 0),
            }],
            span: Span::new(0, 0),
        }));

    let module = lower(&program.checked);

    let handler = &module.handlers[0];
    assert_eq!(handler.name, "stop_at_first");
    assert_eq!(handler.evidence, EvidenceId(0));
    let operation = &handler.operations[0];
    assert_eq!(operation.parameters[0].name, "value");
    let Statement::Let {
        value: Value::Abort { value },
        ..
    } = &operation.body.statements[0]
    else {
        panic!("expected an abort");
    };
    assert_eq!(*value, Atom::Local(operation.parameters[0].id));
}
