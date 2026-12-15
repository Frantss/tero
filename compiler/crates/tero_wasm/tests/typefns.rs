mod support;

use support::*;
use tero_core::{
    Expr, FieldDef, Function, FunctionKind, Operand, Program, Stmt, TypeDef, TypeId, TypeKind,
    VariantDef,
};

const POINT: TypeId = TypeId(6);
const MODE: TypeId = TypeId(7);
const NAMES: TypeId = TypeId(8);
const POINTS: TypeId = TypeId(9);
const FLAT: TypeId = TypeId(10);
const BOXED: TypeId = TypeId(11);
const FAILURE: TypeId = TypeId(12);
const FLOAT: TypeId = TypeId(13);
const MARKER: TypeId = TypeId(14);
const TEXT_OPTION: TypeId = OPTION_STRING;

fn field(name: &str, ty: TypeId) -> FieldDef {
    FieldDef {
        name: name.to_string(),
        ty,
    }
}

fn variant(name: &str, fields: Vec<FieldDef>) -> VariantDef {
    VariantDef {
        name: name.to_string(),
        fields,
    }
}

fn named(name: &str, kind: TypeKind) -> TypeDef {
    TypeDef {
        name: name.to_string(),
        kind,
    }
}

fn value_types() -> Vec<TypeDef> {
    vec![
        named(
            "Point",
            TypeKind::Record {
                fields: vec![field("label", STRING), field("x", INT), field("ok", BOOL)],
            },
        ),
        named(
            "Mode",
            TypeKind::Sum {
                variants: vec![
                    variant("Off", vec![]),
                    variant("On", vec![field("level", INT)]),
                    variant("Named", vec![field("text", STRING), field("point", POINT)]),
                ],
            },
        ),
        named("Array", TypeKind::Array(STRING)),
        named("Array", TypeKind::Array(POINT)),
        named(
            "Flat",
            TypeKind::Sum {
                variants: vec![variant("Low", vec![]), variant("High", vec![])],
            },
        ),
        named(
            "Boxed",
            TypeKind::Sum {
                variants: vec![variant("Heavy", vec![field("weight", INT)])],
            },
        ),
        named(
            "Failure",
            TypeKind::Union {
                members: vec![FLAT, BOXED],
            },
        ),
        named("Float", TypeKind::Float),
        named("Marker", TypeKind::Record { fields: vec![] }),
    ]
}

fn probe(name: &str, params: &[(&str, TypeId)], result: TypeId) -> Function {
    let mut function = function(
        declared(name, params, &[], 0, result, None),
        block(vec![], tero_core::BlockEnd::Unreachable(main_span())),
    );
    function.kind = FunctionKind::Declared;
    function.instance.type_args = params.iter().map(|(_, ty)| *ty).collect();
    function
}

struct Main {
    locals: Vec<(String, TypeId)>,
    statements: Vec<Stmt>,
}

impl Main {
    fn new() -> Main {
        Main {
            locals: Vec::new(),
            statements: Vec::new(),
        }
    }

    fn bind(&mut self, ty: TypeId, value: Expr) -> Operand {
        self.locals.push((format!("v{}", self.locals.len()), ty));
        let index = self.locals.len() as u32;
        self.statements.push(let_(index, value));
        local(index)
    }

    fn probe_call(&mut self, function: u32, args: Vec<Operand>, result: TypeId) -> Operand {
        self.bind(result, Expr::Call(call(function, args, vec![], result)))
    }

    fn show(&mut self, text: Operand) {
        self.statements.push(print(INSTALLED, text));
    }
}

const INSTALLED: tero_core::EvidenceRef = tero_core::EvidenceRef::Installed(tero_core::RegionId(0));

const ROUNDTRIP: u32 = 1;
const LITERAL: u32 = 2;
const HASH_EQUAL: u32 = 3;
const COMPARE: u32 = 4;

fn probes_for(types: &[TypeId]) -> Vec<Function> {
    let mut functions = Vec::new();
    for (position, ty) in types.iter().enumerate() {
        let _ = position;
        functions.push(probe("probe_roundtrip", &[("value", *ty)], *ty));
        functions.push(probe("probe_literal", &[("value", *ty)], STRING));
        functions.push(probe(
            "probe_hash_equal",
            &[("first", *ty), ("second", *ty)],
            BOOL,
        ));
        functions.push(probe(
            "probe_compare",
            &[("first", *ty), ("second", *ty)],
            INT,
        ));
    }
    functions
}

fn function_index(ty: TypeId, which: u32, types: &[TypeId]) -> u32 {
    let position = types
        .iter()
        .position(|known| *known == ty)
        .expect("a probed type");
    1 + position as u32 * 4 + (which - 1)
}

fn run_events(main: Main, types: &[TypeId], name: &str) -> Vec<String> {
    let locals: Vec<(&str, TypeId)> = main
        .locals
        .iter()
        .map(|(name, ty)| (name.as_str(), *ty))
        .collect();
    let entry = console_main(&locals, main.statements, exit_success());
    let mut functions = vec![entry];
    functions.extend(probes_for(types));
    let mut built: Program = program(Vec::new(), 0);
    built.types.extend(value_types());
    built.functions = functions;
    built.finalize();
    let bytes = emit_valid(&built);
    run_everywhere(name, &bytes, &Host::Web)
}

fn run(main: Main, types: &[TypeId], name: &str) -> Vec<String> {
    let events = run_events(main, types, name);
    let (written, rest) = decode(&events);
    assert_eq!(rest, [exit_line(0)], "{name}");
    written.lines().map(str::to_string).collect()
}

fn decode(events: &[String]) -> (String, Vec<String>) {
    const OUTPUT: &str = r#"{"event":"output","stream":"stdout","text":""#;
    let mut written = String::new();
    let mut rest = Vec::new();
    for event in events {
        match event
            .strip_prefix(OUTPUT)
            .and_then(|tail| tail.strip_suffix(r#""}"#))
        {
            Some(text) => written.push_str(&unescape(text)),
            None => rest.push(event.clone()),
        }
    }
    (written, rest)
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

fn string_literal(text: &str) -> Operand {
    string(text)
}

fn point(main: &mut Main, label: &str, x: i64, ok: bool) -> Operand {
    main.bind(
        POINT,
        Expr::Record {
            ty: POINT,
            fields: vec![string_literal(label), int(x), boolean(ok)],
        },
    )
}

fn roundtrip_and_show(main: &mut Main, ty: TypeId, value: Operand, types: &[TypeId]) {
    show_roundtrip(main, ty, value, types, true);
}

fn show_roundtrip(main: &mut Main, ty: TypeId, value: Operand, types: &[TypeId], hashed: bool) {
    let moved = main.probe_call(
        function_index(ty, ROUNDTRIP, types),
        vec![value.clone()],
        ty,
    );
    let text = main.probe_call(
        function_index(ty, LITERAL, types),
        vec![moved.clone()],
        STRING,
    );
    let mut parts = vec![string_part(text)];
    if hashed {
        let same = main.probe_call(
            function_index(ty, HASH_EQUAL, types),
            vec![value, moved],
            BOOL,
        );
        parts.push(self::text(" "));
        parts.push(tero_core::TextPart::Value {
            value: same,
            ty: BOOL,
        });
    }
    let line = main.bind(STRING, Expr::Interpolate { parts });
    main.show(line);
}

#[test]
fn records_sums_arrays_and_unions_survive_a_copy_and_a_relocation() {
    let types = [
        POINT,
        MODE,
        NAMES,
        POINTS,
        FLAT,
        BOXED,
        FAILURE,
        TEXT_OPTION,
        MARKER,
    ];
    let mut main = Main::new();

    let tricky = point(&mut main, "a\"b{c\nd\te\\f", -5, true);
    roundtrip_and_show(&mut main, POINT, tricky, &types);

    let origin = point(&mut main, "origin", i64::MIN, false);
    roundtrip_and_show(&mut main, POINT, origin.clone(), &types);

    let off = main.bind(
        MODE,
        Expr::Variant {
            ty: MODE,
            variant: 0,
            fields: vec![],
        },
    );
    roundtrip_and_show(&mut main, MODE, off, &types);
    let level = main.bind(
        MODE,
        Expr::Variant {
            ty: MODE,
            variant: 1,
            fields: vec![int(3)],
        },
    );
    roundtrip_and_show(&mut main, MODE, level, &types);
    let named_mode = main.bind(
        MODE,
        Expr::Variant {
            ty: MODE,
            variant: 2,
            fields: vec![string_literal("t"), origin.clone()],
        },
    );
    roundtrip_and_show(&mut main, MODE, named_mode, &types);

    let none = main.bind(
        TEXT_OPTION,
        Expr::Variant {
            ty: TEXT_OPTION,
            variant: 0,
            fields: vec![],
        },
    );
    roundtrip_and_show(&mut main, TEXT_OPTION, none, &types);
    let some = main.bind(
        TEXT_OPTION,
        Expr::Variant {
            ty: TEXT_OPTION,
            variant: 1,
            fields: vec![string_literal("x")],
        },
    );
    roundtrip_and_show(&mut main, TEXT_OPTION, some, &types);

    let empty = main.bind(
        NAMES,
        Expr::Array {
            ty: NAMES,
            items: vec![],
        },
    );
    show_roundtrip(&mut main, NAMES, empty, &types, false);
    let names = main.bind(
        NAMES,
        Expr::Array {
            ty: NAMES,
            items: vec![
                tero_core::Element::Item(string_literal("ana")),
                tero_core::Element::Item(string_literal("bo")),
            ],
        },
    );
    show_roundtrip(&mut main, NAMES, names, &types, false);
    let second = point(&mut main, "second", 2, true);
    let points = main.bind(
        POINTS,
        Expr::Array {
            ty: POINTS,
            items: vec![
                tero_core::Element::Item(origin),
                tero_core::Element::Item(second),
            ],
        },
    );
    show_roundtrip(&mut main, POINTS, points, &types, false);

    let marker = main.bind(
        MARKER,
        Expr::Record {
            ty: MARKER,
            fields: vec![],
        },
    );
    roundtrip_and_show(&mut main, MARKER, marker, &types);

    let high = main.bind(
        FLAT,
        Expr::Variant {
            ty: FLAT,
            variant: 1,
            fields: vec![],
        },
    );
    roundtrip_and_show(&mut main, FLAT, high.clone(), &types);
    let heavy = main.bind(
        BOXED,
        Expr::Variant {
            ty: BOXED,
            variant: 0,
            fields: vec![int(9)],
        },
    );
    let first_member = main.bind(
        FAILURE,
        Expr::InjectUnion {
            ty: FAILURE,
            member: 0,
            value: high,
        },
    );
    roundtrip_and_show(&mut main, FAILURE, first_member, &types);
    let second_member = main.bind(
        FAILURE,
        Expr::InjectUnion {
            ty: FAILURE,
            member: 1,
            value: heavy,
        },
    );
    roundtrip_and_show(&mut main, FAILURE, second_member, &types);

    let lines = run(main, &types, "typefns-roundtrip");
    assert_eq!(
        lines,
        [
            r#"Point { label: "a\"b\{c\nd\te\\f", x: -5i, ok: true } true"#,
            r#"Point { label: "origin", x: -9_223_372_036_854_775_808i, ok: false } true"#,
            "Mode.Off true",
            "Mode.On { level: 3i } true",
            r#"Mode.Named { text: "t", point: Point { label: "origin", x: -9_223_372_036_854_775_808i, ok: false } } true"#,
            "Option.None true",
            r#"Option.Some { value: "x" } true"#,
            "[]",
            r#"["ana", "bo"]"#,
            r#"[Point { label: "origin", x: -9_223_372_036_854_775_808i, ok: false }, Point { label: "second", x: 2i, ok: true }]"#,
            "Marker {} true",
            "Flat.High true",
            "Flat.High true",
            "Boxed.Heavy { weight: 9i } true",
        ]
    );
}

fn show_number(main: &mut Main, value: Operand) {
    let line = main.bind(
        STRING,
        Expr::Interpolate {
            parts: vec![int_part(value)],
        },
    );
    main.show(line);
}

fn show_flag(main: &mut Main, value: Operand) {
    let line = main.bind(
        STRING,
        Expr::Interpolate {
            parts: vec![tero_core::TextPart::Value { value, ty: BOOL }],
        },
    );
    main.show(line);
}

fn float(value: f64) -> Operand {
    Operand::Literal(tero_core::Literal::Float(value))
}

#[test]
fn ordering_follows_the_reference_for_ints_text_bools_and_floats() {
    let types = [INT, STRING, BOOL, FLOAT];
    let mut main = Main::new();
    let compare = |main: &mut Main, ty: TypeId, first: Operand, second: Operand| {
        let result = main.probe_call(
            function_index(ty, COMPARE, &types),
            vec![first, second],
            INT,
        );
        show_number(main, result);
    };
    compare(&mut main, INT, int(1), int(2));
    compare(&mut main, INT, int(2), int(2));
    compare(&mut main, INT, int(3), int(2));
    compare(&mut main, INT, int(i64::MIN), int(i64::MAX));
    compare(&mut main, STRING, string("a"), string("b"));
    compare(&mut main, STRING, string("pear"), string("pea"));
    compare(&mut main, STRING, string("pea"), string("pear"));
    compare(&mut main, STRING, string(""), string(""));
    compare(&mut main, STRING, string("Z"), string("a"));
    compare(&mut main, BOOL, boolean(false), boolean(true));
    compare(&mut main, BOOL, boolean(true), boolean(false));
    compare(&mut main, FLOAT, float(-0.0), float(0.0));
    compare(&mut main, FLOAT, float(0.0), float(-0.0));
    compare(&mut main, FLOAT, float(1.5), float(1.5));
    compare(&mut main, FLOAT, float(-2.5), float(-1.5));
    compare(&mut main, FLOAT, float(-1.5), float(-2.5));
    compare(&mut main, FLOAT, float(f64::INFINITY), float(1e308));
    compare(&mut main, FLOAT, float(f64::NEG_INFINITY), float(-1e308));
    let lines = run(main, &types, "typefns-compare");
    assert_eq!(
        lines,
        [
            "-1", "0", "1", "-1", "-1", "1", "-1", "0", "-1", "-1", "1", "-1", "1", "0", "-1", "1",
            "1", "-1"
        ]
    );
}

#[test]
fn equal_values_hash_alike_and_different_values_do_not() {
    let types = [POINT, STRING, FAILURE, FLAT, BOXED];
    let mut main = Main::new();
    let first = point(&mut main, "same", 1, true);
    let twin = point(&mut main, "same", 1, true);
    let other_text = point(&mut main, "other", 1, true);
    let other_number = point(&mut main, "same", 2, true);
    let other_flag = point(&mut main, "same", 1, false);
    for second in [twin, other_text, other_number, other_flag] {
        let flag = main.probe_call(
            function_index(POINT, HASH_EQUAL, &types),
            vec![first.clone(), second],
            BOOL,
        );
        show_flag(&mut main, flag);
    }
    let heavy = |main: &mut Main, weight: i64| {
        let boxed = main.bind(
            BOXED,
            Expr::Variant {
                ty: BOXED,
                variant: 0,
                fields: vec![int(weight)],
            },
        );
        main.bind(
            FAILURE,
            Expr::InjectUnion {
                ty: FAILURE,
                member: 1,
                value: boxed,
            },
        )
    };
    let high = main.bind(
        FLAT,
        Expr::Variant {
            ty: FLAT,
            variant: 1,
            fields: vec![],
        },
    );
    let flat_member = main.bind(
        FAILURE,
        Expr::InjectUnion {
            ty: FAILURE,
            member: 0,
            value: high,
        },
    );
    let nine = heavy(&mut main, 9);
    let nine_again = heavy(&mut main, 9);
    let ten = heavy(&mut main, 10);
    for (left, right) in [
        (nine.clone(), nine_again),
        (nine.clone(), ten),
        (nine, flat_member),
    ] {
        let flag = main.probe_call(
            function_index(FAILURE, HASH_EQUAL, &types),
            vec![left, right],
            BOOL,
        );
        show_flag(&mut main, flag);
    }
    let lines = run(main, &types, "typefns-hash");
    assert_eq!(
        lines,
        ["true", "false", "false", "false", "true", "false", "false"]
    );
}

fn equality(main: &mut Main, ty: TypeId, first: Operand, second: Operand) {
    let flag = main.bind(
        BOOL,
        Expr::Prim {
            op: tero_core::PrimOp::Equal(ty),
            args: vec![first, second],
            defect: None,
        },
    );
    show_flag(main, flag);
}

#[test]
fn equality_on_unions_sums_and_records_compares_the_members_and_their_fields() {
    let mut main = Main::new();
    let high = main.bind(
        FLAT,
        Expr::Variant {
            ty: FLAT,
            variant: 1,
            fields: vec![],
        },
    );
    let low = main.bind(
        FLAT,
        Expr::Variant {
            ty: FLAT,
            variant: 0,
            fields: vec![],
        },
    );
    equality(&mut main, FLAT, high.clone(), high.clone());
    equality(&mut main, FLAT, high.clone(), low.clone());
    let wrap = |main: &mut Main, member: u32, value: Operand| {
        main.bind(
            FAILURE,
            Expr::InjectUnion {
                ty: FAILURE,
                member,
                value,
            },
        )
    };
    let boxed = |main: &mut Main, weight: i64| {
        main.bind(
            BOXED,
            Expr::Variant {
                ty: BOXED,
                variant: 0,
                fields: vec![int(weight)],
            },
        )
    };
    let high_member = wrap(&mut main, 0, high);
    let low_member = wrap(&mut main, 0, low);
    let boxed_nine = boxed(&mut main, 9);
    let boxed_nine_member = wrap(&mut main, 1, boxed_nine);
    let boxed_eight = boxed(&mut main, 8);
    let boxed_eight_member = wrap(&mut main, 1, boxed_eight);
    let boxed_nine_again = boxed(&mut main, 9);
    let boxed_nine_again_member = wrap(&mut main, 1, boxed_nine_again);
    equality(&mut main, FAILURE, high_member.clone(), high_member.clone());
    equality(&mut main, FAILURE, high_member.clone(), low_member);
    equality(&mut main, FAILURE, high_member, boxed_nine_member.clone());
    equality(
        &mut main,
        FAILURE,
        boxed_nine_member.clone(),
        boxed_eight_member,
    );
    equality(
        &mut main,
        FAILURE,
        boxed_nine_member,
        boxed_nine_again_member,
    );
    let first = point(&mut main, "p", 1, true);
    let second = point(&mut main, "p", 1, true);
    let third = point(&mut main, "p", 1, false);
    equality(&mut main, POINT, first.clone(), second);
    equality(&mut main, POINT, first, third);
    let lines = run(main, &[], "typefns-equality");
    assert_eq!(
        lines,
        [
            "true", "false", "true", "false", "false", "false", "true", "true", "false"
        ]
    );
}

#[test]
fn equality_on_empty_arrays_is_true_and_on_different_lengths_false() {
    let mut main = Main::new();
    let first = main.bind(
        NAMES,
        Expr::Array {
            ty: NAMES,
            items: vec![],
        },
    );
    let second = main.bind(
        NAMES,
        Expr::Array {
            ty: NAMES,
            items: vec![],
        },
    );
    let third = main.bind(
        NAMES,
        Expr::Array {
            ty: NAMES,
            items: vec![tero_core::Element::Item(string_literal("a"))],
        },
    );
    equality(&mut main, NAMES, first.clone(), second);
    equality(&mut main, NAMES, first, third);
    let lines = run(main, &[], "typefns-collections");
    assert_eq!(lines, ["true", "false"]);
}
