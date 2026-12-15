use std::collections::HashMap;

use tero_base::{CalendarDate, TimeOfDay, TimeValue};
use tero_resolve::DefId;
use tero_types::{Place, Projection, TypeDefKind};

use super::decimal;
use super::matrix::{Cell, Column, Sample};
use super::{Context, Domain, project};

pub(super) fn time(cx: &Context, def: DefId, n: u32) -> Sample {
    let date = CalendarDate {
        year: (1970 + n / 336) as i32,
        month: (1 + n / 28 % 12) as u8,
        day: (1 + n % 28) as u8,
    };
    let clock = TimeOfDay {
        hour: 0,
        minute: 0,
        second: (n / 1_000_000_000) as u8,
        nanosecond: n % 1_000_000_000,
    };
    Sample::Time(
        if def == cx.b.instant {
            TimeValue::Instant {
                epoch_nanoseconds: n as i128,
            }
        } else if def == cx.b.date_time {
            TimeValue::DateTime(
                CalendarDate {
                    year: 1970,
                    month: 1,
                    day: 1,
                },
                clock,
            )
        } else if def == cx.b.time {
            TimeValue::Time(clock)
        } else {
            TimeValue::Date(date)
        },
        None,
    )
}

fn date(d: &CalendarDate) -> String {
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

fn clock(t: &TimeOfDay) -> String {
    format!(
        "{:02}:{:02}:{:02}.{:09}",
        t.hour, t.minute, t.second, t.nanosecond
    )
}

fn int(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut literal = if n < 0 { "-".to_owned() } else { String::new() };
    for (i, digit) in digits.chars().enumerate() {
        if i != 0 && (digits.len() - i).is_multiple_of(3) {
            literal.push('_');
        }
        literal.push(digit);
    }
    literal.push('i');
    literal
}

fn quote(s: &str) -> String {
    let escaped = s
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
        .replace('{', "\\{");
    format!("\"{escaped}\"")
}

pub(super) fn render(
    cx: &Context,
    roots: &[Domain],
    columns: &[Column],
    cells: &[Vec<Cell>],
    choices: &[usize],
) -> String {
    let readable: Vec<Option<Sample>> = (0..columns.len())
        .map(|i| match &cells[i].get(choices[i])?.sample {
            Sample::Decimal(start) => {
                let end = cells[i]
                    .get(choices[i] + 1)
                    .and_then(|cell| match cell.sample {
                        Sample::Decimal(next) => Some(next),
                        _ => None,
                    });
                Some(Sample::Decimal(decimal::shortest_from(*start, end)))
            }
            _ => None,
        })
        .collect();
    let samples: HashMap<_, _> = columns
        .iter()
        .enumerate()
        .filter_map(|(i, col)| {
            let sample = readable[i]
                .as_ref()
                .or_else(|| cells[i].get(choices[i]).map(|cell| &cell.sample))?;
            Some((&col.place, sample))
        })
        .collect();
    roots
        .iter()
        .enumerate()
        .map(|(i, ty)| {
            show(
                cx,
                ty,
                &Place {
                    scrutinee: i as u32,
                    path: vec![],
                },
                &samples,
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn show(cx: &Context, ty: &Domain, place: &Place, samples: &HashMap<&Place, &Sample>) -> String {
    let sample = samples.get(place).copied();
    let tag = match sample {
        Some(Sample::Bool(b)) => return b.to_string(),
        Some(Sample::Int(i)) => return int(*i),
        Some(Sample::Decimal(d)) => return decimal::literal(*d),
        Some(Sample::String(s)) => return quote(s),
        Some(Sample::Time(_, Some(span))) => {
            return cx.input.sources.get(span.file).text[span.start as usize..span.end as usize]
                .to_owned();
        }
        Some(Sample::Time(TimeValue::Date(d), _)) => return format!("@{}", date(d)),
        Some(Sample::Time(TimeValue::Time(t), _)) => return format!("@{}", clock(t)),
        Some(Sample::Time(TimeValue::DateTime(d, t), _)) => {
            return format!("@{}T{}", date(d), clock(t));
        }
        Some(Sample::Time(
            TimeValue::Instant {
                epoch_nanoseconds: n,
            },
            _,
        )) => {
            return format!(
                "@1970-01-01T00:00:{:02}.{:09}Z",
                n / 1_000_000_000,
                n % 1_000_000_000
            );
        }
        Some(Sample::Tag(i)) => Some(*i),
        _ => None,
    };
    if let Domain::Union(members) = ty {
        let i = tag.unwrap_or_else(|| {
            members
                .iter()
                .position(|t| cx.inhabited(t))
                .unwrap_or_default() as u32
        });
        return show(
            cx,
            &members[i as usize],
            &project(place, Projection::UnionMember(i)),
            samples,
        );
    }
    let Some((def, args)) = ty.named() else {
        return "_".into();
    };
    if def == cx.b.array {
        let n = if let Some(Sample::Length(n)) = sample {
            *n
        } else {
            0
        };
        let items = (0..n)
            .map(|i| {
                show(
                    cx,
                    &args[0],
                    &project(place, Projection::ArrayItem(i)),
                    samples,
                )
            })
            .collect::<Vec<_>>();
        return format!("[{}]", items.join(", "));
    }
    for (primitive, text) in [
        (cx.b.int, "0i"),
        (cx.b.decimal, "0.0d"),
        (cx.b.bool, "false"),
        (cx.b.unit, "()"),
        (cx.b.string, "\"\""),
        (cx.b.date, "@1970-01-01"),
        (cx.b.time, "@00:00"),
        (cx.b.date_time, "@1970-01-01T00:00"),
        (cx.b.instant, "@1970-01-01T00:00Z"),
    ] {
        if def == primitive {
            return text.into();
        }
    }
    let name = &cx.input.resolved.def(def).name;
    let (head, variant, fields) = match cx.kind(def) {
        Some(TypeDefKind::Record(fields)) => (name.clone(), None, fields),
        Some(TypeDefKind::Sum(variants)) => {
            let Some(i) = tag.or_else(|| cx.variants(ty).first().copied()) else {
                return "_".into();
            };
            let v = &variants[i as usize];
            let head = format!("{name}.{}", v.name);
            let Some(fields) = &v.fields else { return head };
            (head, Some(i), fields)
        }
        _ => return "_".into(),
    };
    let mut parts = Vec::new();
    if let Some(types) = cx.fields(ty, fields) {
        for (i, (field, ty)) in fields.iter().zip(types).enumerate() {
            let projection = match variant {
                Some(variant) => Projection::VariantField {
                    variant,
                    field: i as u32,
                },
                None => Projection::Field(i as u32),
            };
            let child = project(place, projection);
            if (def == cx.b.result && field.name == "error" && cx.sum(&ty))
                || samples
                    .iter()
                    .any(|(p, _)| p.scrutinee == child.scrutinee && p.path.starts_with(&child.path))
            {
                parts.push(format!(
                    "{}: {}",
                    field.name,
                    show(cx, &ty, &child, samples)
                ));
            }
        }
    }
    if parts.len() < fields.len() {
        parts.push("...".into());
    }
    format!("{head} {{ {} }}", parts.join(", "))
}
