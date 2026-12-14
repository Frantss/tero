mod support;

use support::*;
use tero_base::calendar::days_from_civil;
use tero_base::text::time_value_text;
use tero_base::{CalendarDate, DurationValue, TimeOfDay, TimeValue};
use tero_core::{
    BlockEnd, DefectSite, EvidenceRef, Expr, FieldDef, Function, FunctionKind, Literal, Operand,
    PrimOp, Program, RegionId, Stmt, TextPart, TimeKind, TypeDef, TypeId, TypeKind,
};
use tero_wasm::EmitError;

const INSTANT: TypeId = TypeId(6);
const ZONED: TypeId = TypeId(7);
const DATE_TIME: TypeId = TypeId(8);
const DATE: TypeId = TypeId(9);
const CLOCK: TypeId = TypeId(10);
const YEAR_MONTH: TypeId = TypeId(11);
const MONTH_DAY: TypeId = TypeId(12);
const DURATION: TypeId = TypeId(13);
const ZONE: TypeId = TypeId(14);
const APPOINTMENT: TypeId = TypeId(15);
const ALL: [TypeId; 10] = [
    INSTANT,
    ZONED,
    DATE_TIME,
    DATE,
    CLOCK,
    YEAR_MONTH,
    MONTH_DAY,
    DURATION,
    ZONE,
    APPOINTMENT,
];
const INSTALLED: EvidenceRef = EvidenceRef::Installed(RegionId(0));
const ROUNDTRIP: u32 = 1;
const LITERAL: u32 = 2;
const HASH_EQUAL: u32 = 3;
const COMPARE: u32 = 4;

fn time_types() -> Vec<TypeDef> {
    let named = |name: &str, kind: TimeKind| TypeDef {
        name: name.to_string(),
        kind: TypeKind::Time(kind),
    };
    let field = |name: &str, ty: TypeId| FieldDef {
        name: name.to_string(),
        ty,
    };
    vec![
        named("Instant", TimeKind::Instant),
        named("ZonedDateTime", TimeKind::ZonedDateTime),
        named("DateTime", TimeKind::DateTime),
        named("Date", TimeKind::Date),
        named("Time", TimeKind::Time),
        named("YearMonth", TimeKind::YearMonth),
        named("MonthDay", TimeKind::MonthDay),
        named("Duration", TimeKind::Duration),
        named("TimeZone", TimeKind::TimeZone),
        TypeDef {
            name: "Appointment".to_string(),
            kind: TypeKind::Record {
                fields: vec![
                    field("id", INT),
                    field("at", ZONED),
                    field("zone", ZONE),
                    field("length", DURATION),
                    field("day", DATE),
                ],
            },
        },
    ]
}

fn epoch(year: i32, month: u8, day: u8, seconds: i64, nanoseconds: i128) -> i128 {
    (i128::from(days_from_civil(year, month, day)) * 86_400 + i128::from(seconds)) * 1_000_000_000
        + nanoseconds
}

fn date(year: i32, month: u8, day: u8) -> CalendarDate {
    CalendarDate { year, month, day }
}

fn clock(hour: u8, minute: u8, second: u8, nanosecond: u32) -> TimeOfDay {
    TimeOfDay {
        hour,
        minute,
        second,
        nanosecond,
    }
}

fn instant(epoch_nanoseconds: i128) -> TimeValue {
    TimeValue::Instant { epoch_nanoseconds }
}

fn zoned(epoch_nanoseconds: i128, offset_seconds: i32, zone: &str) -> TimeValue {
    TimeValue::ZonedDateTime {
        epoch_nanoseconds,
        offset_seconds,
        zone: zone.to_string(),
    }
}

fn duration(edit: impl FnOnce(&mut DurationValue)) -> TimeValue {
    let mut value = DurationValue::default();
    edit(&mut value);
    TimeValue::Duration(value)
}

fn type_of(value: &TimeValue) -> TypeId {
    match value {
        TimeValue::Instant { .. } => INSTANT,
        TimeValue::ZonedDateTime { .. } => ZONED,
        TimeValue::DateTime(..) => DATE_TIME,
        TimeValue::Date(_) => DATE,
        TimeValue::Time(_) => CLOCK,
        TimeValue::YearMonth { .. } => YEAR_MONTH,
        TimeValue::MonthDay { .. } => MONTH_DAY,
        TimeValue::Duration(_) => DURATION,
        TimeValue::TimeZone(_) => ZONE,
    }
}

fn literal(value: &TimeValue) -> Operand {
    Operand::Literal(Literal::Time(value.clone()))
}

fn samples() -> Vec<TimeValue> {
    vec![
        instant(epoch(2026, 12, 14, 8 * 3_600, 500)),
        instant(-1_500_000_000),
        zoned(epoch(2026, 12, 14, 8 * 3_600, 0), 3_600, "Europe/Madrid"),
        zoned(epoch(2026, 7, 1, 0, 123_000_000), -5 * 3_600, "-05:00"),
        TimeValue::DateTime(date(2026, 12, 14), clock(9, 0, 30, 250_000_000)),
        TimeValue::DateTime(date(-271_821, 4, 19), clock(0, 0, 0, 1)),
        TimeValue::Date(date(2026, 12, 14)),
        TimeValue::Date(date(275_760, 9, 13)),
        TimeValue::Time(clock(23, 59, 59, 999_999_999)),
        TimeValue::Time(clock(0, 0, 0, 0)),
        TimeValue::YearMonth {
            year: 2026,
            month: 12,
        },
        TimeValue::MonthDay { month: 2, day: 29 },
        duration(|value| {
            value.hours = 2;
            value.minutes = 30;
        }),
        duration(|value| {
            value.years = -1;
            value.days = -10;
            value.nanoseconds = -1;
        }),
        duration(|_| {}),
        TimeValue::TimeZone("Europe/Madrid".to_string()),
        TimeValue::TimeZone("+01:00".to_string()),
    ]
}

fn probe(name: &str, params: &[(&str, TypeId)], result: TypeId) -> Function {
    let mut function = function(
        declared(name, params, &[], 0, result, None),
        block(vec![], BlockEnd::Unreachable(main_span())),
    );
    function.kind = FunctionKind::Declared;
    function.instance.type_args = params.iter().map(|(_, ty)| *ty).collect();
    function
}

fn probes(types: &[TypeId]) -> Vec<Function> {
    let mut functions = Vec::new();
    for ty in types {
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

fn function_index(ty: TypeId, which: u32) -> u32 {
    let position = ALL.iter().position(|known| *known == ty).expect("a type");
    1 + position as u32 * 4 + (which - 1)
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
        self.bind_at(ty, value, main_span())
    }

    fn bind_at(&mut self, ty: TypeId, value: Expr, span: tero_base::Span) -> Operand {
        self.locals.push((format!("v{}", self.locals.len()), ty));
        let index = self.locals.len() as u32;
        self.statements.push(Stmt::Let {
            local: tero_core::LocalId(index),
            value,
            span,
        });
        local(index)
    }

    fn probe_call(
        &mut self,
        which: u32,
        ty: TypeId,
        args: Vec<Operand>,
        result: TypeId,
    ) -> Operand {
        self.bind(
            result,
            Expr::Call(call(function_index(ty, which), args, vec![], result)),
        )
    }

    fn compare(&mut self, op: PrimOp, first: Operand, second: Operand) -> Operand {
        self.bind(
            BOOL,
            Expr::Prim {
                op,
                args: vec![first, second],
                defect: None,
            },
        )
    }

    fn show(&mut self, parts: Vec<TextPart>) {
        let line = self.bind(STRING, Expr::Interpolate { parts });
        self.statements.push(print(INSTALLED, line));
    }

    fn finish(self) -> Program {
        let locals: Vec<(&str, TypeId)> = self
            .locals
            .iter()
            .map(|(name, ty)| (name.as_str(), *ty))
            .collect();
        let entry = console_main(&locals, self.statements, exit_success());
        let mut built = program(Vec::new(), 0);
        built.types.extend(time_types());
        built.functions = vec![entry];
        built.functions.extend(probes(&ALL));
        built.functions.push(probe("probe_stack_top", &[], INT));
        built.finalize();
        built
    }
}

fn value_part(operand: Operand, ty: TypeId) -> TextPart {
    TextPart::Value { value: operand, ty }
}

fn run(main: Main, name: &str) -> (String, Vec<String>) {
    let bytes = emit_valid(&main.finish());
    printed(&run_everywhere(name, &bytes, &Host::Web))
}

fn lines(written: &str) -> Vec<String> {
    written.lines().map(str::to_string).collect()
}

#[test]
fn every_time_type_survives_a_copy_and_a_relocation_and_prints_as_temporal_does() {
    let mut main = Main::new();
    let mut expected = Vec::new();
    for value in samples() {
        let ty = type_of(&value);
        let moved = main.probe_call(ROUNDTRIP, ty, vec![literal(&value)], ty);
        let same = main.compare(PrimOp::Equal(ty), moved.clone(), literal(&value));
        let hashed = main.probe_call(HASH_EQUAL, ty, vec![literal(&value), moved.clone()], BOOL);
        main.show(vec![
            value_part(moved, ty),
            text(" "),
            value_part(same, BOOL),
            text(" "),
            value_part(hashed, BOOL),
        ]);
        expected.push(format!("{} true true", time_value_text(&value)));
    }
    let (written, rest) = run(main, "time-roundtrip");
    assert_eq!(lines(&written), expected);
    assert_eq!(rest, [exit_line(0)]);
}

#[test]
fn a_record_that_holds_every_kind_of_time_value_is_copied_whole() {
    let at = zoned(epoch(2026, 12, 14, 8 * 3_600, 0), 3_600, "Europe/Madrid");
    let zone = TimeValue::TimeZone("America/Lima".to_string());
    let length = duration(|value| value.minutes = 90);
    let day = TimeValue::Date(date(2026, 12, 14));
    let mut main = Main::new();
    let appointment = main.bind(
        APPOINTMENT,
        Expr::Record {
            ty: APPOINTMENT,
            fields: vec![
                int(7),
                literal(&at),
                literal(&zone),
                literal(&length),
                literal(&day),
            ],
        },
    );
    let moved = main.probe_call(
        ROUNDTRIP,
        APPOINTMENT,
        vec![appointment.clone()],
        APPOINTMENT,
    );
    let same = main.compare(PrimOp::Equal(APPOINTMENT), moved.clone(), appointment);
    let hashed = main.probe_call(
        HASH_EQUAL,
        APPOINTMENT,
        vec![moved.clone(), moved.clone()],
        BOOL,
    );
    let mut parts = Vec::new();
    for (index, (ty, value)) in [
        (ZONED, &at),
        (ZONE, &zone),
        (DURATION, &length),
        (DATE, &day),
    ]
    .into_iter()
    .enumerate()
    {
        let field = main.bind(
            ty,
            Expr::Field {
                value: moved.clone(),
                ty: APPOINTMENT,
                field: index as u32 + 1,
            },
        );
        parts.push(value_part(field, ty));
        parts.push(text(" "));
        let _ = value;
    }
    parts.push(value_part(same, BOOL));
    parts.push(text(" "));
    parts.push(value_part(hashed, BOOL));
    main.show(parts);
    let (written, rest) = run(main, "time-record");
    assert_eq!(
        written,
        format!(
            "{} {} {} {} true true\n",
            time_value_text(&at),
            time_value_text(&zone),
            time_value_text(&length),
            time_value_text(&day)
        )
    );
    assert_eq!(rest, [exit_line(0)]);
}

#[test]
fn equality_follows_field_by_field_as_temporal_equals_does() {
    let moment = epoch(2026, 12, 14, 8 * 3_600, 0);
    let hour = duration(|value| value.hours = 1);
    let minutes = duration(|value| value.minutes = 60);
    let pairs: Vec<(TimeValue, TimeValue, bool)> = vec![
        (instant(moment), instant(moment), true),
        (instant(moment), instant(moment + 1), false),
        (instant(-1), instant(-1), true),
        (
            zoned(moment, 3_600, "Europe/Madrid"),
            zoned(moment, 3_600, "Europe/Madrid"),
            true,
        ),
        (
            zoned(moment, 3_600, "Europe/Madrid"),
            zoned(moment, 0, "UTC"),
            false,
        ),
        (
            zoned(moment, 3_600, "Europe/Madrid"),
            zoned(moment + 1, 3_600, "Europe/Madrid"),
            false,
        ),
        (
            TimeValue::DateTime(date(2026, 12, 14), clock(9, 0, 0, 0)),
            TimeValue::DateTime(date(2026, 12, 14), clock(9, 0, 0, 0)),
            true,
        ),
        (
            TimeValue::DateTime(date(2026, 12, 14), clock(9, 0, 0, 0)),
            TimeValue::DateTime(date(2026, 12, 14), clock(9, 0, 0, 1)),
            false,
        ),
        (
            TimeValue::Date(date(2026, 12, 14)),
            TimeValue::Date(date(2026, 12, 14)),
            true,
        ),
        (
            TimeValue::Date(date(2026, 12, 14)),
            TimeValue::Date(date(2026, 12, 13)),
            false,
        ),
        (
            TimeValue::Time(clock(9, 0, 0, 5)),
            TimeValue::Time(clock(9, 0, 0, 5)),
            true,
        ),
        (
            TimeValue::Time(clock(9, 0, 0, 5)),
            TimeValue::Time(clock(9, 0, 1, 5)),
            false,
        ),
        (
            TimeValue::YearMonth {
                year: 2026,
                month: 12,
            },
            TimeValue::YearMonth {
                year: 2026,
                month: 12,
            },
            true,
        ),
        (
            TimeValue::YearMonth {
                year: 2026,
                month: 12,
            },
            TimeValue::YearMonth {
                year: 2025,
                month: 12,
            },
            false,
        ),
        (
            TimeValue::MonthDay { month: 12, day: 14 },
            TimeValue::MonthDay { month: 12, day: 14 },
            true,
        ),
        (
            TimeValue::MonthDay { month: 12, day: 14 },
            TimeValue::MonthDay { month: 12, day: 15 },
            false,
        ),
        (hour.clone(), hour.clone(), true),
        (hour, minutes, false),
        (duration(|_| {}), duration(|_| {}), true),
        (
            TimeValue::TimeZone("Europe/Madrid".to_string()),
            TimeValue::TimeZone("Europe/Madrid".to_string()),
            true,
        ),
        (
            TimeValue::TimeZone("Europe/Madrid".to_string()),
            TimeValue::TimeZone("Europe/Lisbon".to_string()),
            false,
        ),
        (
            TimeValue::TimeZone("+01:00".to_string()),
            TimeValue::TimeZone("+02:00".to_string()),
            false,
        ),
        (
            TimeValue::TimeZone("UTC".to_string()),
            TimeValue::TimeZone("UT".to_string()),
            false,
        ),
    ];
    let mut main = Main::new();
    let mut expected = Vec::new();
    for (first, second, equal) in &pairs {
        let ty = type_of(first);
        let same = main.compare(PrimOp::Equal(ty), literal(first), literal(second));
        let different = main.compare(PrimOp::NotEqual(ty), literal(first), literal(second));
        main.show(vec![
            value_part(same, BOOL),
            text(" "),
            value_part(different, BOOL),
        ]);
        expected.push(format!("{equal} {}", !equal));
    }
    let (written, rest) = run(main, "time-equality");
    assert_eq!(lines(&written), expected);
    assert_eq!(rest, [exit_line(0)]);
}

#[test]
fn ordering_follows_the_moment_the_calendar_and_the_length() {
    let moment = epoch(2026, 12, 14, 8 * 3_600, 0);
    let hour = duration(|value| value.hours = 1);
    let minutes = duration(|value| value.minutes = 60);
    let pairs: Vec<(TimeValue, TimeValue, i32)> = vec![
        (instant(moment), instant(moment), 0),
        (instant(moment), instant(moment + 1), -1),
        (instant(-1), instant(0), -1),
        (instant(-1_500_000_000), instant(-1_000_000_000), -1),
        (instant(5), instant(-5), 1),
        (
            zoned(moment, 3_600, "Europe/Madrid"),
            zoned(moment, 0, "UTC"),
            0,
        ),
        (
            zoned(moment, 3_600, "Europe/Madrid"),
            zoned(moment - 1, 3_600, "Europe/Madrid"),
            1,
        ),
        (
            TimeValue::DateTime(date(2026, 12, 14), clock(9, 0, 0, 0)),
            TimeValue::DateTime(date(2026, 12, 14), clock(9, 0, 0, 1)),
            -1,
        ),
        (
            TimeValue::DateTime(date(2026, 12, 15), clock(0, 0, 0, 0)),
            TimeValue::DateTime(date(2026, 12, 14), clock(23, 59, 59, 999_999_999)),
            1,
        ),
        (
            TimeValue::DateTime(date(-5, 1, 1), clock(0, 0, 0, 0)),
            TimeValue::DateTime(date(5, 1, 1), clock(0, 0, 0, 0)),
            -1,
        ),
        (
            TimeValue::Date(date(2026, 12, 14)),
            TimeValue::Date(date(2026, 12, 14)),
            0,
        ),
        (
            TimeValue::Date(date(2027, 1, 1)),
            TimeValue::Date(date(2026, 12, 31)),
            1,
        ),
        (
            TimeValue::Date(date(2026, 2, 1)),
            TimeValue::Date(date(2026, 11, 1)),
            -1,
        ),
        (
            TimeValue::Time(clock(9, 0, 0, 0)),
            TimeValue::Time(clock(9, 0, 0, 1)),
            -1,
        ),
        (
            TimeValue::Time(clock(10, 0, 0, 0)),
            TimeValue::Time(clock(9, 59, 59, 999_999_999)),
            1,
        ),
        (
            TimeValue::YearMonth {
                year: 2026,
                month: 12,
            },
            TimeValue::YearMonth {
                year: 2026,
                month: 11,
            },
            1,
        ),
        (
            TimeValue::YearMonth {
                year: 2025,
                month: 12,
            },
            TimeValue::YearMonth {
                year: 2026,
                month: 1,
            },
            -1,
        ),
        (hour.clone(), minutes, 0),
        (hour.clone(), duration(|value| value.hours = 2), -1),
        (
            duration(|value| value.days = 1),
            duration(|value| value.hours = 23),
            1,
        ),
        (
            duration(|value| {
                value.hours = -1;
                value.minutes = -30;
            }),
            duration(|value| value.minutes = -90),
            0,
        ),
        (
            duration(|value| value.months = 1),
            duration(|value| value.months = 1),
            0,
        ),
        (
            duration(|value| value.months = 1),
            duration(|value| value.days = 31),
            tero_abi::DURATION_UNORDERED,
        ),
    ];
    let mut main = Main::new();
    let mut expected = Vec::new();
    for (first, second, order) in &pairs {
        let ty = type_of(first);
        let result = main.probe_call(COMPARE, ty, vec![literal(first), literal(second)], INT);
        main.show(vec![int_part(result)]);
        expected.push(order.to_string());
    }
    let (written, rest) = run(main, "time-ordering");
    assert_eq!(lines(&written), expected);
    assert_eq!(rest, [exit_line(0)]);
}

fn duration_comparison(op: PrimOp, first: &TimeValue, second: &TimeValue) -> Program {
    let mut main = Main::new();
    let site = span(0, 5);
    let result = main.bind_at(
        BOOL,
        Expr::Prim {
            op,
            args: vec![literal(first), literal(second)],
            defect: Some(DefectSite {
                rule: tero_rules::expressions::comparison::DURATION_ORDER,
                span: site,
            }),
        },
        main_span(),
    );
    main.show(vec![value_part(result, BOOL)]);
    main.finish()
}

#[test]
fn ordering_durations_with_calendar_units_is_a_defect_unless_they_are_equal_unit_by_unit() {
    let month = duration(|value| value.months = 1);
    let days = duration(|value| value.days = 31);
    for op in [
        PrimOp::Less(DURATION),
        PrimOp::LessEqual(DURATION),
        PrimOp::Greater(DURATION),
        PrimOp::GreaterEqual(DURATION),
    ] {
        let bytes = emit_valid(&duration_comparison(op, &month, &days));
        let (written, rest) = printed(&run_everywhere("duration-defect", &bytes, &Host::Web));
        assert_eq!(written, "", "{op:?}");
        assert_eq!(
            rest,
            [
                r#"{"event":"defect","end":{"kind":"defect","defect":{"rule":"expressions.comparison.duration_order","site":{"path":"app/main.tero","line":1,"column":1}}}}"#
            ],
            "{op:?}"
        );
    }
    let bytes = emit_valid(&duration_comparison(
        PrimOp::LessEqual(DURATION),
        &month,
        &month,
    ));
    let (written, rest) = printed(&run_everywhere("duration-equal", &bytes, &Host::Web));
    assert_eq!(written, "true\n");
    assert_eq!(rest, [exit_line(0)]);
}

#[test]
fn the_literal_text_of_a_time_value_is_its_literal_where_the_language_has_one() {
    let mut main = Main::new();
    let mut expected = Vec::new();
    for value in samples() {
        let ty = type_of(&value);
        if matches!(ty, INSTANT | DATE_TIME | DATE | CLOCK) {
            let text = main.probe_call(LITERAL, ty, vec![literal(&value)], STRING);
            main.show(vec![string_part(text)]);
            expected.push(format!("@{}", time_value_text(&value)));
        }
    }
    let (written, rest) = run(main, "time-literal-text");
    assert_eq!(lines(&written), expected);
    assert_eq!(rest, [exit_line(0)]);
}

#[test]
fn the_literal_text_of_a_time_type_without_a_literal_stops_at_the_construct() {
    for ty in [ZONED, YEAR_MONTH, MONTH_DAY, DURATION, ZONE] {
        let value = samples()
            .into_iter()
            .find(|value| type_of(value) == ty)
            .expect("a sample");
        let mut main = Main::new();
        let call_span = span(3, 9);
        let text = main.bind_at(
            STRING,
            Expr::Call({
                let mut probed = call(
                    function_index(ty, LITERAL),
                    vec![literal(&value)],
                    vec![],
                    STRING,
                );
                probed.span = call_span;
                probed
            }),
            main_span(),
        );
        main.show(vec![string_part(text)]);
        let error = tero_wasm::emit(&main.finish(), &sources()).expect_err("no literal form");
        let EmitError::NotImplemented { feature, span } = error else {
            panic!("an unsupported feature, not {error:?}");
        };
        assert!(feature.contains("literal text"), "{feature}");
        assert_eq!(span, Some(call_span), "{ty:?}");
    }
}

fn stack_top(main: &mut Main) -> Operand {
    let index = 1 + ALL.len() as u32 * 4;
    main.bind(INT, Expr::Call(call(index, vec![], vec![], INT)))
}

#[test]
fn a_copy_of_a_zone_moves_the_storage_of_its_name() {
    let cases = [
        (
            zoned(epoch(2026, 12, 14, 0, 0), 3_600, "Europe/Madrid"),
            ZONED,
            32,
        ),
        (TimeValue::TimeZone("America/Lima".to_string()), ZONE, 16),
        (TimeValue::TimeZone("A".repeat(200)), ZONE, 16),
        (TimeValue::Date(date(2026, 12, 14)), DATE, 8),
    ];
    for (value, ty, block) in cases {
        let name = match &value {
            TimeValue::ZonedDateTime { zone, .. } | TimeValue::TimeZone(zone) => zone.len(),
            _ => 0,
        };
        let storage = if name == 0 {
            0
        } else {
            (8 + name).next_multiple_of(8)
        };
        let mut main = Main::new();
        let before = stack_top(&mut main);
        main.probe_call(ROUNDTRIP, ty, vec![literal(&value)], ty);
        let after = stack_top(&mut main);
        main.show(vec![int_part(before), text(" "), int_part(after)]);
        let (written, rest) = run(main, "time-name-copy");
        let numbers: Vec<i64> = written
            .split_whitespace()
            .map(|number| number.parse().expect("a number"))
            .collect();
        assert_eq!(
            numbers[1] - numbers[0],
            if name == 0 { 0 } else { block } + 2 * (block + storage as i64),
            "{value:?}"
        );
        assert_eq!(rest, [exit_line(0)]);
    }
}

fn many_dates(count: usize) -> Main {
    let mut main = Main::new();
    let day = TimeValue::Date(date(2026, 12, 14));
    let mut parts = Vec::new();
    let before = stack_top(&mut main);
    for _ in 0..count {
        let moved = main.probe_call(ROUNDTRIP, DATE, vec![literal(&day)], DATE);
        parts.push(value_part(moved, DATE));
        parts.push(text(","));
    }
    let after_values = stack_top(&mut main);
    let line = main.bind(STRING, Expr::Interpolate { parts });
    let after_text = stack_top(&mut main);
    main.statements.push(print(INSTALLED, line));
    main.show(vec![
        int_part(before),
        text(" "),
        int_part(after_values),
        text(" "),
        int_part(after_text),
    ]);
    main
}

fn bytes_of(count: usize) -> usize {
    emit_valid(&many_dates(count).finish()).len()
}

#[test]
fn interpolating_more_time_values_grows_the_code_and_the_text_linearly() {
    let [small, medium, large] = [4, 8, 16].map(bytes_of);
    assert!(
        2 * (large - medium) <= 5 * (medium - small),
        "{small} {medium} {large}"
    );
    for count in [4usize, 8, 16] {
        let (written, rest) = run(many_dates(count), "time-many");
        let numbers: Vec<i64> = written
            .lines()
            .last()
            .expect("a line")
            .split_whitespace()
            .map(|number| number.parse().expect("a number"))
            .collect();
        assert_eq!(rest, [exit_line(0)]);
        let text_bytes = (8 + 11 * count).next_multiple_of(8) as i64;
        assert_eq!(numbers[2] - numbers[1], text_bytes, "{count}");
    }
}
