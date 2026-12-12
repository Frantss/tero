use std::process::{Command, Output};

use crate::check::types::Type;
use crate::core::ir::{
    Atom, Block, EvidenceId, Function, Handler, HandlerOperation, HandlerReference,
    InterpolationPart, Local, LocalId, Module, Statement, Value,
};
use crate::syntax::ast::BinaryOperator;

use super::emit;

fn local(id: u32, name: &str, value_type: Type) -> Local {
    Local {
        id: LocalId(id),
        name: name.to_string(),
        value_type,
    }
}

fn atom(local: &Local) -> Atom {
    Atom::Local(local.id)
}

fn binding(local: &Local, value: Value) -> Statement {
    Statement::Let {
        local: local.clone(),
        value,
    }
}

fn block(statements: Vec<Statement>, result: Atom) -> Block {
    Block { statements, result }
}

fn function(name: &str, parameters: Vec<Local>, return_type: Type, body: Block) -> Function {
    Function {
        name: name.to_string(),
        evidence: EvidenceId(0),
        parameters,
        return_type,
        body,
    }
}

fn main_function(body: Block) -> Function {
    function("main", Vec::new(), Type::Unit, body)
}

fn module(functions: Vec<Function>, handlers: Vec<Handler>) -> Module {
    Module {
        functions,
        handlers,
    }
}

fn print(evidence: u32, line: Atom, printed: &Local) -> Statement {
    binding(
        printed,
        Value::Perform {
            evidence: EvidenceId(evidence),
            effect: "Console".to_string(),
            operation: "print".to_string(),
            arguments: vec![line],
        },
    )
}

fn terminal_provide(provided: &Local, body: Block) -> Statement {
    binding(
        provided,
        Value::Provide {
            evidence: EvidenceId(0),
            effect: "Console".to_string(),
            handler: HandlerReference::Builtin("terminal".to_string()),
            arguments: Vec::new(),
            inner_evidence: EvidenceId(1),
            body,
        },
    )
}

fn run_with_bun(javascript: &str) -> Output {
    Command::new("bun")
        .arg("-e")
        .arg(javascript)
        .output()
        .expect("bun must be installed to run the emitter tests")
}

fn printed_lines(module: &Module) -> String {
    let output = run_with_bun(&emit(module));
    assert!(
        output.status.success(),
        "bun failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("stdout is utf-8")
}

fn hello_module() -> Module {
    let printed = local(2, "printed", Type::Unit);
    let provided = local(1, "provided", Type::Unit);
    let body = block(
        vec![print(1, Atom::Text("hello".to_string()), &printed)],
        atom(&printed),
    );
    module(
        vec![main_function(block(
            vec![terminal_provide(&provided, body)],
            atom(&provided),
        ))],
        Vec::new(),
    )
}

#[test]
fn runs_hello_through_the_terminal_handler() {
    assert_eq!(printed_lines(&hello_module()), "hello\n");
}

#[test]
fn emits_runtime_then_functions_then_the_entry_call() {
    let javascript = emit(&hello_module());
    assert!(javascript.starts_with("const runtime = "));
    assert!(javascript.ends_with("runtime.run($function_main);\n"));
}

#[test]
fn emits_functions_with_leading_evidence_and_named_locals() {
    let count = local(1, "count", Type::Int);
    let doubled = local(2, "doubled", Type::Int);
    let double = function(
        "double",
        vec![count.clone()],
        Type::Int,
        block(
            vec![binding(
                &doubled,
                Value::Binary {
                    operator: BinaryOperator::Multiply,
                    left: atom(&count),
                    right: Atom::Integer(2),
                },
            )],
            atom(&doubled),
        ),
    );
    let javascript = emit(&module(vec![double], Vec::new()));
    assert!(javascript.contains(
        "function $function_double($evidence0, count$1) {\n  const doubled$2 = count$1 * 2;\n  return doubled$2;\n}\n"
    ));
}

#[test]
fn emits_provide_with_marker_extended_evidence_and_abort_catch() {
    let result = local(1, "result", Type::Unit);
    let body = block(Vec::new(), Atom::Unit);
    let javascript = emit(&module(
        vec![main_function(block(
            vec![terminal_provide(&result, body)],
            atom(&result),
        ))],
        Vec::new(),
    ));
    let expected = [
        "  let result$1;",
        "  {",
        "    const $marker1 = runtime.newMarker();",
        "    const $evidence1 = runtime.extend($evidence0, \"Console\", runtime.handlers.terminal($evidence0, $marker1));",
        "    try {",
        "      result$1 = undefined;",
        "    } catch ($error) {",
        "      result$1 = runtime.catchAbort($error, $marker1);",
        "    }",
        "  }",
        "  return result$1;",
    ]
    .join("\n");
    assert!(javascript.contains(&expected), "{javascript}");
}

#[test]
fn emits_match_arms_with_labels_and_failed_check_breaks() {
    let subject = local(1, "subject", Type::Int);
    let is_zero = local(2, "is_zero", Type::Bool);
    let result = local(3, "result", Type::Text);
    let check_zero = binding(
        &is_zero,
        Value::Binary {
            operator: BinaryOperator::Equal,
            left: atom(&subject),
            right: Atom::Integer(0),
        },
    );
    let describe = function(
        "describe",
        vec![subject.clone()],
        Type::Text,
        block(
            vec![binding(
                &result,
                Value::Match {
                    arms: vec![
                        block(
                            vec![
                                check_zero,
                                Statement::Check {
                                    condition: atom(&is_zero),
                                },
                            ],
                            Atom::Text("zero".to_string()),
                        ),
                        block(Vec::new(), Atom::Text("other".to_string())),
                    ],
                },
            )],
            atom(&result),
        ),
    );
    let javascript = emit(&module(vec![describe], Vec::new()));
    let expected = [
        "  let result$3;",
        "  $match1: {",
        "    $arm2: {",
        "      const is_zero$2 = runtime.equals(subject$1, 0);",
        "      if (!is_zero$2) break $arm2;",
        "      result$3 = \"zero\";",
        "      break $match1;",
        "    }",
        "    $arm3: {",
        "      result$3 = \"other\";",
        "      break $match1;",
        "    }",
        "    runtime.unreachable();",
        "  }",
    ]
    .join("\n");
    assert!(javascript.contains(&expected), "{javascript}");
}

#[test]
fn emits_handlers_as_factories_over_captured_evidence() {
    let prefix = local(1, "prefix", Type::Text);
    let line = local(2, "line", Type::Text);
    let text = local(3, "text", Type::Text);
    let printed = local(4, "printed", Type::Unit);
    let prefixed = Handler {
        name: "prefixed".to_string(),
        evidence: EvidenceId(0),
        parameters: vec![prefix.clone()],
        operations: vec![HandlerOperation {
            name: "print".to_string(),
            parameters: vec![line.clone()],
            body: block(
                vec![
                    binding(
                        &text,
                        Value::Interpolate {
                            parts: vec![
                                InterpolationPart::Text(atom(&prefix)),
                                InterpolationPart::Literal(": ".to_string()),
                                InterpolationPart::Text(atom(&line)),
                            ],
                        },
                    ),
                    print(0, atom(&text), &printed),
                ],
                atom(&printed),
            ),
        }],
    };
    let javascript = emit(&module(Vec::new(), vec![prefixed]));
    let expected = [
        "function $handler_prefixed($evidence0, $abort, prefix$1) {",
        "  return {",
        "    print: (line$2) => {",
        "      const text$3 = prefix$1 + \": \" + line$2;",
        "      const printed$4 = $evidence0[\"Console\"].print(text$3);",
        "      return printed$4;",
        "    },",
        "  };",
        "}",
    ]
    .join("\n");
    assert!(javascript.contains(&expected), "{javascript}");
}

#[test]
fn a_declared_handler_delegates_to_the_next_outer_handler() {
    let prefix = Atom::Text("log".to_string());
    let line = local(2, "line", Type::Text);
    let text = local(3, "text", Type::Text);
    let forwarded = local(4, "forwarded", Type::Unit);
    let prefixed = Handler {
        name: "prefixed".to_string(),
        evidence: EvidenceId(0),
        parameters: vec![local(1, "prefix", Type::Text)],
        operations: vec![HandlerOperation {
            name: "print".to_string(),
            parameters: vec![line.clone()],
            body: block(
                vec![
                    binding(
                        &text,
                        Value::Interpolate {
                            parts: vec![
                                InterpolationPart::Text(Atom::Local(LocalId(1))),
                                InterpolationPart::Literal(": ".to_string()),
                                InterpolationPart::Text(atom(&line)),
                            ],
                        },
                    ),
                    print(0, atom(&text), &forwarded),
                ],
                atom(&forwarded),
            ),
        }],
    };
    let inner_printed = local(7, "inner_printed", Type::Unit);
    let outer_provided = local(5, "outer_provided", Type::Unit);
    let inner_provided = local(6, "inner_provided", Type::Unit);
    let inner_body = block(
        vec![print(2, Atom::Text("hi".to_string()), &inner_printed)],
        atom(&inner_printed),
    );
    let outer_body = block(
        vec![binding(
            &inner_provided,
            Value::Provide {
                evidence: EvidenceId(1),
                effect: "Console".to_string(),
                handler: HandlerReference::Declared("prefixed".to_string()),
                arguments: vec![prefix],
                inner_evidence: EvidenceId(2),
                body: inner_body,
            },
        )],
        atom(&inner_provided),
    );
    let main = main_function(block(
        vec![terminal_provide(&outer_provided, outer_body)],
        atom(&outer_provided),
    ));
    assert_eq!(
        printed_lines(&module(vec![main], vec![prefixed])),
        "log: hi\n"
    );
}

#[test]
fn abort_inside_a_handler_becomes_the_result_of_the_providing_block() {
    let error = local(1, "error", Type::Text);
    let aborted = local(2, "aborted", Type::Never);
    let give_up = Handler {
        name: "give_up".to_string(),
        evidence: EvidenceId(0),
        parameters: Vec::new(),
        operations: vec![HandlerOperation {
            name: "fail".to_string(),
            parameters: vec![error],
            body: block(
                vec![binding(
                    &aborted,
                    Value::Abort {
                        value: Atom::Text("gave up".to_string()),
                    },
                )],
                atom(&aborted),
            ),
        }],
    };
    let never_returned = local(4, "never_returned", Type::Never);
    let skipped = local(5, "skipped", Type::Unit);
    let outcome = local(6, "outcome", Type::Text);
    let printed = local(7, "printed", Type::Unit);
    let failing_body = block(
        vec![
            binding(
                &never_returned,
                Value::Perform {
                    evidence: EvidenceId(2),
                    effect: "Fail<Text>".to_string(),
                    operation: "fail".to_string(),
                    arguments: vec![Atom::Text("boom".to_string())],
                },
            ),
            print(2, Atom::Text("not reached".to_string()), &skipped),
        ],
        Atom::Text("normal".to_string()),
    );
    let terminal_body = block(
        vec![
            binding(
                &outcome,
                Value::Provide {
                    evidence: EvidenceId(1),
                    effect: "Fail<Text>".to_string(),
                    handler: HandlerReference::Declared("give_up".to_string()),
                    arguments: Vec::new(),
                    inner_evidence: EvidenceId(2),
                    body: failing_body,
                },
            ),
            print(1, atom(&outcome), &printed),
        ],
        atom(&printed),
    );
    let provided = local(3, "provided", Type::Unit);
    let main = main_function(block(
        vec![terminal_provide(&provided, terminal_body)],
        atom(&provided),
    ));
    assert_eq!(
        printed_lines(&module(vec![main], vec![give_up])),
        "gave up\n"
    );
}

#[test]
fn fail_to_result_turns_a_failure_into_err_and_success_into_ok() {
    let value = local(1, "value", Type::Int);
    let too_big = local(2, "too_big", Type::Bool);
    let checked = local(3, "checked", Type::Int);
    let failure = local(4, "failure", Type::Never);
    let check_function = function(
        "check",
        vec![value.clone()],
        Type::Int,
        block(
            vec![
                binding(
                    &too_big,
                    Value::Binary {
                        operator: BinaryOperator::Greater,
                        left: atom(&value),
                        right: Atom::Integer(10),
                    },
                ),
                binding(
                    &checked,
                    Value::Match {
                        arms: vec![
                            block(
                                vec![
                                    Statement::Check {
                                        condition: atom(&too_big),
                                    },
                                    binding(
                                        &failure,
                                        Value::Perform {
                                            evidence: EvidenceId(0),
                                            effect: "Fail<Int>".to_string(),
                                            operation: "fail".to_string(),
                                            arguments: vec![atom(&value)],
                                        },
                                    ),
                                ],
                                atom(&failure),
                            ),
                            block(Vec::new(), atom(&value)),
                        ],
                    },
                ),
            ],
            atom(&checked),
        ),
    );

    let number = local(10, "number", Type::Int);
    let call = local(11, "call", Type::Int);
    let success = local(
        12,
        "success",
        Type::Result(Box::new(Type::Int), Box::new(Type::Int)),
    );
    let result_type = Type::Result(Box::new(Type::Int), Box::new(Type::Int));
    let outcome = local(13, "outcome", result_type.clone());
    let is_ok = local(14, "is_ok", Type::Bool);
    let ok_value = local(15, "ok_value", Type::Int);
    let ok_text = local(16, "ok_text", Type::Text);
    let err_value = local(17, "err_value", Type::Int);
    let err_text = local(18, "err_text", Type::Text);
    let summary = local(19, "summary", Type::Text);
    let describe_outcome = function(
        "summarise",
        vec![number.clone()],
        Type::Text,
        block(
            vec![
                binding(
                    &outcome,
                    Value::Provide {
                        evidence: EvidenceId(0),
                        effect: "Fail<Int>".to_string(),
                        handler: HandlerReference::Builtin("fail_to_result".to_string()),
                        arguments: Vec::new(),
                        inner_evidence: EvidenceId(1),
                        body: block(
                            vec![
                                binding(
                                    &call,
                                    Value::Call {
                                        function: "check".to_string(),
                                        evidence: EvidenceId(1),
                                        arguments: vec![atom(&number)],
                                    },
                                ),
                                binding(
                                    &success,
                                    Value::Construct {
                                        tag: Some("Ok".to_string()),
                                        fields: vec![("value".to_string(), atom(&call))],
                                    },
                                ),
                            ],
                            atom(&success),
                        ),
                    },
                ),
                binding(
                    &summary,
                    Value::Match {
                        arms: vec![
                            block(
                                vec![
                                    binding(
                                        &is_ok,
                                        Value::HasTag {
                                            value: atom(&outcome),
                                            tag: "Ok".to_string(),
                                        },
                                    ),
                                    Statement::Check {
                                        condition: atom(&is_ok),
                                    },
                                    binding(
                                        &ok_value,
                                        Value::Field {
                                            record: atom(&outcome),
                                            field: "value".to_string(),
                                        },
                                    ),
                                    binding(
                                        &ok_text,
                                        Value::Interpolate {
                                            parts: vec![
                                                InterpolationPart::Literal("ok ".to_string()),
                                                InterpolationPart::Integer(atom(&ok_value)),
                                            ],
                                        },
                                    ),
                                ],
                                atom(&ok_text),
                            ),
                            block(
                                vec![
                                    binding(
                                        &err_value,
                                        Value::Field {
                                            record: atom(&outcome),
                                            field: "value".to_string(),
                                        },
                                    ),
                                    binding(
                                        &err_text,
                                        Value::Interpolate {
                                            parts: vec![
                                                InterpolationPart::Literal("failed ".to_string()),
                                                InterpolationPart::Integer(atom(&err_value)),
                                            ],
                                        },
                                    ),
                                ],
                                atom(&err_text),
                            ),
                        ],
                    },
                ),
            ],
            atom(&summary),
        ),
    );

    let small = local(30, "small", Type::Text);
    let large = local(31, "large", Type::Text);
    let printed_small = local(32, "printed_small", Type::Unit);
    let printed_large = local(33, "printed_large", Type::Unit);
    let provided = local(34, "provided", Type::Unit);
    let terminal_body = block(
        vec![
            binding(
                &small,
                Value::Call {
                    function: "summarise".to_string(),
                    evidence: EvidenceId(1),
                    arguments: vec![Atom::Integer(5)],
                },
            ),
            print(1, atom(&small), &printed_small),
            binding(
                &large,
                Value::Call {
                    function: "summarise".to_string(),
                    evidence: EvidenceId(1),
                    arguments: vec![Atom::Integer(12)],
                },
            ),
            print(1, atom(&large), &printed_large),
        ],
        atom(&printed_large),
    );
    let main = main_function(block(
        vec![terminal_provide(&provided, terminal_body)],
        atom(&provided),
    ));
    assert_eq!(
        printed_lines(&module(
            vec![check_function, describe_outcome, main],
            Vec::new()
        )),
        "ok 5\nfailed 12\n"
    );
}

fn arithmetic_lines(left: i64, right: i64) -> Module {
    let operators = [
        BinaryOperator::Divide,
        BinaryOperator::Remainder,
        BinaryOperator::Add,
        BinaryOperator::Subtract,
        BinaryOperator::Multiply,
        BinaryOperator::Less,
        BinaryOperator::GreaterEqual,
        BinaryOperator::Equal,
    ];
    let mut statements = Vec::new();
    let mut next_id = 100;
    for operator in operators {
        let result = local(next_id, "result", Type::Int);
        let line = local(next_id + 1, "line", Type::Text);
        let printed = local(next_id + 2, "printed", Type::Unit);
        next_id += 3;
        statements.push(binding(
            &result,
            Value::Binary {
                operator,
                left: Atom::Integer(left),
                right: Atom::Integer(right),
            },
        ));
        let part = match operator {
            BinaryOperator::Less | BinaryOperator::GreaterEqual | BinaryOperator::Equal => {
                InterpolationPart::Boolean(atom(&result))
            }
            _ => InterpolationPart::Integer(atom(&result)),
        };
        statements.push(binding(&line, Value::Interpolate { parts: vec![part] }));
        statements.push(print(1, atom(&line), &printed));
    }
    let provided = local(1, "provided", Type::Unit);
    module(
        vec![main_function(block(
            vec![terminal_provide(&provided, block(statements, Atom::Unit))],
            atom(&provided),
        ))],
        Vec::new(),
    )
}

#[test]
fn integer_arithmetic_truncates_toward_zero_and_remainder_follows_the_left_sign() {
    assert_eq!(
        printed_lines(&arithmetic_lines(-7, 2)),
        "-3\n-1\n-5\n-9\n-14\ntrue\nfalse\nfalse\n"
    );
}

#[test]
fn dividing_by_zero_is_a_runtime_error() {
    let output = run_with_bun(&emit(&arithmetic_lines(1, 0)));
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("division by zero"));
}

#[test]
fn equality_compares_records_and_variants_structurally() {
    let first = local(1, "first", Type::Named("Point".to_string()));
    let second = local(2, "second", Type::Named("Point".to_string()));
    let same = local(3, "same", Type::Bool);
    let line = local(4, "line", Type::Text);
    let printed = local(5, "printed", Type::Unit);
    let provided = local(6, "provided", Type::Unit);
    let point = |value: i64| Value::Construct {
        tag: None,
        fields: vec![
            ("x".to_string(), Atom::Integer(value)),
            ("y".to_string(), Atom::Integer(2)),
        ],
    };
    let body = block(
        vec![
            binding(&first, point(1)),
            binding(&second, point(1)),
            binding(
                &same,
                Value::Binary {
                    operator: BinaryOperator::Equal,
                    left: atom(&first),
                    right: atom(&second),
                },
            ),
            binding(
                &line,
                Value::Interpolate {
                    parts: vec![InterpolationPart::Boolean(atom(&same))],
                },
            ),
            print(1, atom(&line), &printed),
        ],
        atom(&printed),
    );
    let main = main_function(block(
        vec![terminal_provide(&provided, body)],
        atom(&provided),
    ));
    assert_eq!(printed_lines(&module(vec![main], Vec::new())), "true\n");
}

#[test]
fn text_with_quotes_braces_and_newlines_survives_emission() {
    let printed = local(2, "printed", Type::Unit);
    let provided = local(1, "provided", Type::Unit);
    let body = block(
        vec![print(
            1,
            Atom::Text("say \"hi\" {x}\\ \n done".to_string()),
            &printed,
        )],
        atom(&printed),
    );
    let main = main_function(block(
        vec![terminal_provide(&provided, body)],
        atom(&provided),
    ));
    assert_eq!(
        printed_lines(&module(vec![main], Vec::new())),
        "say \"hi\" {x}\\ \n done\n"
    );
}

#[test]
fn emission_is_deterministic() {
    assert_eq!(emit(&hello_module()), emit(&hello_module()));
}
