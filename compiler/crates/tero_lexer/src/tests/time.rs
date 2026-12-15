use tero_base::{CalendarDate, TimeOfDay, TimeValue};
use tero_rules::lexical;

use super::{covered, kinds, rejected_with, single_kind};
use crate::{Punct, TokenKind};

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

#[test]
fn a_date_literal_is_a_date() {
    assert_eq!(
        single_kind("@2026-12-14"),
        TokenKind::Time(TimeValue::Date(date(2026, 12, 14)))
    );
}

#[test]
fn a_clock_literal_is_a_time() {
    assert_eq!(
        single_kind("@09:00"),
        TokenKind::Time(TimeValue::Time(clock(9, 0, 0, 0)))
    );
    assert_eq!(
        single_kind("@09:00:30"),
        TokenKind::Time(TimeValue::Time(clock(9, 0, 30, 0)))
    );
    assert_eq!(
        single_kind("@09:00:30.250"),
        TokenKind::Time(TimeValue::Time(clock(9, 0, 30, 250_000_000)))
    );
    assert_eq!(
        single_kind("@23:59:59.999999999"),
        TokenKind::Time(TimeValue::Time(clock(23, 59, 59, 999_999_999)))
    );
    assert_eq!(
        single_kind("@00:00:00.000000001"),
        TokenKind::Time(TimeValue::Time(clock(0, 0, 0, 1)))
    );
}

#[test]
fn a_date_and_clock_literal_is_a_date_time() {
    assert_eq!(
        single_kind("@2026-12-14T09:00"),
        TokenKind::Time(TimeValue::DateTime(date(2026, 12, 14), clock(9, 0, 0, 0)))
    );
    assert_eq!(
        single_kind("@2026-12-14T09:00:30.5"),
        TokenKind::Time(TimeValue::DateTime(
            date(2026, 12, 14),
            clock(9, 0, 30, 500_000_000)
        ))
    );
}

#[test]
fn a_literal_with_an_offset_is_an_instant() {
    let instant = |epoch_seconds: i128| {
        TokenKind::Time(TimeValue::Instant {
            epoch_nanoseconds: epoch_seconds * 1_000_000_000,
        })
    };
    assert_eq!(single_kind("@2026-12-14T08:00:00Z"), instant(1_797_235_200));
    assert_eq!(
        single_kind("@2026-12-14T09:00:00+01:00"),
        instant(1_797_235_200)
    );
    assert_eq!(
        single_kind("@2026-12-14T09:00-05:30"),
        instant(1_797_258_600)
    );
    assert_eq!(
        single_kind("@2026-12-14T09:00+23:59"),
        instant(1_797_152_460)
    );
}

#[test]
fn an_instant_counts_nanoseconds_from_the_epoch() {
    let instant =
        |epoch_nanoseconds: i128| TokenKind::Time(TimeValue::Instant { epoch_nanoseconds });
    assert_eq!(single_kind("@1970-01-01T00:00:00Z"), instant(0));
    assert_eq!(single_kind("@1970-01-01T00:00:00.000000001Z"), instant(1));
    assert_eq!(
        single_kind("@2000-01-01T00:00:00Z"),
        instant(946_684_800_000_000_000)
    );
    assert_eq!(
        single_kind("@0001-01-01T00:00:00Z"),
        instant(-62_135_596_800_000_000_000)
    );
    assert_eq!(
        single_kind("@1969-12-31T23:59:59Z"),
        instant(-1_000_000_000)
    );
    assert_eq!(single_kind("@1970-01-01T01:00:00+01:00"), instant(0));
}

#[test]
fn a_leap_day_exists_only_in_a_leap_year() {
    for text in ["@2024-02-29", "@2000-02-29", "@2026-02-28"] {
        assert!(matches!(single_kind(text), TokenKind::Time(_)));
    }
    for text in ["@2026-02-29", "@1900-02-29", "@2100-02-29"] {
        rejected_with(text, lexical::time::CHECKED);
    }
}

#[test]
fn a_time_that_does_not_exist_breaks_time_checked() {
    for text in [
        "@2026-02-30",
        "@2026-13-01",
        "@2026-00-10",
        "@2026-04-31",
        "@2026-12-00",
        "@25:00",
        "@24:00",
        "@09:60",
        "@09:00:61",
        "@2026-12-14T24:00",
        "@2026-12-14T09:00:00+24:00",
        "@2026-12-14T09:00:00+01:60",
    ] {
        let diagnostic = rejected_with(text, lexical::time::CHECKED);
        assert_eq!(covered(text, &diagnostic), text);
    }
}

#[test]
fn a_time_zone_in_brackets_breaks_time_no_zoned() {
    for text in [
        "@2026-12-14T09:00[Europe/Madrid]",
        "@2026-12-14T09:00:00+01:00[Europe/Madrid]",
        "@2026-12-14[UTC]",
    ] {
        let diagnostic = rejected_with(text, lexical::time::NO_ZONED);
        assert!(covered(text, &diagnostic).starts_with('['));
        assert!(covered(text, &diagnostic).ends_with(']'));
    }
}

#[test]
fn a_fraction_has_one_to_nine_digits() {
    rejected_with("@09:00:30.1234567890", lexical::time::FRACTION);
    rejected_with("@2026-12-14T09:00:30.0000000000Z", lexical::time::FRACTION);
    assert!(matches!(single_kind("@09:00:30.1"), TokenKind::Time(_)));
}

#[test]
fn other_iso_forms_break_time_forms_only() {
    for text in [
        "@20261214",
        "@2026-12-14 09:00",
        "@2026-12-14t09:00",
        "@2026-12-14Z",
        "@09:00Z",
        "@09:00.5",
        "@09:00:30.",
        "@2026-1-5",
        "@2026-12",
        "@2026-12-14T0900",
        "@2026-12-14T09:00+0100",
        "@+002026-12-14T09:00",
        "@-000000-01-01",
        "@+27576-09-13",
        "@12",
        "@2026-12-14T09:00:30x",
    ] {
        let diagnostic = super::lex_text(text).1;
        assert_eq!(diagnostic.len(), 1, "{text}: {diagnostic:?}");
        assert_eq!(
            diagnostic[0].code,
            tero_base::Code::Rule(lexical::time::FORMS_ONLY),
            "{text}"
        );
    }
}

#[test]
fn an_at_sign_without_a_digit_breaks_time_at_digit() {
    for text in ["@", "@ ", "@foo", "@-", "@\"x\"", "@T09:00"] {
        rejected_with(text, lexical::time::AT_DIGIT);
    }
}

#[test]
fn a_date_range_lexes_as_two_dates_and_a_range() {
    assert_eq!(
        kinds("@2026-12-14..@2026-12-31"),
        vec![
            TokenKind::Time(TimeValue::Date(date(2026, 12, 14))),
            TokenKind::Punct(Punct::DotDot),
            TokenKind::Time(TimeValue::Date(date(2026, 12, 31))),
        ]
    );
}

#[test]
fn a_time_literal_ends_where_the_next_token_starts() {
    assert_eq!(
        kinds("(@09:00,@10:00)").len(),
        5,
        "parentheses and comma end the literal"
    );
    assert_eq!(
        kinds("@2026-12-14 - 1i").len(),
        3,
        "a spaced minus is an operator"
    );
}

#[test]
fn an_at_sign_inside_a_string_is_text() {
    assert!(matches!(
        single_kind("\"@stripe/charges\""),
        TokenKind::String(_)
    ));
}

#[test]
fn second_sixty_is_read_as_second_fifty_nine_as_temporal_reads_it() {
    assert_eq!(
        single_kind("@23:59:60"),
        TokenKind::Time(TimeValue::Time(clock(23, 59, 59, 0)))
    );
    assert_eq!(
        single_kind("@2016-12-31T23:59:60"),
        TokenKind::Time(TimeValue::DateTime(
            date(2016, 12, 31),
            clock(23, 59, 59, 0)
        ))
    );
    assert_eq!(
        single_kind("@2016-12-31T23:59:60Z"),
        single_kind("@2016-12-31T23:59:59Z")
    );
}

#[test]
fn a_year_outside_0000_to_9999_has_a_sign_and_six_digits() {
    assert_eq!(
        single_kind("@+275760-09-13"),
        TokenKind::Time(TimeValue::Date(date(275_760, 9, 13)))
    );
    assert_eq!(
        single_kind("@-000001-01-01"),
        TokenKind::Time(TimeValue::Date(date(-1, 1, 1)))
    );
    assert_eq!(
        single_kind("@-271821-04-19"),
        TokenKind::Time(TimeValue::Date(date(-271_821, 4, 19)))
    );
    assert!(matches!(
        single_kind("@+010000-01-01T09:00"),
        TokenKind::Time(TimeValue::DateTime(..))
    ));
    rejected_with("@+275760-09-14", lexical::time::CHECKED);
    rejected_with("@-271821-04-18", lexical::time::CHECKED);
}

#[test]
fn a_colon_right_after_a_time_literal_is_not_part_of_it() {
    for text in [
        "@2026-12-14:",
        "@09:00:",
        "@2026-12-14T09:00:",
        "@09:00:30:",
    ] {
        let tokens = kinds(text);
        assert_eq!(tokens.len(), 2, "{text}: {tokens:?}");
        assert!(matches!(tokens[0], TokenKind::Time(_)), "{text}");
        assert_eq!(tokens[1], TokenKind::Punct(Punct::Colon), "{text}");
    }
}
