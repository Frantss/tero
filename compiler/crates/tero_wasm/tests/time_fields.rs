mod support;

use std::fmt::Write;
use support::*;
use tero_base::{BuildMode, VirtualProject};
use tero_core::{TimeKind::*, time_kind_fields};
use tero_driver::{Stop, compile};

#[test]
fn all_time_getters_match_node_26_temporal() {
    let cases = [
        (
            Duration,
            "-P1Y2M3W4DT5H6M7.008009010S",
            "-1 -2 -3 -4 -5 -6 -7 -8 -9 -10 -1 false",
        ),
        (Duration, "PT0S", "0 0 0 0 0 0 0 0 0 0 0 true"),
        (
            Date,
            "2021-01-01",
            "2021 1 1 5 1 53 2020 7 31 365 12 false M01",
        ),
        (
            Date,
            "2019-12-30",
            "2019 12 30 1 364 1 2020 7 31 365 12 false M12",
        ),
        (Date, "0000-02-29", "0 2 29 2 60 9 0 7 29 366 12 true M02"),
        (Time, "23:45:56.789123456", "23 45 56 789 123 456"),
        (
            DateTime,
            "2000-02-29T12:34:56.123456789",
            "2000 2 29 2 60 9 2000 7 29 366 12 true M02 12 34 56 123 456 789",
        ),
        (
            ZonedDateTime,
            "1969-12-31T21:29:59.999999999-02:30[-02:30]",
            "1969 12 31 3 365 1 1970 7 31 365 12 false M12 21 29 59 999 999 999 -02:30 -02:30 -9000000000000 24 -1",
        ),
        (
            ZonedDateTime,
            "2024-02-29T12:00Z[UTC]",
            "2024 2 29 4 60 9 2024 7 29 366 12 true M02 12 0 0 0 0 0 UTC +00:00 0 24 1709208000000",
        ),
        (Instant, "1969-12-31T23:59:59.999999999Z", "-1"),
        (YearMonth, "1900-02", "1900 2 28 false"),
        (MonthDay, "02-29", "M02 29"),
        (TimeZone, "+05:45", "+05:45"),
        (TimeZone, "UTC", "UTC"),
    ];
    let mut source = String::from(
        r#"from "@tero/host" import { Console, native_console };
fails TemporalFailure
fn main() -> ExitCode {
    with native_console();
"#,
    );
    let mut expected = String::new();
    for (i, (kind, text, row)) in cases.iter().enumerate() {
        writeln!(source, "    let v{i} = try {kind:?}.from(\"{text}\");").unwrap();
        let fields = time_kind_fields(*kind);
        assert_eq!(
            fields.len(),
            row.split_whitespace().count(),
            "[prelude.time.fields] {kind:?}"
        );
        for (j, field) in fields.iter().enumerate() {
            writeln!(source, "    let f{i}_{j} = v{i}.{};", field.name).unwrap();
        }
        let line = (0..fields.len())
            .map(|j| format!("{{f{i}_{j}}}"))
            .collect::<Vec<_>>()
            .join(" ");
        writeln!(source, "    Console.print(\"{line}\");").unwrap();
        writeln!(expected, "{row}").unwrap();
    }
    source.push_str("    return ExitCode.Success;\n}\n");
    let project = VirtualProject::new()
        .with_file(
            "project.tero",
            include_str!("../../../programs/hello/project.tero"),
        )
        .with_file(
            "app/mod.tero",
            include_str!("../../../programs/hello/app/mod.tero"),
        )
        .with_file("app/main.tero", &source);
    let built = compile(&project, BuildMode::Program, Stop::AfterLower);
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let bytes = tero_wasm::emit(&built.core.unwrap(), &built.sources).unwrap();
    let (stdout, end) = printed(&run_everywhere("time-fields", &bytes, &Host::Web));
    assert_eq!(end, [exit_line(0)], "[prelude.time.fields]");
    assert_eq!(
        stdout, expected,
        "[prelude.time.temporal] [prelude.duration.fields] [prelude.instant.more]"
    );
}
