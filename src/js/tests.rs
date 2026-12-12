use std::process::Command;

use crate::check::types::Type;
use crate::core::ir::{
    Atom, BinaryOperator, Block, Callee, Comparator, Comparison, Element, Equality, Function,
    FunctionId, Handler, HandlerApplication, HandlerId, HandlerReference, InterpolationPart, Key,
    KeyPart, Lambda, Local, LocalId, Machine, MachineId, MapPart, Numeric, Ordering, Printer,
    Program, Statement, UnaryOperator, Value, Witness,
};

use super::{emit, runtime_source};

fn slot(id: u32, name: &str) -> Local {
    Local {
        id: LocalId(id),
        name: name.to_string(),
        value_type: Type::Unit,
    }
}

fn atom(local: &Local) -> Atom {
    Atom::Local(local.id)
}

fn key(text: &str) -> Key {
    Key {
        parts: vec![KeyPart::Text(text.to_string())],
    }
}

fn block(result: Atom, statements: Vec<Statement>) -> Block {
    Block { statements, result }
}

fn unit_block(statements: Vec<Statement>) -> Block {
    Block {
        statements,
        result: Atom::Unit,
    }
}

fn letting(local: &Local, value: Value) -> Statement {
    Statement::Let {
        local: local.clone(),
        value,
    }
}

fn running(value: Value) -> Statement {
    Statement::Run { value }
}

fn function(id: u32, name: &str, waits: bool, body: Block) -> Function {
    Function {
        id: FunctionId(id),
        name: name.to_string(),
        waits,
        evidence: None,
        witnesses: Vec::new(),
        parameters: Vec::new(),
        body,
        loops: false,
    }
}

fn waiting_function(
    id: u32,
    name: &str,
    evidence: &Local,
    parameters: Vec<Local>,
    body: Block,
) -> Function {
    Function {
        id: FunctionId(id),
        name: name.to_string(),
        waits: true,
        evidence: Some(evidence.clone()),
        witnesses: Vec::new(),
        parameters,
        body,
        loops: false,
    }
}

fn program(functions: Vec<Function>, entry: u32) -> Program {
    Program {
        functions,
        handlers: Vec::new(),
        machines: Vec::new(),
        entry: FunctionId(entry),
    }
}

fn perform(evidence: &Local, key_text: &str, operation: &str) -> Value {
    Value::Perform {
        evidence: evidence.id,
        key: key(key_text),
        operation: operation.to_string(),
        passes_evidence: false,
        witnesses: Vec::new(),
        arguments: Vec::new(),
    }
}

fn application(handler: HandlerReference, key_text: &str) -> HandlerApplication {
    HandlerApplication {
        handler,
        key: key(key_text),
        witnesses: Vec::new(),
        arguments: Vec::new(),
        aborts: false,
        has_finally: false,
    }
}

fn handler(
    id: u32,
    name: &str,
    marker: Option<Local>,
    operations: Vec<crate::core::ir::Operation>,
    finally: Option<Block>,
) -> Handler {
    Handler {
        id: HandlerId(id),
        name: name.to_string(),
        evidence: slot(100, "evidence"),
        marker,
        witnesses: Vec::new(),
        parameters: Vec::new(),
        setup: Vec::new(),
        operations,
        finally,
    }
}

fn operation(name: &str, parameters: Vec<Local>, body: Block) -> crate::core::ir::Operation {
    crate::core::ir::Operation {
        name: name.to_string(),
        parameters,
        body,
    }
}

#[test]
fn runtime_source_wraps_every_file() {
    let source = runtime_source();
    assert!(source.starts_with("const runtime = (() => {"));
    assert!(source.trim_end().ends_with("})();"));
}

#[test]
fn layout_has_strict_mode_runtime_and_entry_call() {
    let main = function(
        0,
        "main",
        false,
        block(Atom::String("ok".to_string()), Vec::new()),
    );
    let source = emit(&program(vec![main], 0));
    assert!(source.starts_with("\"use strict\";\nconst runtime = (() => {\n"));
    assert!(source.contains("const { run } = runtime;\n"));
    assert!(source.contains("function $f0_main() {\n  return \"ok\";\n}\n"));
    assert!(source.ends_with("run($f0_main, false);\n"));
}

#[test]
fn run_reports_whether_the_entry_waits() {
    let evidence = slot(0, "evidence");
    let main = waiting_function(3, "main", &evidence, Vec::new(), unit_block(Vec::new()));
    let source = emit(&program(vec![main], 0));
    assert!(source.contains("function* $f3_main(evidence$0) {\n}\n"));
    assert!(source.ends_with("run($f3_main, true);\n"));
}

#[test]
fn hoists_natives_decimals_tags_and_closed_witnesses() {
    let items = slot(1, "items");
    let decimal = slot(2, "price");
    let variant = slot(3, "missing");
    let sorted = slot(4, "sorted");
    let body = unit_block(vec![
        letting(
            &decimal,
            Value::Atom(Atom::Decimal {
                coefficient: "1250".to_string(),
                exponent: -2,
            }),
        ),
        letting(
            &variant,
            Value::Variant {
                tag: 1,
                fields: Vec::new(),
            },
        ),
        letting(
            &sorted,
            Value::Call {
                callee: Callee::Native {
                    name: "Array.sort".to_string(),
                    waits: false,
                },
                evidence: None,
                witnesses: vec![
                    Witness::Comparator(Comparator::Fields(vec![
                        ("customer".to_string(), Comparator::String),
                        (
                            "total".to_string(),
                            Comparator::Descending(Box::new(Comparator::Decimal)),
                        ),
                    ])),
                    Witness::Printer(Printer::Int),
                ],
                arguments: vec![atom(&items)],
            },
        ),
    ]);
    let mut main = function(0, "main", false, body);
    main.parameters = vec![items.clone()];
    let source = emit(&program(vec![main], 0));
    assert!(source.contains("const $native_Array_sort = runtime.natives.Array_sort;\n"));
    assert!(source.contains("const $decimal_0 = runtime.decimal(1250n, -2);\n"));
    assert!(source.contains("const $tag_1 = { $tag: 1 };\n"));
    assert!(source.contains(
        "const $witness_0 = compareFields([\"customer\", \"total\"], [compareString, compareDescending(compareDecimal)]);\n"
    ));
    assert!(source.contains("const $witness_1 = printInt;\n"));
    assert!(source.contains("$native_Array_sort($witness_0, $witness_1, items$1);"));
}

#[test]
fn plain_function_turns_a_self_tail_call_into_a_loop() {
    let count = slot(1, "count");
    let total = slot(2, "total");
    let result = slot(3, "result");
    let test = slot(4, "test");
    let next = slot(5, "next");
    let sum = slot(6, "sum");
    let base_arm = block(
        atom(&total),
        vec![
            letting(
                &test,
                Value::Binary {
                    operator: BinaryOperator::Equal(Equality::Primitive),
                    left: atom(&count),
                    right: Atom::Int("0".to_string()),
                },
            ),
            Statement::Check {
                condition: atom(&test),
            },
        ],
    );
    let loop_arm = unit_block(vec![
        letting(
            &next,
            Value::Binary {
                operator: BinaryOperator::IntSubtract,
                left: atom(&count),
                right: Atom::Int("1".to_string()),
            },
        ),
        letting(
            &sum,
            Value::Binary {
                operator: BinaryOperator::IntAdd,
                left: atom(&total),
                right: atom(&count),
            },
        ),
        running(Value::Restart {
            arguments: vec![atom(&next), atom(&sum)],
        }),
    ]);
    let body = block(
        atom(&result),
        vec![letting(
            &result,
            Value::Match {
                arms: vec![base_arm, loop_arm],
            },
        )],
    );
    let mut main = function(4, "sum_to", false, body);
    main.parameters = vec![count.clone(), total.clone()];
    main.loops = true;
    let source = emit(&program(vec![main], 0));
    assert!(source.contains(
        "function $f4_sum_to(count$1, total$2) {\n  let $loop_count$1 = count$1;\n  let $loop_total$2 = total$2;\n  $restart: while (true) {\n    const count$1 = $loop_count$1;\n    const total$2 = $loop_total$2;\n"
    ));
    assert!(source.contains("if (!test$4) break $arm_"));
    assert!(source.contains("result$3 = total$2;"));
    assert!(source.contains("$loop_count$1 = next$5; $loop_total$2 = sum$6;"));
    assert!(source.contains("continue $restart;"));
    assert!(source.contains("return result$3;"));
}

#[test]
fn waiting_function_passes_evidence_and_performs_by_key() {
    let evidence = slot(0, "evidence");
    let id = slot(1, "id");
    let url = slot(2, "url");
    let response = slot(3, "response");
    let body = block(
        atom(&response),
        vec![
            letting(
                &url,
                Value::Interpolate {
                    parts: vec![
                        InterpolationPart::Literal("/invoices/".to_string()),
                        InterpolationPart::Value {
                            value: atom(&id),
                            printer: Printer::String,
                        },
                    ],
                },
            ),
            letting(&response, perform(&evidence, "Http", "get")),
        ],
    );
    let load = waiting_function(8, "load", &evidence, vec![id.clone()], body);
    let source = emit(&program(vec![load], 0));
    assert!(source.contains("function* $f8_load(evidence$0, id$1) {\n"));
    assert!(source.contains("const url$2 = `/invoices/${id$1}`;"));
    assert!(source.contains("const response$3 = yield* evidence$0[\"Http\"].get();"));
}

#[test]
fn calls_cover_every_caller_and_callee_kind() {
    let target_local = slot(1, "target");
    let action = slot(2, "action");
    let items = slot(3, "items");
    let plain_target = function(
        0,
        "decode",
        false,
        block(Atom::String("ok".to_string()), Vec::new()),
    );
    let waiting_target = waiting_function(
        1,
        "load",
        &slot(10, "evidence"),
        vec![slot(11, "id")],
        unit_block(Vec::new()),
    );
    let witnesses = Witness::TypeName(key("Fail<ApiError#31>"));
    let mut plain_with_witness = function(
        2,
        "labeled",
        false,
        block(Atom::String("ok".to_string()), Vec::new()),
    );
    plain_with_witness.witnesses = vec![slot(20, "type_E")];
    let plain_plain = function(
        3,
        "plain_plain",
        false,
        block(
            atom(&target_local),
            vec![letting(
                &target_local,
                Value::Call {
                    callee: Callee::Function(FunctionId(0)),
                    evidence: None,
                    witnesses: Vec::new(),
                    arguments: Vec::new(),
                },
            )],
        ),
    );
    let waiting_waiting = waiting_function(
        4,
        "waiting_waiting",
        &slot(12, "evidence"),
        Vec::new(),
        block(
            atom(&target_local),
            vec![letting(
                &target_local,
                Value::Call {
                    callee: Callee::Function(FunctionId(1)),
                    evidence: Some(LocalId(12)),
                    witnesses: Vec::new(),
                    arguments: vec![Atom::Int("1".to_string())],
                },
            )],
        ),
    );
    let plain_waiting = function(
        5,
        "plain_waiting",
        false,
        block(
            atom(&target_local),
            vec![letting(
                &target_local,
                Value::Call {
                    callee: Callee::Function(FunctionId(1)),
                    evidence: None,
                    witnesses: Vec::new(),
                    arguments: vec![Atom::Int("2".to_string())],
                },
            )],
        ),
    );
    let waiting_value = waiting_function(
        6,
        "waiting_value",
        &slot(13, "evidence"),
        vec![action.clone()],
        block(
            atom(&target_local),
            vec![letting(
                &target_local,
                Value::Call {
                    callee: Callee::Value(atom(&action)),
                    evidence: Some(LocalId(13)),
                    witnesses: Vec::new(),
                    arguments: vec![Atom::Int("3".to_string())],
                },
            )],
        ),
    );
    let mut plain_value = function(
        7,
        "plain_value",
        false,
        block(
            atom(&target_local),
            vec![letting(
                &target_local,
                Value::Call {
                    callee: Callee::Value(atom(&action)),
                    evidence: None,
                    witnesses: Vec::new(),
                    arguments: vec![Atom::Int("4".to_string())],
                },
            )],
        ),
    );
    plain_value.parameters = vec![action.clone()];
    let witness_call = function(
        8,
        "witness_call",
        false,
        block(
            atom(&target_local),
            vec![letting(
                &target_local,
                Value::Call {
                    callee: Callee::Function(FunctionId(2)),
                    evidence: None,
                    witnesses: vec![witnesses],
                    arguments: vec![Atom::Int("5".to_string())],
                },
            )],
        ),
    );
    let native_plain = function(
        9,
        "native_plain",
        false,
        block(
            atom(&target_local),
            vec![letting(
                &target_local,
                Value::Call {
                    callee: Callee::Native {
                        name: "Array.sort".to_string(),
                        waits: false,
                    },
                    evidence: None,
                    witnesses: vec![Witness::Comparator(Comparator::Int)],
                    arguments: vec![atom(&items)],
                },
            )],
        ),
    );
    let local_native_plain = Function {
        parameters: vec![items.clone()],
        ..native_plain
    };
    let native_waiting = Function {
        parameters: vec![items.clone(), action.clone()],
        ..waiting_function(
            10,
            "native_waiting",
            &slot(14, "evidence"),
            Vec::new(),
            block(
                atom(&target_local),
                vec![letting(
                    &target_local,
                    Value::Call {
                        callee: Callee::Native {
                            name: "Array.map".to_string(),
                            waits: true,
                        },
                        evidence: Some(LocalId(14)),
                        witnesses: Vec::new(),
                        arguments: vec![atom(&items), atom(&action)],
                    },
                )],
            ),
        )
    };
    let native_from_plain = Function {
        parameters: vec![items.clone(), action.clone()],
        ..function(
            11,
            "native_from_plain",
            false,
            block(
                atom(&target_local),
                vec![letting(
                    &target_local,
                    Value::Call {
                        callee: Callee::Native {
                            name: "Array.map".to_string(),
                            waits: true,
                        },
                        evidence: None,
                        witnesses: Vec::new(),
                        arguments: vec![atom(&items), atom(&action)],
                    },
                )],
            ),
        )
    };
    let source = emit(&program(
        vec![
            plain_target,
            waiting_target,
            plain_with_witness,
            plain_plain,
            waiting_waiting,
            plain_waiting,
            waiting_value,
            plain_value,
            witness_call,
            local_native_plain,
            native_waiting,
            native_from_plain,
        ],
        3,
    ));
    assert!(source.contains("const target$1 = $f0_decode();"));
    assert!(source.contains("const target$1 = yield* $f1_load(evidence$12, 1);"));
    assert!(source.contains("const target$1 = complete($f1_load(undefined, 2));"));
    assert!(source.contains(
        "const target$1 = (isWaiting(action$2) ? yield* action$2(evidence$13, 3) : action$2(3));"
    ));
    assert!(source.contains("const target$1 = callPlain(action$2, 4);"));
    assert!(source.contains("const target$1 = $f2_labeled(\"Fail<ApiError#31>\", 5);"));
    assert!(source.contains("const target$1 = $native_Array_sort($witness_0, items$3);"));
    assert!(source.contains(
        "const target$1 = yield* $native_Array_map$waits(evidence$14, items$3, action$2);"
    ));
    assert!(source.contains(
        "const target$1 = complete($native_Array_map$waits(undefined, items$3, action$2));"
    ));
    assert!(source.contains("const $native_Array_map$waits = runtime.natives.Array_map$waits;"));
}

#[test]
fn values_emit_javascript_forms() {
    let items = slot(1, "items");
    let entries = slot(2, "entries");
    let labels = slot(3, "labels");
    let record = slot(4, "record");
    let variant = slot(5, "variant");
    let missing = slot(6, "missing");
    let length = slot(7, "length");
    let first = slot(8, "first");
    let rest = slot(9, "rest");
    let tagged = slot(10, "tagged");
    let big = slot(11, "big");
    let text = slot(12, "text");
    let added = slot(13, "added");
    let product = slot(14, "product");
    let price = slot(15, "price");
    let negated = slot(16, "negated");
    let opposite = slot(17, "opposite");
    let inverted = slot(18, "inverted");
    let less = slot(19, "less");
    let at_least = slot(20, "at_least");
    let same = slot(21, "same");
    let equal_price = slot(22, "equal_price");
    let same_tag = slot(23, "same_tag");
    let deep_equal = slot(24, "deep_equal");
    let different = slot(25, "different");
    let not_deep = slot(26, "not_deep");
    let continued = slot(27, "continued");
    let failed = slot(28, "failed");
    let doubled = slot(29, "doubled");
    let field = slot(30, "field");
    let marker = slot(40, "abort_marker");
    let body = unit_block(vec![
        letting(
            &big,
            Value::Atom(Atom::Int("123456789012345678901234".to_string())),
        ),
        letting(&text, Value::Atom(Atom::String("a\"b\n".to_string()))),
        letting(
            &field,
            Value::Field {
                record: atom(&record),
                field: "total".to_string(),
            },
        ),
        letting(
            &record,
            Value::Record {
                fields: vec![("total".to_string(), atom(&price))],
            },
        ),
        letting(
            &variant,
            Value::Variant {
                tag: 0,
                fields: vec![("value".to_string(), atom(&price))],
            },
        ),
        letting(
            &missing,
            Value::Variant {
                tag: 1,
                fields: Vec::new(),
            },
        ),
        letting(
            &items,
            Value::Array {
                elements: vec![Element::Item(atom(&price)), Element::Spread(atom(&rest))],
            },
        ),
        letting(
            &entries,
            Value::Map {
                parts: vec![
                    MapPart::Spread(atom(&entries)),
                    MapPart::Entry(Atom::String("usd".to_string()), atom(&price)),
                ],
            },
        ),
        letting(
            &labels,
            Value::Set {
                elements: vec![
                    Element::Item(Atom::String("a".to_string())),
                    Element::Spread(atom(&labels)),
                ],
            },
        ),
        letting(
            &length,
            Value::ArrayLength {
                array: atom(&items),
            },
        ),
        letting(
            &first,
            Value::ArrayElement {
                array: atom(&items),
                index: 0,
            },
        ),
        letting(
            &rest,
            Value::ArrayRest {
                array: atom(&items),
                from: 1,
            },
        ),
        letting(
            &tagged,
            Value::HasTag {
                value: atom(&variant),
                tag: 2,
            },
        ),
        letting(
            &added,
            Value::Binary {
                operator: BinaryOperator::IntAdd,
                left: atom(&price),
                right: atom(&price),
            },
        ),
        letting(
            &product,
            Value::Binary {
                operator: BinaryOperator::FloatMultiply,
                left: atom(&price),
                right: Atom::Float("1e9".to_string()),
            },
        ),
        letting(
            &price,
            Value::Binary {
                operator: BinaryOperator::DecimalAdd,
                left: atom(&price),
                right: atom(&price),
            },
        ),
        letting(
            &negated,
            Value::Unary {
                operator: UnaryOperator::IntNegate,
                operand: atom(&price),
            },
        ),
        letting(
            &opposite,
            Value::Unary {
                operator: UnaryOperator::FloatNegate,
                operand: Atom::Float("-0.5".to_string()),
            },
        ),
        letting(
            &inverted,
            Value::Unary {
                operator: UnaryOperator::Not,
                operand: atom(&tagged),
            },
        ),
        letting(
            &less,
            Value::Binary {
                operator: BinaryOperator::Compare(Comparison::Primitive, Ordering::Less),
                left: atom(&length),
                right: Atom::Int("2".to_string()),
            },
        ),
        letting(
            &at_least,
            Value::Binary {
                operator: BinaryOperator::Compare(Comparison::Decimal, Ordering::GreaterEqual),
                left: atom(&price),
                right: atom(&price),
            },
        ),
        letting(
            &same,
            Value::Binary {
                operator: BinaryOperator::Equal(Equality::Primitive),
                left: atom(&price),
                right: atom(&price),
            },
        ),
        letting(
            &equal_price,
            Value::Binary {
                operator: BinaryOperator::Equal(Equality::Decimal),
                left: atom(&price),
                right: atom(&price),
            },
        ),
        letting(
            &same_tag,
            Value::Binary {
                operator: BinaryOperator::Equal(Equality::Tag),
                left: atom(&variant),
                right: atom(&variant),
            },
        ),
        letting(
            &deep_equal,
            Value::Binary {
                operator: BinaryOperator::Equal(Equality::Structural),
                left: atom(&record),
                right: atom(&record),
            },
        ),
        letting(
            &different,
            Value::Binary {
                operator: BinaryOperator::NotEqual(Equality::Primitive),
                left: atom(&price),
                right: atom(&price),
            },
        ),
        letting(
            &not_deep,
            Value::Binary {
                operator: BinaryOperator::NotEqual(Equality::Structural),
                left: atom(&record),
                right: atom(&record),
            },
        ),
        letting(
            &continued,
            Value::Then {
                state: atom(&variant),
                action: atom(&doubled),
            },
        ),
        letting(
            &failed,
            Value::Abort {
                marker: marker.id,
                value: atom(&price),
            },
        ),
        letting(
            &doubled,
            Value::Lambda(Box::new(Lambda {
                waits: false,
                evidence: None,
                parameters: vec![slot(41, "invoice")],
                captures: Vec::new(),
                body: block(Atom::Local(LocalId(41)), Vec::new()),
            })),
        ),
    ]);
    let mut main = function(0, "main", false, body);
    main.parameters = vec![marker.clone()];
    let source = emit(&program(vec![main], 0));
    assert!(source.contains("const big$11 = 123456789012345678901234n;"));
    assert!(source.contains("const text$12 = \"a\\\"b\\n\";"));
    assert!(source.contains("const field$30 = record$4.total;"));
    assert!(source.contains("const record$4 = { total: price$15 };"));
    assert!(source.contains("const variant$5 = { $tag: 0, value: price$15 };"));
    assert!(source.contains("const missing$6 = $tag_1;"));
    assert!(source.contains("const items$1 = [price$15, ...rest$9];"));
    assert!(source.contains("const entries$2 = mapInsert(entries$2, \"usd\", price$15);"));
    assert!(source.contains("const labels$3 = setMerge(setInsert(setEmpty, \"a\"), labels$3);"));
    assert!(source.contains("const length$7 = items$1.length;"));
    assert!(source.contains("const first$8 = items$1[0];"));
    assert!(source.contains("const rest$9 = items$1.slice(1);"));
    assert!(source.contains("const tagged$10 = variant$5.$tag === 2;"));
    assert!(source.contains("const added$13 = intAdd(price$15, price$15);"));
    assert!(source.contains("const product$14 = price$15 * 1e9;"));
    assert!(source.contains("const price$15 = decimalAdd(price$15, price$15);"));
    assert!(source.contains("const negated$16 = intNegate(price$15);"));
    assert!(source.contains("const opposite$17 = -(-0.5);"));
    assert!(source.contains("const inverted$18 = !tagged$10;"));
    assert!(source.contains("const less$19 = length$7 < 2;"));
    assert!(source.contains("const at_least$20 = decimalCompare(price$15, price$15) >= 0;"));
    assert!(source.contains("const same$21 = price$15 === price$15;"));
    assert!(source.contains("const equal_price$22 = decimalEquals(price$15, price$15);"));
    assert!(source.contains("const same_tag$23 = variant$5.$tag === variant$5.$tag;"));
    assert!(source.contains("const deep_equal$24 = equals(record$4, record$4);"));
    assert!(source.contains("const different$25 = price$15 !== price$15;"));
    assert!(source.contains("const not_deep$26 = !equals(record$4, record$4);"));
    assert!(source.contains("const continued$27 = then(variant$5, doubled$29);"));
    assert!(source.contains("const failed$28 = abort(abort_marker$40, price$15);"));
    assert!(source.contains("const doubled$29 = (invoice$41) => invoice$41;"));
    if engine_available("node") {
        check_syntax("node", &source, "values");
    }
}

#[test]
fn lambdas_are_plain_or_waiting_functions() {
    let invoice = slot(1, "invoice");
    let total = slot(2, "total");
    let plain = slot(3, "plain");
    let done = slot(4, "done");
    let evidence = slot(5, "evidence");
    let load = slot(6, "load");
    let loaded = slot(7, "loaded");
    let body = block(
        atom(&loaded),
        vec![
            letting(
                &plain,
                Value::Lambda(Box::new(Lambda {
                    waits: false,
                    evidence: None,
                    parameters: vec![invoice.clone()],
                    captures: Vec::new(),
                    body: block(
                        atom(&total),
                        vec![letting(
                            &total,
                            Value::Field {
                                record: atom(&invoice),
                                field: "total".to_string(),
                            },
                        )],
                    ),
                })),
            ),
            letting(
                &done,
                Value::Lambda(Box::new(Lambda {
                    waits: false,
                    evidence: None,
                    parameters: Vec::new(),
                    captures: Vec::new(),
                    body: block(Atom::Unit, Vec::new()),
                })),
            ),
            letting(
                &load,
                Value::Lambda(Box::new(Lambda {
                    waits: true,
                    evidence: Some(evidence.clone()),
                    parameters: Vec::new(),
                    captures: Vec::new(),
                    body: block(
                        atom(&loaded),
                        vec![letting(
                            &loaded,
                            Value::Call {
                                callee: Callee::Function(FunctionId(0)),
                                evidence: Some(evidence.id),
                                witnesses: Vec::new(),
                                arguments: Vec::new(),
                            },
                        )],
                    ),
                })),
            ),
        ],
    );
    let target = function(
        0,
        "load_one",
        true,
        block(Atom::Int("0".to_string()), Vec::new()),
    );
    let mut main = waiting_function(1, "main", &slot(8, "evidence"), Vec::new(), body);
    main.evidence = Some(slot(8, "evidence"));
    let source = emit(&Program {
        functions: vec![target, main],
        handlers: Vec::new(),
        machines: Vec::new(),
        entry: FunctionId(1),
    });
    assert!(source.contains("const plain$3 = (invoice$1) => {\n    const total$2 = invoice$1.total;\n    return total$2;\n  };"));
    assert!(source.contains("const done$4 = () => undefined;"));
    assert!(source.contains(
        "const load$6 = function* (evidence$5) {\n    const loaded$7 = yield* $f0_load_one(evidence$5);\n    return loaded$7;\n  };"
    ));
}

#[test]
fn native_handlers_receive_witnesses_before_arguments() {
    let evidence = slot(0, "evidence");
    let producer = slot(3, "producer");
    let result = slot(2, "result");
    let mut app = application(
        HandlerReference::Native("feed_from".to_string()),
        "Feed<Invoice#40>",
    );
    app.witnesses = vec![Witness::TypeName(key("Invoice#40"))];
    app.arguments = vec![atom(&producer)];
    app.has_finally = true;
    let body = block(
        atom(&result),
        vec![letting(
            &result,
            Value::Provide {
                evidence: Some(evidence.id),
                handler: app,
                inner_evidence: slot(1, "evidence"),
                available: Some(Vec::new()),
                body: block(Atom::Unit, Vec::new()),
            },
        )],
    );
    let use_feed = waiting_function(0, "copy", &evidence, vec![producer.clone()], body);
    let source = emit(&Program {
        functions: vec![use_feed],
        handlers: Vec::new(),
        machines: Vec::new(),
        entry: FunctionId(0),
    });
    assert!(source.contains(
        "const $handler_0 = yield* runtime.handlers.feed_from(evidence$0, \"Invoice#40\", producer$3);"
    ));
}

#[test]
fn and_or_use_statement_form_when_the_right_block_has_statements() {
    let left = slot(1, "left");
    let right = slot(2, "right");
    let both = slot(3, "both");
    let either = slot(4, "either");
    let simple = slot(5, "simple");
    let body = unit_block(vec![
        letting(&right, Value::Atom(Atom::Bool(true))),
        letting(
            &both,
            Value::And {
                left: atom(&left),
                right: block(
                    atom(&right),
                    vec![letting(&right, Value::Atom(Atom::Bool(true)))],
                ),
            },
        ),
        letting(
            &either,
            Value::Or {
                left: atom(&left),
                right: block(
                    atom(&right),
                    vec![letting(&right, Value::Atom(Atom::Bool(false)))],
                ),
            },
        ),
        letting(
            &simple,
            Value::And {
                left: atom(&left),
                right: block(atom(&right), Vec::new()),
            },
        ),
    ]);
    let mut main = function(0, "main", false, body);
    main.parameters = vec![left.clone()];
    let source = emit(&program(vec![main], 0));
    assert!(source.contains("let both$3 = left$1;"));
    assert!(source.contains("if (both$3) {"));
    assert!(source.contains("both$3 = right$2;"));
    assert!(source.contains("let either$4 = left$1;"));
    assert!(source.contains("if (!either$4) {"));
    assert!(source.contains("either$4 = right$2;"));
    assert!(source.contains("const simple$5 = left$1 && right$2;"));
}

#[test]
fn interpolation_uses_printers_and_escapes_template_text() {
    let value = slot(1, "value");
    let price = slot(2, "price");
    let flag = slot(3, "flag");
    let display = slot(4, "print_T");
    let numbers = slot(5, "numbers");
    let decimal = slot(6, "decimal");
    let interpolated = slot(7, "text");
    let to_string = function(
        0,
        "ApiError.to_string",
        false,
        block(Atom::Unit, Vec::new()),
    );
    let body = block(
        atom(&interpolated),
        vec![letting(
            &interpolated,
            Value::Interpolate {
                parts: vec![
                    InterpolationPart::Literal("a`${b}".to_string()),
                    InterpolationPart::Value {
                        value: atom(&value),
                        printer: Printer::String,
                    },
                    InterpolationPart::Value {
                        value: atom(&value),
                        printer: Printer::Int,
                    },
                    InterpolationPart::Value {
                        value: atom(&flag),
                        printer: Printer::Bool,
                    },
                    InterpolationPart::Value {
                        value: Atom::Unit,
                        printer: Printer::Unit,
                    },
                    InterpolationPart::Value {
                        value: atom(&numbers),
                        printer: Printer::Float,
                    },
                    InterpolationPart::Value {
                        value: atom(&decimal),
                        printer: Printer::Decimal,
                    },
                    InterpolationPart::Value {
                        value: atom(&price),
                        printer: Printer::Function(FunctionId(0)),
                    },
                    InterpolationPart::Value {
                        value: atom(&value),
                        printer: Printer::Local(display.id),
                    },
                ],
            },
        )],
    );
    let mut main = function(1, "main", false, body);
    main.parameters = vec![
        value.clone(),
        price.clone(),
        flag.clone(),
        display.clone(),
        numbers.clone(),
        decimal.clone(),
    ];
    let source = emit(&program(vec![to_string, main], 1));
    assert!(source.contains("`a\\`\\${b}${value$1}${value$1}${flag$3}()${printFloat(numbers$5)}${printDecimal(decimal$6)}${$f0_ApiError_to_string(price$2)}${print_T$4(value$1)}`"));
}

#[test]
fn match_arms_are_labeled_blocks_and_the_last_arm_has_no_tests() {
    let plan = slot(1, "plan");
    let seats = slot(2, "seats");
    let price = slot(3, "price");
    let first_arm = block(
        atom(&price),
        vec![
            letting(
                &seats,
                Value::Field {
                    record: atom(&plan),
                    field: "seats".to_string(),
                },
            ),
            Statement::Check {
                condition: atom(&seats),
            },
        ],
    );
    let last_arm = block(Atom::Int("0".to_string()), Vec::new());
    let body = block(
        atom(&price),
        vec![letting(
            &price,
            Value::Match {
                arms: vec![first_arm, last_arm],
            },
        )],
    );
    let mut main = function(0, "main", false, body);
    main.parameters = vec![plan.clone()];
    let source = emit(&program(vec![main], 0));
    assert!(source.contains("let price$3;\n  $match_"));
    assert!(source.contains("const seats$2 = plan$1.seats;"));
    assert!(source.contains("if (!seats$2) break $arm_"));
    assert!(source.contains("price$3 = 0;"));
    assert_eq!(source.matches("$arm_").count(), 2);
}

#[test]
fn provide_without_abort_or_finally_has_no_try() {
    let evidence = slot(0, "evidence");
    let inner = slot(1, "evidence");
    let result = slot(2, "report");
    let text = slot(3, "text");
    let quiet_log = handler(
        0,
        "quiet_log",
        None,
        vec![operation(
            "write",
            vec![slot(6, "line")],
            unit_block(Vec::new()),
        )],
        None,
    );
    let body = block(
        atom(&result),
        vec![letting(
            &result,
            Value::Provide {
                evidence: Some(evidence.id),
                handler: application(HandlerReference::Declared(HandlerId(0)), "Log#20"),
                inner_evidence: inner.clone(),
                available: Some(Vec::new()),
                body: block(atom(&text), Vec::new()),
            },
        )],
    );
    let use_handler = waiting_function(7, "report", &evidence, vec![text.clone()], body);
    let source = emit(&Program {
        functions: vec![use_handler],
        handlers: vec![quiet_log],
        machines: Vec::new(),
        entry: FunctionId(0),
    });
    assert!(!source[runtime_source().len()..].contains("try {"));
    assert!(source.contains("function* $h0_quiet_log(evidence$100, $abort_marker_0) {"));
    assert!(source.contains("const $handler_0 = yield* $h0_quiet_log(evidence$0, undefined);"));
    assert!(source.contains("const evidence$1 = { \"Log#20\": $handler_0 };"));
    assert!(source.contains("const report$2 = text$3;"));
}

#[test]
fn provide_with_abort_catches_by_marker() {
    let evidence = slot(0, "evidence");
    let inner = slot(1, "evidence");
    let outcome = slot(2, "outcome");
    let fail_to_result = handler(
        0,
        "fail_to_result",
        Some(slot(3, "abort_marker")),
        vec![operation(
            "fail",
            vec![slot(4, "error")],
            unit_block(Vec::new()),
        )],
        None,
    );
    let mut app = application(
        HandlerReference::Declared(HandlerId(0)),
        "Fail<ApiError#31>",
    );
    app.aborts = true;
    let body = block(
        atom(&outcome),
        vec![letting(
            &outcome,
            Value::Provide {
                evidence: Some(evidence.id),
                handler: app,
                inner_evidence: inner.clone(),
                available: Some(vec![key("Http")]),
                body: unit_block(vec![running(perform(&inner, "Fail<ApiError#31>", "fail"))]),
            },
        )],
    );
    let use_handler = waiting_function(8, "load", &evidence, Vec::new(), body);
    let source = emit(&Program {
        functions: vec![use_handler],
        handlers: vec![fail_to_result],
        machines: Vec::new(),
        entry: FunctionId(0),
    });
    assert!(source.contains("const $marker_0 = marker();"));
    assert!(
        source.contains("const $handler_1 = yield* $h0_fail_to_result(evidence$0, $marker_0);")
    );
    assert!(source.contains(
        "const evidence$1 = { \"Http\": evidence$0[\"Http\"], \"Fail<ApiError#31>\": $handler_1 };"
    ));
    assert!(source.contains("let outcome$2;\n  try {"));
    assert!(source.contains("} catch ($error) {"));
    assert!(source.contains("outcome$2 = caught($error, $marker_0);"));
}

#[test]
fn provide_with_finally_closes_the_handler() {
    let evidence = slot(0, "evidence");
    let inner = slot(1, "evidence");
    let result = slot(2, "result");
    let mut app = application(HandlerReference::Native("native_http".to_string()), "Http");
    app.has_finally = true;
    let body = block(
        atom(&result),
        vec![letting(
            &result,
            Value::Provide {
                evidence: Some(evidence.id),
                handler: app,
                inner_evidence: inner.clone(),
                available: Some(Vec::new()),
                body: block(Atom::Unit, Vec::new()),
            },
        )],
    );
    let use_handler = waiting_function(5, "fetch", &evidence, Vec::new(), body);
    let source = emit(&program(vec![use_handler], 0));
    assert!(source.contains("const $handler_0 = yield* runtime.handlers.native_http(evidence$0);"));
    assert!(source.contains("const evidence$1 = { \"Http\": $handler_0 };"));
    assert!(source.contains("let $completed_1 = false;"));
    assert!(source.contains("try {"));
    assert!(source.contains("} finally {"));
    assert!(source.contains("yield* close($handler_0, $completed_1);"));
}

#[test]
fn provide_with_abort_and_finally_has_catch_and_finally() {
    let evidence = slot(0, "evidence");
    let result = slot(1, "result");
    let mut app = application(
        HandlerReference::Declared(HandlerId(0)),
        "Fail<ApiError#31>",
    );
    app.aborts = true;
    app.has_finally = true;
    let body = block(
        atom(&result),
        vec![letting(
            &result,
            Value::Provide {
                evidence: Some(evidence.id),
                handler: app,
                inner_evidence: slot(2, "evidence"),
                available: Some(Vec::new()),
                body: block(Atom::Unit, Vec::new()),
            },
        )],
    );
    let use_handler = waiting_function(1, "load", &evidence, Vec::new(), body);
    let source = emit(&Program {
        functions: vec![use_handler],
        handlers: vec![handler(
            0,
            "fail_to_result",
            Some(slot(3, "abort_marker")),
            Vec::new(),
            None,
        )],
        machines: Vec::new(),
        entry: FunctionId(0),
    });
    assert!(source.contains("} catch ($error) {"));
    assert!(source.contains("} finally {"));
}

#[test]
fn provide_extends_evidence_when_availability_is_unknown() {
    let evidence = slot(0, "evidence");
    let type_e = slot(2, "type_E");
    let inner = slot(1, "evidence");
    let result = slot(3, "result");
    let handler_key = Key {
        parts: vec![
            KeyPart::Text("Fail<".to_string()),
            KeyPart::TypeName(type_e.id),
            KeyPart::Text(">".to_string()),
        ],
    };
    let mut app = application(HandlerReference::Declared(HandlerId(0)), "Fail<E>");
    app.key = handler_key;
    let body = block(
        atom(&result),
        vec![letting(
            &result,
            Value::Provide {
                evidence: Some(evidence.id),
                handler: app,
                inner_evidence: inner.clone(),
                available: None,
                body: block(Atom::Unit, Vec::new()),
            },
        )],
    );
    let use_handler = waiting_function(1, "load", &evidence, vec![type_e], body);
    let source = emit(&Program {
        functions: vec![use_handler],
        handlers: vec![handler(
            0,
            "fail_to_result",
            Some(slot(4, "abort_marker")),
            Vec::new(),
            None,
        )],
        machines: Vec::new(),
        entry: FunctionId(0),
    });
    assert!(source.contains("extend(evidence$0, \"Fail<\" + type_E$2 + \">\", $handler_"));
}

#[test]
fn provide_with_a_computed_key_builds_a_computed_property() {
    let evidence = slot(0, "evidence");
    let type_e = slot(2, "type_E");
    let inner = slot(1, "evidence");
    let result = slot(3, "result");
    let handler_key = Key {
        parts: vec![
            KeyPart::Text("Fail<".to_string()),
            KeyPart::TypeName(type_e.id),
            KeyPart::Text(">".to_string()),
        ],
    };
    let mut app = application(HandlerReference::Declared(HandlerId(0)), "Fail<E>");
    app.key = handler_key.clone();
    let body = block(
        atom(&result),
        vec![letting(
            &result,
            Value::Provide {
                evidence: Some(evidence.id),
                handler: app,
                inner_evidence: inner.clone(),
                available: Some(vec![handler_key]),
                body: block(Atom::Unit, Vec::new()),
            },
        )],
    );
    let use_handler = waiting_function(1, "load", &evidence, vec![type_e], body);
    let source = emit(&Program {
        functions: vec![use_handler],
        handlers: vec![handler(
            0,
            "fail_to_result",
            Some(slot(4, "abort_marker")),
            Vec::new(),
            None,
        )],
        machines: Vec::new(),
        entry: FunctionId(0),
    });
    assert!(
        source.contains("[\"Fail<\" + type_E$2 + \">\"]: evidence$0[\"Fail<\" + type_E$2 + \">\"]")
    );
}

#[test]
fn machine_provision_passes_parameters_without_a_marker() {
    let evidence = slot(0, "evidence");
    let size = slot(4, "size");
    let result = slot(2, "result");
    let machine = Machine {
        id: MachineId(0),
        name: "slots".to_string(),
        evidence: slot(1, "evidence"),
        witnesses: Vec::new(),
        parameters: vec![size.clone()],
        initial: block(Atom::Int("0".to_string()), Vec::new()),
        state: slot(5, "state"),
        event: slot(6, "event"),
        transition: block(Atom::Local(LocalId(5)), Vec::new()),
    };
    let mut app = application(
        HandlerReference::Machine(MachineId(0)),
        "Machine<Pool#9, SlotEvent#10>",
    );
    app.has_finally = true;
    app.arguments = vec![atom(&size)];
    let body = block(
        atom(&result),
        vec![letting(
            &result,
            Value::Provide {
                evidence: Some(evidence.id),
                handler: app,
                inner_evidence: slot(3, "evidence"),
                available: Some(Vec::new()),
                body: block(Atom::Unit, Vec::new()),
            },
        )],
    );
    let use_machine = waiting_function(0, "run", &evidence, vec![size.clone()], body);
    let source = emit(&Program {
        functions: vec![use_machine],
        handlers: Vec::new(),
        machines: vec![machine],
        entry: FunctionId(0),
    });
    assert!(source.contains("const $handler_0 = yield* $m0_slots(evidence$0, size$4);"));
    assert!(source.contains("yield* close($handler_0, $completed_1);"));
}

#[test]
fn handler_factory_emits_setup_operations_and_finally() {
    let evidence = slot(0, "evidence");
    let marker = slot(1, "abort_marker");
    let connection = slot(3, "connection");
    let mut sqlite = handler(
        0,
        "sqlite_db",
        Some(marker.clone()),
        vec![operation(
            "invoices_for",
            vec![slot(4, "customer")],
            block(atom(&connection), Vec::new()),
        )],
        Some(unit_block(vec![running(Value::Perform {
            evidence: evidence.id,
            key: key("Sqlite#9"),
            operation: "close".to_string(),
            passes_evidence: false,
            witnesses: Vec::new(),
            arguments: vec![atom(&connection)],
        })])),
    );
    sqlite.evidence = evidence.clone();
    sqlite.setup = vec![letting(&connection, perform(&evidence, "Sqlite#9", "open"))];
    let source = emit(&Program {
        functions: vec![function(0, "main", false, unit_block(Vec::new()))],
        handlers: vec![sqlite],
        machines: Vec::new(),
        entry: FunctionId(0),
    });
    assert!(source.contains("function* $h0_sqlite_db(evidence$0, abort_marker$1) {"));
    assert!(source.contains("const connection$3 = yield* evidence$0[\"Sqlite#9\"].open();"));
    assert!(source.contains("return {\n    *invoices_for(customer$4) {"));
    assert!(source.contains("    *$finally(completed) {\n      yield* evidence$0[\"Sqlite#9\"].close(connection$3);\n    },"));
}

#[test]
fn machine_factory_wraps_initial_and_transition() {
    let evidence = slot(0, "evidence");
    let state = slot(1, "state");
    let event = slot(2, "event");
    let machine = Machine {
        id: MachineId(0),
        name: "counter".to_string(),
        evidence,
        witnesses: Vec::new(),
        parameters: Vec::new(),
        initial: block(Atom::Int("0".to_string()), Vec::new()),
        state,
        event,
        transition: block(Atom::Local(LocalId(1)), Vec::new()),
    };
    let source = emit(&Program {
        functions: vec![function(0, "main", false, unit_block(Vec::new()))],
        handlers: Vec::new(),
        machines: vec![machine],
        entry: FunctionId(0),
    });
    assert!(source.contains(
        "function* $m0_counter(evidence$0) {\n  return yield* machine(\n    evidence$0,"
    ));
    assert!(source.contains("function* (evidence$0) {\n      return 0;\n    },"));
    assert!(
        source
            .contains("function* (evidence$0, state$1, event$2) {\n      return state$1;\n    },")
    );
}

#[test]
fn perform_passes_evidence_and_type_names_for_task_operations() {
    let evidence = slot(0, "evidence");
    let actions = slot(1, "actions");
    let invoices = slot(2, "invoices");
    let body = block(
        atom(&invoices),
        vec![letting(
            &invoices,
            Value::Perform {
                evidence: evidence.id,
                key: key("Task"),
                operation: "all".to_string(),
                passes_evidence: true,
                witnesses: vec![Witness::TypeName(key("ApiError#31"))],
                arguments: vec![atom(&actions)],
            },
        )],
    );
    let load = waiting_function(8, "load", &evidence, vec![actions], body);
    let source = emit(&program(vec![load], 0));
    assert!(
        source.contains("yield* evidence$0[\"Task\"].all(evidence$0, \"ApiError#31\", actions$1)")
    );
}

#[test]
fn int_witnesses_hoist_only_when_closed() {
    let evidence = slot(0, "evidence");
    let number = slot(1, "number_T");
    let items = slot(2, "items");
    let sorted = slot(3, "sorted");
    let body = unit_block(vec![
        letting(
            &sorted,
            Value::Call {
                callee: Callee::Native {
                    name: "Array.sum".to_string(),
                    waits: false,
                },
                evidence: None,
                witnesses: vec![Witness::Number(Numeric::Int)],
                arguments: vec![atom(&items)],
            },
        ),
        letting(
            &sorted,
            Value::Call {
                callee: Callee::Native {
                    name: "Array.sum".to_string(),
                    waits: false,
                },
                evidence: None,
                witnesses: vec![Witness::Number(Numeric::Local(number.id))],
                arguments: vec![atom(&items)],
            },
        ),
    ]);
    let load = waiting_function(8, "main", &evidence, vec![number, items], body);
    let source = emit(&program(vec![load], 0));
    assert!(source.contains("const $witness_0 = numberInt;"));
    assert!(source.contains("$native_Array_sum($witness_0, items$2);"));
    assert!(source.contains("$native_Array_sum(number_T$1, items$2);"));
}

fn engine_available(engine: &str) -> bool {
    Command::new(engine)
        .arg("--version")
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

fn run_source(engine: &str, source: &str, invocation: &str, name: &str) -> String {
    let mut lines: Vec<&str> = source.lines().collect();
    let entry = lines
        .pop()
        .expect("an emitted program ends with its entry call");
    assert!(entry.starts_with("run("));
    let mut script = lines.join("\n");
    script.push_str(&format!("\nconsole.log({invocation});\n"));
    let path = std::env::temp_dir().join(format!("tero_js_{name}_{}.js", std::process::id()));
    std::fs::write(&path, script).expect("writable temporary script");
    let output = Command::new(engine)
        .arg(&path)
        .output()
        .expect("the engine runs");
    let _ = std::fs::remove_file(&path);
    assert!(
        output.status.success(),
        "{engine} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .trim_end()
        .to_string()
}

fn engines() -> Vec<&'static str> {
    ["bun", "node"]
        .into_iter()
        .filter(|engine| engine_available(engine))
        .collect()
}

fn check_syntax(engine: &str, source: &str, name: &str) {
    let path = std::env::temp_dir().join(format!("tero_js_check_{name}_{}.js", std::process::id()));
    std::fs::write(&path, source).expect("writable temporary script");
    let output = Command::new(engine)
        .arg("--check")
        .arg(&path)
        .output()
        .expect("the engine runs");
    let _ = std::fs::remove_file(&path);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn plain_programs_run_under_bun_and_node() {
    let make = slot(2, "make");
    let called = slot(3, "called");
    let prefix = slot(4, "prefix");
    let body = block(
        atom(&called),
        vec![
            letting(
                &make,
                Value::Lambda(Box::new(Lambda {
                    waits: false,
                    evidence: None,
                    parameters: vec![prefix],
                    captures: Vec::new(),
                    body: block(Atom::String("hi".to_string()), Vec::new()),
                })),
            ),
            letting(
                &called,
                Value::Call {
                    callee: Callee::Value(atom(&make)),
                    evidence: None,
                    witnesses: Vec::new(),
                    arguments: vec![Atom::String("ignored".to_string())],
                },
            ),
        ],
    );
    let main = function(0, "main", false, body);
    let source = emit(&program(vec![main], 0));
    for engine in engines() {
        assert_eq!(run_source(engine, &source, "$f0_main()", "plain"), "hi");
    }
}

#[test]
fn records_arrays_and_fields_run_under_bun_and_node() {
    let items = slot(1, "items");
    let first = slot(2, "first");
    let count = slot(3, "count");
    let rest = slot(4, "rest");
    let record = slot(5, "record");
    let body = block(
        atom(&record),
        vec![
            letting(
                &items,
                Value::Array {
                    elements: vec![
                        Element::Item(Atom::Int("1".to_string())),
                        Element::Item(Atom::Int("2".to_string())),
                        Element::Item(Atom::Int("3".to_string())),
                    ],
                },
            ),
            letting(
                &first,
                Value::ArrayElement {
                    array: atom(&items),
                    index: 0,
                },
            ),
            letting(
                &count,
                Value::ArrayLength {
                    array: atom(&items),
                },
            ),
            letting(
                &rest,
                Value::ArrayRest {
                    array: atom(&items),
                    from: 1,
                },
            ),
            letting(
                &record,
                Value::Record {
                    fields: vec![
                        ("first".to_string(), atom(&first)),
                        ("count".to_string(), atom(&count)),
                        ("rest".to_string(), atom(&rest)),
                    ],
                },
            ),
        ],
    );
    let main = function(0, "main", false, body);
    let source = emit(&program(vec![main], 0));
    for engine in engines() {
        assert_eq!(
            run_source(engine, &source, "JSON.stringify($f0_main())", "records"),
            "{\"first\":1,\"count\":3,\"rest\":[2,3]}"
        );
    }
}

#[test]
fn matches_run_under_bun_and_node() {
    let flag = slot(1, "flag");
    let outcome = slot(2, "outcome");
    let mut main = function(
        0,
        "main",
        false,
        block(
            atom(&outcome),
            vec![letting(
                &outcome,
                Value::Match {
                    arms: vec![
                        block(
                            Atom::String("yes".to_string()),
                            vec![Statement::Check {
                                condition: atom(&flag),
                            }],
                        ),
                        block(Atom::String("no".to_string()), Vec::new()),
                    ],
                },
            )],
        ),
    );
    main.parameters = vec![flag];
    let source = emit(&program(vec![main], 0));
    for engine in engines() {
        assert_eq!(
            run_source(engine, &source, "$f0_main(true)", "match_true"),
            "yes"
        );
        assert_eq!(
            run_source(engine, &source, "$f0_main(false)", "match_false"),
            "no"
        );
    }
}

#[test]
fn provide_and_perform_run_under_bun_and_node() {
    let evidence = slot(0, "evidence");
    let inner = slot(1, "evidence");
    let output = slot(2, "result");
    let value = slot(3, "value");
    let bumped = slot(5, "bumped");
    let double = handler(
        0,
        "double",
        None,
        vec![operation(
            "bump",
            vec![value.clone()],
            block(atom(&value), Vec::new()),
        )],
        None,
    );
    let body = block(
        atom(&output),
        vec![
            letting(&value, Value::Atom(Atom::Int("41".to_string()))),
            letting(
                &output,
                Value::Provide {
                    evidence: Some(evidence.id),
                    handler: application(HandlerReference::Declared(HandlerId(0)), "Counter#1"),
                    inner_evidence: inner.clone(),
                    available: Some(Vec::new()),
                    body: block(
                        atom(&bumped),
                        vec![letting(
                            &bumped,
                            Value::Perform {
                                evidence: inner.id,
                                key: key("Counter#1"),
                                operation: "bump".to_string(),
                                passes_evidence: false,
                                witnesses: Vec::new(),
                                arguments: vec![atom(&value)],
                            },
                        )],
                    ),
                },
            ),
        ],
    );
    let use_handler = waiting_function(0, "use_handler", &evidence, Vec::new(), body);
    let main = function(
        1,
        "main",
        false,
        block(
            atom(&output),
            vec![letting(
                &output,
                Value::Call {
                    callee: Callee::Function(FunctionId(0)),
                    evidence: None,
                    witnesses: Vec::new(),
                    arguments: Vec::new(),
                },
            )],
        ),
    );
    let source = emit(&Program {
        functions: vec![use_handler, main],
        handlers: vec![double],
        machines: Vec::new(),
        entry: FunctionId(1),
    });
    for engine in engines() {
        assert_eq!(run_source(engine, &source, "$f1_main()", "provide"), "41");
    }
}

#[test]
fn aborting_handlers_run_under_bun_and_node() {
    let evidence = slot(0, "evidence");
    let inner = slot(1, "evidence");
    let outcome = slot(2, "outcome");
    let marker = slot(3, "abort_marker");
    let fail_to_result = handler(
        0,
        "fail_to_result",
        Some(marker.clone()),
        vec![operation(
            "fail",
            Vec::new(),
            unit_block(vec![running(Value::Abort {
                marker: marker.id,
                value: Atom::Int("99".to_string()),
            })]),
        )],
        None,
    );
    let mut app = application(HandlerReference::Declared(HandlerId(0)), "Fail#1");
    app.aborts = true;
    let body = block(
        atom(&outcome),
        vec![letting(
            &outcome,
            Value::Provide {
                evidence: Some(evidence.id),
                handler: app,
                inner_evidence: inner.clone(),
                available: Some(Vec::new()),
                body: block(
                    Atom::Int("0".to_string()),
                    vec![running(perform(&inner, "Fail#1", "fail"))],
                ),
            },
        )],
    );
    let use_handler = waiting_function(0, "use_handler", &evidence, Vec::new(), body);
    let main = function(
        1,
        "main",
        false,
        block(
            atom(&outcome),
            vec![letting(
                &outcome,
                Value::Call {
                    callee: Callee::Function(FunctionId(0)),
                    evidence: None,
                    witnesses: Vec::new(),
                    arguments: Vec::new(),
                },
            )],
        ),
    );
    let source = emit(&Program {
        functions: vec![use_handler, main],
        handlers: vec![fail_to_result],
        machines: Vec::new(),
        entry: FunctionId(1),
    });
    for engine in engines() {
        assert_eq!(run_source(engine, &source, "$f1_main()", "abort"), "99");
    }
}

#[test]
fn emitted_programs_parse_with_node() {
    if !engine_available("node") {
        return;
    }
    let evidence = slot(0, "evidence");
    let inner = slot(1, "evidence");
    let output = slot(2, "result");
    let value = slot(3, "value");
    let double = handler(
        0,
        "double",
        Some(slot(4, "abort_marker")),
        vec![operation(
            "bump",
            vec![value.clone()],
            block(atom(&value), Vec::new()),
        )],
        Some(unit_block(Vec::new())),
    );
    let body = block(
        atom(&output),
        vec![letting(
            &output,
            Value::Provide {
                evidence: Some(evidence.id),
                handler: HandlerApplication {
                    handler: HandlerReference::Declared(HandlerId(0)),
                    key: key("Counter#1"),
                    witnesses: Vec::new(),
                    arguments: Vec::new(),
                    aborts: true,
                    has_finally: true,
                },
                inner_evidence: inner.clone(),
                available: None,
                body: block(
                    Atom::Unit,
                    vec![running(Value::Match {
                        arms: vec![
                            block(
                                Atom::Unit,
                                vec![Statement::Check {
                                    condition: Atom::Bool(false),
                                }],
                            ),
                            block(Atom::Unit, Vec::new()),
                        ],
                    })],
                ),
            },
        )],
    );
    let use_handler = waiting_function(0, "main", &evidence, Vec::new(), body);
    let counter = Machine {
        id: MachineId(0),
        name: "counter".to_string(),
        evidence: slot(10, "evidence"),
        witnesses: Vec::new(),
        parameters: Vec::new(),
        initial: block(Atom::Int("0".to_string()), Vec::new()),
        state: slot(11, "state"),
        event: slot(12, "event"),
        transition: block(Atom::Local(LocalId(11)), Vec::new()),
    };
    let source = emit(&Program {
        functions: vec![use_handler],
        handlers: vec![double],
        machines: vec![counter],
        entry: FunctionId(0),
    });
    check_syntax("node", &source, "parse");
}
