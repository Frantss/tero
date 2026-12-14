mod common;

use common::*;
use tero_library::{FieldKind, IntrinsicType, time_fields};

fn names(ty: IntrinsicType) -> Vec<&'static str> {
    time_fields(ty).iter().map(|field| field.name).collect()
}

#[test]
fn only_time_types_have_fields() {
    for ty in [
        IntrinsicType::Int,
        IntrinsicType::Array,
        IntrinsicType::Bytes,
        IntrinsicType::Machine,
    ] {
        assert!(time_fields(ty).is_empty());
    }
}

#[test]
fn the_approved_fields_exist() {
    assert_eq!(
        names(IntrinsicType::Duration)[..10],
        [
            "years",
            "months",
            "weeks",
            "days",
            "hours",
            "minutes",
            "seconds",
            "milliseconds",
            "microseconds",
            "nanoseconds"
        ]
    );
    assert_eq!(
        names(IntrinsicType::Date)[..4],
        ["year", "month", "day", "day_of_week"]
    );
    assert_eq!(
        names(IntrinsicType::Time),
        [
            "hour",
            "minute",
            "second",
            "millisecond",
            "microsecond",
            "nanosecond"
        ]
    );
    let zoned = time_fields(IntrinsicType::ZonedDateTime);
    assert!(
        zoned
            .iter()
            .any(|field| field.name == "time_zone" && field.kind == FieldKind::TimeZone)
    );
    for name in names(IntrinsicType::Date)
        .into_iter()
        .chain(names(IntrinsicType::Time))
    {
        assert!(names(IntrinsicType::DateTime).contains(&name));
        assert!(names(IntrinsicType::ZonedDateTime).contains(&name));
    }
}

#[test]
fn every_field_is_a_name_the_reference_writes() {
    let chapter = reference("17-prelude-and-library.md");
    for ty in [
        IntrinsicType::Duration,
        IntrinsicType::Date,
        IntrinsicType::Time,
        IntrinsicType::DateTime,
        IntrinsicType::ZonedDateTime,
        IntrinsicType::Instant,
        IntrinsicType::YearMonth,
        IntrinsicType::MonthDay,
        IntrinsicType::TimeZone,
    ] {
        for field in time_fields(ty) {
            assert!(
                chapter.contains(&format!("`{}`", field.name))
                    || chapter.contains(&format!("`{}:", field.name)),
                "{} is not a field the Reference writes",
                field.name
            );
        }
    }
}
