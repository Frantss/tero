use tero_abi::{TEMPLATE_NO_MATCH, View};

use crate::map::Callbacks;
use crate::wasm::{runtime, settle};

fn callbacks(equal: i32, hash: i32) -> Callbacks {
    Callbacks {
        equal: equal as u32,
        hash: hash as u32,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_map_rehash(view: i64, kind: i32, equal: i32, hash: i32) {
    runtime().map_rehash(View::unpack(view), kind as u32, callbacks(equal, hash));
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_storage_allocate(stride: i32, capacity: i32, site: i32) -> i64 {
    settle(runtime().storage_allocate(stride as u32, capacity as u32, site)).pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_storage_grow(
    view: i64,
    stride: i32,
    extra: i32,
    floor: i32,
    site: i32,
) -> i64 {
    settle(runtime().storage_grow(
        View::unpack(view),
        stride as u32,
        extra as u32,
        floor as u32,
        site,
    ))
    .pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_storage_prepend(view: i64, stride: i32, extra: i32, site: i32) -> i64 {
    settle(runtime().storage_prepend(View::unpack(view), stride as u32, extra as u32, site)).pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_storage_concat(
    view: i64,
    other: i64,
    stride: i32,
    floor: i32,
    site: i32,
) -> i64 {
    settle(runtime().storage_concat(
        View::unpack(view),
        View::unpack(other),
        stride as u32,
        floor as u32,
        site,
    ))
    .pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_array_slice(view: i64, start: i64, end: i64, stride: i32) -> i64 {
    runtime()
        .array_slice(View::unpack(view), start, end, stride as u32)
        .pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_array_reverse(view: i64, stride: i32, site: i32) -> i64 {
    settle(runtime().array_reverse(View::unpack(view), stride as u32, site)).pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_array_range(start: i64, end: i64, site: i32) -> i64 {
    settle(runtime().array_range(start, end, site)).pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_string_length(view: i64) -> i64 {
    runtime().string_length(View::unpack(view))
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_string_slice(view: i64, start: i64, end: i64) -> i64 {
    runtime()
        .string_slice(View::unpack(view), start, end)
        .pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_string_search(text: i64, part: i64, mode: i32) -> i32 {
    i32::from(runtime().string_search(View::unpack(text), View::unpack(part), mode))
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_string_code_points(view: i64, site: i32) -> i64 {
    settle(runtime().string_code_points(View::unpack(view), site)).pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_string_split(text: i64, separator: i64, site: i32) -> i64 {
    settle(runtime().string_split(View::unpack(text), View::unpack(separator), site)).pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_string_join(items: i64, separator: i64, site: i32) -> i64 {
    settle(runtime().string_join(View::unpack(items), View::unpack(separator), site)).pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_string_trim(view: i64, mode: i32) -> i64 {
    settle(runtime().string_trim(View::unpack(view), mode)).pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_string_case(view: i64, upper: i32, site: i32) -> i64 {
    settle(runtime().string_case(View::unpack(view), upper != 0, site)).pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_string_replace(text: i64, part: i64, with: i64, site: i32) -> i64 {
    settle(runtime().string_replace(
        View::unpack(text),
        View::unpack(part),
        View::unpack(with),
        site,
    ))
    .pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_string_repeat(text: i64, count: i64, site: i32) -> i64 {
    settle(runtime().string_repeat(View::unpack(text), count, site)).pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_string_match_template(value: i64, pieces: i32, count: i32, site: i32) -> i64 {
    settle(runtime().string_match_template(View::unpack(value), pieces as u32, count as u32, site))
        .map_or(TEMPLATE_NO_MATCH, View::pack)
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_map_find(view: i64, kind: i32, key: i32, equal: i32, hash: i32) -> i32 {
    let runtime = runtime();
    let kind = runtime.collection_kind(kind as u32);
    runtime
        .map_find(
            View::unpack(view),
            &kind,
            callbacks(equal, hash),
            key as u32,
        )
        .map_or(-1, |entry| entry as i32)
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_map_insert(
    view: i64,
    kind: i32,
    entry: i32,
    equal: i32,
    hash: i32,
    floor: i32,
    site: i32,
) -> i64 {
    let runtime = runtime();
    let kind = runtime.collection_kind(kind as u32);
    settle(runtime.map_insert(
        View::unpack(view),
        &kind,
        callbacks(equal, hash),
        entry as u32,
        floor as u32,
        site,
    ))
    .pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_map_remove(
    view: i64,
    kind: i32,
    key: i32,
    equal: i32,
    hash: i32,
    site: i32,
) -> i64 {
    let runtime = runtime();
    let kind = runtime.collection_kind(kind as u32);
    settle(runtime.map_remove(
        View::unpack(view),
        &kind,
        callbacks(equal, hash),
        key as u32,
        site,
    ))
    .pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_map_entries(view: i64, kind: i32, site: i32) -> i64 {
    let runtime = runtime();
    let kind = runtime.collection_kind(kind as u32);
    settle(runtime.map_entries(View::unpack(view), &kind, site)).pack()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_set_to_array(view: i64, kind: i32, site: i32) -> i64 {
    let runtime = runtime();
    let kind = runtime.collection_kind(kind as u32);
    settle(runtime.set_to_array(View::unpack(view), &kind, site)).pack()
}
