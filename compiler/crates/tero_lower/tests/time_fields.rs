mod support;

use support::*;
use tero_library::{FieldKind, IntrinsicType, time_fields};

const KINDS: [(&str, IntrinsicType); 9] = [
    ("Instant", IntrinsicType::Instant),
    ("ZonedDateTime", IntrinsicType::ZonedDateTime),
    ("DateTime", IntrinsicType::DateTime),
    ("Date", IntrinsicType::Date),
    ("Time", IntrinsicType::Time),
    ("YearMonth", IntrinsicType::YearMonth),
    ("MonthDay", IntrinsicType::MonthDay),
    ("Duration", IntrinsicType::Duration),
    ("TimeZone", IntrinsicType::TimeZone),
];

fn result_name(kind: FieldKind) -> &'static str {
    match kind {
        FieldKind::Int => "Int",
        FieldKind::Bool => "Bool",
        FieldKind::String => "String",
        FieldKind::TimeZone => "TimeZone",
    }
}

fn lowered(source: &str) -> tero_core::Program {
    let mut project = read_program("hello");
    project.insert("app/main.tero", source);
    let compilation = tero_driver::compile_rooted(
        &project,
        tero_base::BuildMode::Program,
        tero_driver::Stop::AfterLower,
        tero_base::Roots::Every,
    );
    let rendered: Vec<String> = compilation
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(&compilation.sources))
        .collect();
    assert!(rendered.is_empty(), "{rendered:#?}");
    compilation.core.expect("a lowered program")
}

fn every_getter() -> String {
    let mut source = String::new();
    for (name, intrinsic) in KINDS {
        for field in time_fields(intrinsic) {
            source.push_str(&format!(
                "fn read_{}_{}(value: {name}) -> {} {{\n  return value.{};\n}}\n\n",
                name.to_lowercase(),
                field.name,
                result_name(field.kind),
                field.name
            ));
        }
    }
    source.push_str("fn main() -> ExitCode {\n  return ExitCode.Success;\n}\n");
    source
}

fn reads(program: &tero_core::Program) -> Vec<(tero_core::TimeKind, u32)> {
    let mut found = Vec::new();
    for function in &program.functions {
        collect(&function.body, program, &mut found);
    }
    found
}

fn collect(
    block: &tero_core::Block,
    program: &tero_core::Program,
    found: &mut Vec<(tero_core::TimeKind, u32)>,
) {
    for statement in &block.statements {
        let (tero_core::Stmt::Let { value, .. } | tero_core::Stmt::Do { value, .. }) = statement;
        if let tero_core::Expr::TimeField { ty, field, .. } = value
            && let tero_core::TypeKind::Time(kind) = program.types[ty.0 as usize].kind
        {
            found.push((kind, *field));
        }
    }
}

#[test]
fn every_getter_of_every_time_type_lowers_to_a_time_field_read() {
    let program = lowered(&every_getter());
    let mut found = reads(&program);
    found.sort_by_key(|(kind, field)| (format!("{kind:?}"), *field));
    let mut expected = Vec::new();
    for (name, intrinsic) in KINDS {
        let kind = match name {
            "Instant" => tero_core::TimeKind::Instant,
            "ZonedDateTime" => tero_core::TimeKind::ZonedDateTime,
            "DateTime" => tero_core::TimeKind::DateTime,
            "Date" => tero_core::TimeKind::Date,
            "Time" => tero_core::TimeKind::Time,
            "YearMonth" => tero_core::TimeKind::YearMonth,
            "MonthDay" => tero_core::TimeKind::MonthDay,
            "Duration" => tero_core::TimeKind::Duration,
            _ => tero_core::TimeKind::TimeZone,
        };
        for index in 0..time_fields(intrinsic).len() {
            expected.push((kind, index as u32));
        }
    }
    expected.sort_by_key(|(kind, field)| (format!("{kind:?}"), *field));
    assert_eq!(found, expected);
}

#[test]
fn a_getter_on_a_literal_and_on_a_call_result_reads_the_value() {
    let program = lowered(
        "fn main() -> ExitCode {
  let hours = Duration.hours(1i).hours;
  let year = @2026-01-01.year;
  let milliseconds = Instant.from_epoch_milliseconds(0i).epoch_milliseconds;
  return ExitCode.Failure { code: hours + year + milliseconds };
}
",
    );
    let core = tero_core::print_program(&program);
    assert_eq!(core.matches("time field").count(), 3, "{core}");
}

fn shape(n: usize) -> String {
    let reads: String = (0..n)
        .map(|i| format!("  let v{i} = value.hours;\n"))
        .collect();
    let names: Vec<String> = (0..n).map(|i| format!("v{i}")).collect();
    format!(
        "fn total(value: Duration) -> Int {{\n{reads}  return Array.length([{}]);\n}}\n\nfn main() -> ExitCode {{\n  return ExitCode.Success;\n}}\n",
        names.join(", ")
    )
}

fn measure(n: usize) -> [usize; 2] {
    let source = shape(n);
    tero_core::work::take();
    lowered(&source);
    let counts = tero_core::work::take();
    eprintln!("time fields {n} {counts:?}");
    counts
}

#[test]
fn lowering_work_scales_with_the_number_of_time_field_reads() {
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(|| {
            let before = measure(250);
            let after = measure(1_000);
            for (pass, (a, b)) in ["analysis", "validation"]
                .into_iter()
                .zip(before.into_iter().zip(after))
            {
                assert!(a >= 250 && b > a && b <= 6 * a, "{pass}: {a} -> {b}");
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
