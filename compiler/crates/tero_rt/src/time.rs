pub(crate) mod compute;
mod fields;
use core::fmt::{self, Write};
use core::mem::{offset_of, size_of};

use tero_abi::{
    DURATION_UNORDERED, DateRecord, DateTimeRecord, DurationRecord, InstantRecord, MonthDayRecord,
    TIME_TEXT_MAX_BYTES, TimeRecord, TimeZoneRecord, View, YearMonthRecord, ZonedDateTimeRecord,
    time_kind,
};
use tero_num::time;

use crate::platform::Platform;
use crate::runtime::{Runtime, Stop};

const NANOSECONDS_PER_SECOND: i128 = 1_000_000_000;
const LARGEST_RECORD: usize = size_of::<DurationRecord>();
const ZONE_AT: usize = offset_of!(ZonedDateTimeRecord, zone);

pub struct Text {
    bytes: [u8; TIME_TEXT_MAX_BYTES as usize],
    length: usize,
}

impl Text {
    fn new() -> Text {
        Text {
            bytes: [0; TIME_TEXT_MAX_BYTES as usize],
            length: 0,
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}

impl Write for Text {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let end = self.length + text.len();
        if end > self.bytes.len() {
            return Err(fmt::Error);
        }
        self.bytes[self.length..end].copy_from_slice(text.as_bytes());
        self.length = end;
        Ok(())
    }
}

fn bytes_at<const N: usize>(record: &[u8], offset: usize) -> [u8; N] {
    let mut bytes = [0; N];
    bytes.copy_from_slice(&record[offset..offset + N]);
    bytes
}

fn i32_at(record: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes(bytes_at(record, offset))
}

fn u32_at(record: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes_at(record, offset))
}

fn i64_at(record: &[u8], offset: usize) -> i64 {
    i64::from_le_bytes(bytes_at(record, offset))
}

fn byte_at(record: &[u8], offset: usize) -> u8 {
    record[offset]
}

pub fn record_size(kind: i32) -> Option<usize> {
    Some(match kind {
        time_kind::INSTANT => size_of::<InstantRecord>(),
        time_kind::ZONED_DATE_TIME => size_of::<ZonedDateTimeRecord>(),
        time_kind::DATE_TIME => size_of::<DateTimeRecord>(),
        time_kind::DATE => size_of::<DateRecord>(),
        time_kind::TIME => size_of::<TimeRecord>(),
        time_kind::YEAR_MONTH => size_of::<YearMonthRecord>(),
        time_kind::MONTH_DAY => size_of::<MonthDayRecord>(),
        time_kind::DURATION => size_of::<DurationRecord>(),
        time_kind::TIME_ZONE => size_of::<TimeZoneRecord>(),
        _ => return None,
    })
}

fn name_offset(kind: i32) -> Option<usize> {
    match kind {
        time_kind::ZONED_DATE_TIME => Some(ZONE_AT + offset_of!(TimeZoneRecord, name)),
        time_kind::TIME_ZONE => Some(offset_of!(TimeZoneRecord, name)),
        _ => None,
    }
}

fn epoch_nanoseconds(record: &[u8]) -> i128 {
    i128::from(i64_at(record, offset_of!(InstantRecord, seconds))) * NANOSECONDS_PER_SECOND
        + i128::from(u32_at(record, offset_of!(InstantRecord, nanosecond)))
}

fn date_parts(record: &[u8], at: usize) -> (i32, u8, u8) {
    (
        i32_at(record, at + offset_of!(DateRecord, year)),
        byte_at(record, at + offset_of!(DateRecord, month)),
        byte_at(record, at + offset_of!(DateRecord, day)),
    )
}

fn time_parts(record: &[u8], at: usize) -> (u8, u8, u8, u32) {
    (
        byte_at(record, at + offset_of!(TimeRecord, hour)),
        byte_at(record, at + offset_of!(TimeRecord, minute)),
        byte_at(record, at + offset_of!(TimeRecord, second)),
        u32_at(record, at + offset_of!(TimeRecord, nanosecond)),
    )
}

fn duration_fields(record: &[u8]) -> [i64; 10] {
    let mut fields = [0; 10];
    for (index, field) in fields.iter_mut().enumerate() {
        *field = i64_at(record, index * size_of::<i64>());
    }
    fields
}

pub fn head_text(kind: i32, record: &[u8]) -> Option<Text> {
    let mut text = Text::new();
    let written = match kind {
        time_kind::INSTANT => time::write_instant(&mut text, epoch_nanoseconds(record)),
        time_kind::ZONED_DATE_TIME => time::write_zoned_date_time_head(
            &mut text,
            epoch_nanoseconds(record),
            i32_at(record, ZONE_AT + offset_of!(TimeZoneRecord, offset_seconds)),
        ),
        time_kind::DATE_TIME => time::write_date_time(
            &mut text,
            date_parts(record, offset_of!(DateTimeRecord, date)),
            time_parts(record, offset_of!(DateTimeRecord, time)),
        ),
        time_kind::DATE => {
            let (year, month, day) = date_parts(record, 0);
            time::write_date(&mut text, year, month, day)
        }
        time_kind::TIME => {
            let (hour, minute, second, nanosecond) = time_parts(record, 0);
            time::write_time(&mut text, hour, minute, second, nanosecond)
        }
        time_kind::YEAR_MONTH => time::write_year_month(
            &mut text,
            i32_at(record, offset_of!(YearMonthRecord, year)),
            byte_at(record, offset_of!(YearMonthRecord, month)),
        ),
        time_kind::MONTH_DAY => time::write_month_day(
            &mut text,
            byte_at(record, offset_of!(MonthDayRecord, month)),
            byte_at(record, offset_of!(MonthDayRecord, day)),
        ),
        time_kind::DURATION => time::write_duration(&mut text, duration_fields(record)),
        time_kind::TIME_ZONE => Ok(()),
        _ => return None,
    };
    written.ok().map(|()| text)
}

pub fn compare_durations(left: &[u8], right: &[u8]) -> i32 {
    let left = duration_fields(left);
    let right = duration_fields(right);
    let calendar = |fields: &[i64; 10]| fields[..3].iter().any(|field| *field != 0);
    if calendar(&left) || calendar(&right) {
        return if left == right { 0 } else { DURATION_UNORDERED };
    }
    match compute::total(left).cmp(&compute::total(right)) {
        core::cmp::Ordering::Less => -1,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    }
}

impl<P: Platform> Runtime<P> {
    pub fn write_time(&self, kind: i32, address: u32, site: i32) -> Result<(), Stop> {
        let size = record_size(kind).ok_or_else(Stop::corrupt)?;
        let mut record = [0u8; LARGEST_RECORD];
        record[..size].copy_from_slice(self.platform.bytes(address, size as u32));
        let record = &record[..size];
        let head = head_text(kind, record).ok_or_else(Stop::corrupt)?;
        self.write_text(head.as_bytes(), site)?;
        if let Some(at) = name_offset(kind) {
            let name = View::unpack(i64_at(record, at));
            let bytes = if name.len == 0 {
                &[][..]
            } else {
                self.platform.bytes(name.address, name.len)
            };
            let bracketed = kind == time_kind::ZONED_DATE_TIME;
            if bracketed {
                self.write_text(b"[", site)?;
            }
            self.write_text(bytes, site)?;
            if bracketed {
                self.write_text(b"]", site)?;
            }
        }
        Ok(())
    }

    pub fn duration_compare(&self, left: u32, right: u32) -> i32 {
        let size = size_of::<DurationRecord>() as u32;
        compare_durations(
            self.platform.bytes(left, size),
            self.platform.bytes(right, size),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::vec::Vec;

    use tero_abi::{TIME_ZONE_NAMED, VIEW_STORAGE_START};

    use super::*;
    use crate::testing::{TestPlatform, runtime};

    fn started() -> Runtime<TestPlatform> {
        let runtime = runtime(2, 8);
        runtime.start_main_task().expect("task started");
        let saved = runtime.main_task_block() + crate::task::REGISTERS;
        runtime.copy_registers(saved, runtime.registers_address());
        runtime
    }

    fn bytes_of<T: Copy>(record: &T) -> Vec<u8> {
        let pointer = (record as *const T).cast::<u8>();
        unsafe { core::slice::from_raw_parts(pointer, size_of::<T>()) }.to_vec()
    }

    fn head(kind: i32, record: &[u8]) -> std::string::String {
        std::string::String::from_utf8(head_text(kind, record).expect("text").as_bytes().to_vec())
            .expect("ascii")
    }

    fn duration(fields: [i64; 10]) -> Vec<u8> {
        bytes_of(&DurationRecord {
            years: fields[0],
            months: fields[1],
            weeks: fields[2],
            days: fields[3],
            hours: fields[4],
            minutes: fields[5],
            seconds: fields[6],
            milliseconds: fields[7],
            microseconds: fields[8],
            nanoseconds: fields[9],
        })
    }

    #[test]
    fn every_kind_has_the_record_size_the_layouts_promise() {
        let sizes: Vec<usize> = (0..9)
            .map(|kind| record_size(kind).expect("size"))
            .collect();
        assert_eq!(sizes, [16, 32, 16, 8, 8, 8, 4, 80, 16]);
        assert_eq!(record_size(9), None);
    }

    #[test]
    fn an_instant_with_a_negative_second_keeps_its_fraction() {
        let record = bytes_of(&InstantRecord {
            seconds: -1,
            nanosecond: 500_000_000,
            reserved: 0,
        });
        assert_eq!(head(time_kind::INSTANT, &record), "1969-12-31T23:59:59.5Z");
    }

    #[test]
    fn dates_and_times_use_the_text_of_temporal() {
        let date = bytes_of(&DateRecord {
            year: 2026,
            month: 12,
            day: 14,
            reserved: 0,
        });
        assert_eq!(head(time_kind::DATE, &date), "2026-12-14");
        let time = bytes_of(&TimeRecord {
            nanosecond: 500_000_000,
            hour: 9,
            minute: 0,
            second: 30,
            reserved: 0,
        });
        assert_eq!(head(time_kind::TIME, &time), "09:00:30.5");
        let month_day = bytes_of(&MonthDayRecord {
            month: 12,
            day: 14,
            reserved: 0,
        });
        assert_eq!(head(time_kind::MONTH_DAY, &month_day), "12-14");
    }

    #[test]
    fn the_longest_duration_fits_the_reserved_bytes() {
        let longest = duration([
            i64::MIN,
            i64::MIN,
            i64::MIN,
            i64::MIN,
            i64::MIN,
            i64::MIN,
            i64::MIN,
            i64::MIN,
            i64::MIN,
            i64::MIN,
        ]);
        let text = head_text(time_kind::DURATION, &longest).expect("text");
        assert!(text.as_bytes().len() <= TIME_TEXT_MAX_BYTES as usize);
    }

    #[test]
    fn durations_are_ordered_by_length_and_calendar_units_are_unordered() {
        let hour = duration([0, 0, 0, 0, 1, 0, 0, 0, 0, 0]);
        let minutes = duration([0, 0, 0, 0, 0, 60, 0, 0, 0, 0]);
        let day = duration([0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        let month = duration([0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(compare_durations(&hour, &minutes), 0);
        assert_eq!(compare_durations(&hour, &day), -1);
        assert_eq!(compare_durations(&day, &hour), 1);
        assert_eq!(compare_durations(&month, &month), 0);
        assert_eq!(compare_durations(&month, &day), DURATION_UNORDERED);
        assert_eq!(compare_durations(&day, &month), DURATION_UNORDERED);
    }

    #[test]
    fn resolved_zones_project_without_looking_up_transitions() {
        use tero_abi::{InternalError, TimeField};
        let runtime = started();
        let p = &runtime.platform;
        let at = 0x500;
        let name = View {
            address: 0x400,
            len: 13,
            at_storage_start: false,
        };
        p.store_bytes(name.address, b"Europe/Madrid");
        p.store_bytes(
            at,
            &bytes_of(&ZonedDateTimeRecord {
                instant: InstantRecord::default(),
                zone: TimeZoneRecord {
                    kind: TIME_ZONE_NAMED,
                    offset_seconds: 3600,
                    name: name.pack(),
                },
            }),
        );
        let get = |field| runtime.time_field(time_kind::ZONED_DATE_TIME, at, field, 0);
        assert_eq!(get(TimeField::Hour), Ok(1), "[prelude.zoned.fields]");
        assert_eq!(
            get(TimeField::OffsetNanoseconds),
            Ok(3_600_000_000_000),
            "[prelude.zoned.more]"
        );
        assert_eq!(
            get(TimeField::HoursInDay),
            Err(Stop::Internal(InternalError::ZoneRules)),
            "[prelude.time_zone.rules]"
        );
        let zone = get(TimeField::TimeZone).unwrap() as u32;
        p.store_bytes(name.address, b"-------------");
        let id = View::unpack(
            runtime
                .time_field(time_kind::TIME_ZONE, zone, TimeField::Id, 0)
                .unwrap(),
        );
        assert_eq!(
            p.bytes(id.address, id.len),
            b"Europe/Madrid",
            "[memory.value.semantics]"
        );
        assert_ne!(
            id.address,
            View::unpack(p.load_wide(zone + 8) as i64).address
        );
    }
    #[test]
    fn a_zoned_date_time_writes_its_zone_after_the_offset() {
        let runtime = started();
        let name_address = 0x400;
        runtime.platform.store_bytes(name_address, b"Europe/Madrid");
        let name = View {
            address: name_address,
            len: 13,
            at_storage_start: true,
        };
        assert_eq!(name.pack() >> 32 & i64::from(VIEW_STORAGE_START), 1 << 31);
        let record = bytes_of(&ZonedDateTimeRecord {
            instant: InstantRecord {
                seconds: 0,
                nanosecond: 0,
                reserved: 0,
            },
            zone: TimeZoneRecord {
                kind: TIME_ZONE_NAMED,
                offset_seconds: 3_600,
                name: name.pack(),
            },
        });
        let address = 0x500;
        runtime.platform.store_bytes(address, &record);
        let before = runtime.stack_top().sp;
        runtime
            .write_time(time_kind::ZONED_DATE_TIME, address, 0)
            .expect("written");
        let after = runtime.stack_top().sp;
        assert_eq!(
            runtime.platform.read(before, (after - before) as usize),
            b"1970-01-01T01:00:00+01:00[Europe/Madrid]"
        );
    }

    #[test]
    fn a_time_zone_is_its_name() {
        let runtime = started();
        runtime.platform.store_bytes(0x400, b"UTC");
        let record = bytes_of(&TimeZoneRecord {
            kind: TIME_ZONE_NAMED,
            offset_seconds: 0,
            name: View {
                address: 0x400,
                len: 3,
                at_storage_start: true,
            }
            .pack(),
        });
        runtime.platform.store_bytes(0x500, &record);
        let before = runtime.stack_top().sp;
        runtime
            .write_time(time_kind::TIME_ZONE, 0x500, 0)
            .expect("written");
        let after = runtime.stack_top().sp;
        assert_eq!(
            runtime.platform.read(before, (after - before) as usize),
            b"UTC"
        );
    }
}
