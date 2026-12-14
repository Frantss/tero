use core::cell::UnsafeCell;
use core::ptr;
use core::slice;

use tero_abi::{NumberKind, NumberResult, View, number_status};

use crate::runtime::Stop;
use crate::wasm::{runtime, settle};
use crate::{decimal, float, int};

struct Shared<T>(UnsafeCell<T>);

unsafe impl<T> Sync for Shared<T> {}

static RESULT: Shared<NumberResult> = Shared(UnsafeCell::new(NumberResult {
    low: 0,
    high: 0,
    status: number_status::OK,
}));

fn publish(result: NumberResult) -> i32 {
    unsafe {
        *RESULT.0.get() = result;
    }
    RESULT.0.get() as usize as i32
}

fn text_of(view: i64) -> &'static [u8] {
    let view = View::unpack(view);
    if view.len == 0 {
        return &[];
    }
    unsafe { slice::from_raw_parts(view.address as usize as *const u8, view.len as usize) }
}

fn items_of<T: Copy>(view: i64) -> impl Iterator<Item = T> {
    let view = View::unpack(view);
    (0..view.len as usize).map(move |index| unsafe {
        ptr::read_unaligned((view.address as usize as *const T).add(index))
    })
}

fn broken() -> i32 {
    publish(NumberResult {
        status: number_status::BROKEN,
        ..NumberResult::default()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_write_float(value: f64, site: i32) -> i32 {
    match float::text(value) {
        Ok(text) => {
            settle(runtime().write_text(text.as_bytes(), site));
            number_status::OK
        }
        Err(_) => number_status::DEFECT,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_write_float_literal(value: f64, site: i32) -> i32 {
    match tero_num::text::float_literal_text(value) {
        Ok(text) => {
            settle(runtime().write_text(text.as_bytes(), site));
            number_status::OK
        }
        Err(_) => number_status::DEFECT,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_write_decimal(low: i64, high: i64, site: i32) {
    settle(runtime().write_text(decimal::text((low, high)).as_bytes(), site));
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_write_time(kind: i32, value: i32, site: i32) {
    settle(runtime().write_time(kind, value as u32, site));
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_duration_compare(left: i32, right: i32) -> i32 {
    runtime().duration_compare(left as u32, right as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_decimal(
    op: i32,
    first_low: i64,
    first_high: i64,
    second_low: i64,
    second_high: i64,
) -> i32 {
    match decimal::operation(op) {
        Some(op) => publish(decimal::operate(
            op,
            (first_low, first_high),
            (second_low, second_high),
        )),
        None => broken(),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_decimal_compare(
    first_low: i64,
    first_high: i64,
    second_low: i64,
    second_high: i64,
) -> i32 {
    decimal::compare((first_low, first_high), (second_low, second_high))
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_float(op: i32, first: f64, second: f64) -> f64 {
    match float::operation(op) {
        Some(op) => float::operate(op, first, second),
        None => settle(Err(Stop::corrupt())),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_float_compare(first: f64, second: f64) -> i32 {
    float::compare(first, second)
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_parse(kind: i32, text: i64) -> i32 {
    let text = text_of(text);
    publish(match kind {
        kind if kind == NumberKind::Int as i32 => int::parse_result(text),
        kind if kind == NumberKind::Float as i32 => float::parse_result(text),
        kind if kind == NumberKind::Decimal as i32 => decimal::parse_result(text),
        _ => return broken(),
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_sum(kind: i32, items: i64) -> i32 {
    publish(match kind {
        kind if kind == NumberKind::Int as i32 => int::sum_result(items_of::<i64>(items)),
        kind if kind == NumberKind::Decimal as i32 => {
            let view = View::unpack(items);
            let words = (0..view.len as usize).map(|index| unsafe {
                let at = (view.address as usize as *const i64).add(index * 2);
                (ptr::read_unaligned(at), ptr::read_unaligned(at.add(1)))
            });
            decimal::sum_result(words)
        }
        _ => return broken(),
    })
}
