mod support;

use support::*;
use tero_core::{
    ArrayIndex, Case, CaseTest, Element, Expr, FieldDef, Operand, Program, Switch, TextPart,
    TypeDef, TypeId, TypeKind,
};

const WIDE: TypeId = TypeId(6);
const INTS: TypeId = TypeId(7);
const FLAGS: TypeId = TypeId(8);
const INSTALLED: tero_core::EvidenceRef = tero_core::EvidenceRef::Installed(tero_core::RegionId(0));
const FIELDS: i64 = 9_000;
const LIMITED_PAGES: u32 = 40;
const COPIES: usize = 45;

fn wide_type() -> TypeDef {
    TypeDef {
        name: "Wide".to_string(),
        kind: TypeKind::Record {
            fields: (0..FIELDS)
                .map(|index| FieldDef {
                    name: format!("f{index}"),
                    ty: INT,
                })
                .collect(),
        },
    }
}

fn build(main: tero_core::Function) -> Program {
    let mut built = program(Vec::new(), 0);
    built.types.push(wide_type());
    built.types.push(TypeDef {
        name: "Array".to_string(),
        kind: TypeKind::Array(INT),
    });
    built.types.push(TypeDef {
        name: "Array".to_string(),
        kind: TypeKind::Array(BOOL),
    });
    built.functions = vec![main];
    built.finalize();
    built
}

fn wide_record() -> Expr {
    Expr::Record {
        ty: WIDE,
        fields: (0..FIELDS).map(int).collect(),
    }
}

fn update(base: Operand, fields: Vec<(u32, Operand)>) -> Expr {
    Expr::RecordUpdate {
        ty: WIDE,
        base,
        fields,
        consumes: false,
    }
}

fn read(value: Operand, field: u32) -> Expr {
    Expr::Field {
        value,
        ty: WIDE,
        field,
    }
}

#[test]
fn a_record_larger_than_a_segment_is_built_updated_and_read() {
    let locals = [
        ("original", WIDE),
        ("changed", WIDE),
        ("a", INT),
        ("b", INT),
        ("c", INT),
        ("d", INT),
        ("line", STRING),
    ];
    let statements = vec![
        let_(1, wide_record()),
        let_(
            2,
            update(local(1), vec![(0, int(-1)), (FIELDS as u32 - 1, int(-2))]),
        ),
        let_(3, read(local(1), 0)),
        let_(4, read(local(2), 0)),
        let_(5, read(local(2), 1)),
        let_(6, read(local(2), FIELDS as u32 - 1)),
        let_(
            7,
            Expr::Interpolate {
                parts: vec![
                    int_part(local(3)),
                    text(" "),
                    int_part(local(4)),
                    text(" "),
                    int_part(local(5)),
                    text(" "),
                    int_part(local(6)),
                ],
            },
        ),
        print(INSTALLED, local(7)),
    ];
    let main = console_main(&locals, statements, exit_success());
    let bytes = emit_valid(&build(main));
    let (written, rest) = printed(&run_everywhere("wide", &bytes, &Host::Web));
    assert_eq!(written, "0 -1 1 -2\n");
    assert_eq!(rest, [exit_line(0)]);
}

#[test]
fn building_records_past_the_memory_limit_is_the_memory_defect_at_the_statement() {
    let mut locals = vec![("original", WIDE)];
    let mut statements = vec![let_(1, wide_record())];
    for index in 0..COPIES {
        locals.push(("copy", WIDE));
        statements.push(let_(
            2 + index as u32,
            update(local(1), vec![(0, int(index as i64))]),
        ));
    }
    let main = console_main(&locals, statements, exit_success());
    let bytes = emit_valid(&build(main));
    let events = run_everywhere("wide-limit", &bytes, &Host::Limited(LIMITED_PAGES));
    assert_eq!(
        events,
        [
            r#"{"event":"defect","end":{"kind":"defect","defect":{"rule":"memory.defect.memory","site":{"path":"app/main.tero","line":2,"column":1}}}}"#
        ]
    );
}

fn items(values: &[i64]) -> Expr {
    Expr::Array {
        ty: INTS,
        items: values
            .iter()
            .map(|value| Element::Item(int(*value)))
            .collect(),
    }
}

fn item(array: Operand, ty: TypeId, index: ArrayIndex) -> Expr {
    Expr::ArrayItem {
        value: array,
        ty,
        index,
    }
}

fn slice(array: Operand, skip_front: u32, skip_back: u32) -> Expr {
    Expr::ArraySlice {
        value: array,
        ty: INTS,
        skip_front,
        skip_back,
    }
}

fn length_name(array: Operand) -> Expr {
    let body = |text: &str| block(vec![], yield_operand(string(text)));
    let case = |length: u32, or_more: bool, text: &str| Case {
        test: CaseTest::ArrayLength { length, or_more },
        body: body(text),
    };
    Expr::Switch(Switch {
        on: array,
        on_type: INTS,
        cases: vec![
            case(0, false, "empty"),
            case(1, false, "one"),
            case(2, false, "two"),
            case(3, true, "many"),
        ],
        default: None,
        result: STRING,
    })
}

#[test]
fn array_items_and_slices_are_views_that_follow_the_stride_of_their_items() {
    let locals = [
        ("ints", INTS),
        ("flags", FLAGS),
        ("middle", INTS),
        ("tail", INTS),
        ("empty", INTS),
        ("second", INT),
        ("last", INT),
        ("first", INT),
        ("inner", INT),
        ("slice_last", INT),
        ("flag_front", BOOL),
        ("flag_back", BOOL),
        ("middle_name", STRING),
        ("tail_name", STRING),
        ("empty_name", STRING),
        ("whole_name", STRING),
        ("line", STRING),
        ("flags_line", STRING),
    ];
    let statements = vec![
        let_(1, items(&[10, 20, 30, 40])),
        let_(
            2,
            Expr::Array {
                ty: FLAGS,
                items: [true, false, true]
                    .iter()
                    .map(|flag| Element::Item(boolean(*flag)))
                    .collect(),
            },
        ),
        let_(3, slice(local(1), 1, 1)),
        let_(4, slice(local(1), 3, 0)),
        let_(5, slice(local(4), 1, 0)),
        let_(6, item(local(1), INTS, ArrayIndex::FromFront(1))),
        let_(7, item(local(1), INTS, ArrayIndex::FromBack(0))),
        let_(8, item(local(1), INTS, ArrayIndex::FromBack(3))),
        let_(9, item(local(3), INTS, ArrayIndex::FromFront(1))),
        let_(10, item(local(4), INTS, ArrayIndex::FromFront(0))),
        let_(11, item(local(2), FLAGS, ArrayIndex::FromFront(1))),
        let_(12, item(local(2), FLAGS, ArrayIndex::FromBack(0))),
        let_(13, length_name(local(3))),
        let_(14, length_name(local(4))),
        let_(15, length_name(local(5))),
        let_(16, length_name(local(1))),
        let_(
            17,
            Expr::Interpolate {
                parts: vec![
                    int_part(local(6)),
                    text(" "),
                    int_part(local(7)),
                    text(" "),
                    int_part(local(8)),
                    text(" "),
                    int_part(local(9)),
                    text(" "),
                    int_part(local(10)),
                ],
            },
        ),
        let_(
            18,
            Expr::Interpolate {
                parts: vec![
                    TextPart::Value {
                        value: local(11),
                        ty: BOOL,
                    },
                    text(" "),
                    TextPart::Value {
                        value: local(12),
                        ty: BOOL,
                    },
                    text(" "),
                    string_part(local(13)),
                    text(" "),
                    string_part(local(14)),
                    text(" "),
                    string_part(local(15)),
                    text(" "),
                    string_part(local(16)),
                ],
            },
        ),
        print(INSTALLED, local(17)),
        print(INSTALLED, local(18)),
    ];
    let main = console_main(&locals, statements, exit_success());
    let bytes = emit_valid(&build(main));
    let (written, rest) = printed(&run_everywhere("arrays", &bytes, &Host::Web));
    assert_eq!(written, "20 40 10 30 40\nfalse true two one empty many\n");
    assert_eq!(rest, [exit_line(0)]);
}
