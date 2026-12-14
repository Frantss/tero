use tero_abi::{STORAGE_HEADER_SIZE, VIEW_MAX_LEN, View, offset};

use crate::platform::Platform;
use crate::runtime::{Runtime, Stop};
use crate::stack::StackTop;

pub(crate) const MINIMUM_CAPACITY: u32 = 4;

pub(crate) fn round_up_eight(value: u32) -> Option<u32> {
    value.checked_add(7).map(|padded| padded & !7)
}

pub(crate) fn storage_bytes(stride: u32, capacity: u32) -> Option<u32> {
    let items = u64::from(stride) * u64::from(capacity);
    let total = items + u64::from(STORAGE_HEADER_SIZE);
    u32::try_from(total).ok()
}

pub(crate) fn amortised_capacity(needed: u32) -> u32 {
    needed.saturating_mul(2).max(MINIMUM_CAPACITY)
}

impl<P: Platform> Runtime<P> {
    pub(crate) fn allocate_block(&self, size: u32, site: i32) -> Result<u32, Stop> {
        self.require_initialised()?;
        let rounded = round_up_eight(size).ok_or(Stop::out_of_memory(site))?;
        let top = self.stack_top();
        if rounded <= top.limit - top.sp {
            self.set_stack_top(StackTop {
                sp: top.sp + rounded,
                ..top
            });
            Ok(top.sp)
        } else {
            self.stack_grow(rounded, site)
        }
    }

    pub(crate) fn storage_capacity(&self, view: View) -> u32 {
        self.platform
            .load(view.address - STORAGE_HEADER_SIZE + offset::STORAGE_CAPACITY)
    }

    pub(crate) fn storage_used(&self, view: View) -> u32 {
        self.platform
            .load(view.address - STORAGE_HEADER_SIZE + offset::STORAGE_USED)
    }

    pub(crate) fn set_storage_used(&self, view: View, used: u32) {
        self.platform.store(
            view.address - STORAGE_HEADER_SIZE + offset::STORAGE_USED,
            used,
        );
    }

    pub(crate) fn write_storage_header(&self, block: u32, capacity: u32, used: u32) {
        self.platform
            .store(block + offset::STORAGE_CAPACITY, capacity);
        self.platform.store(block + offset::STORAGE_USED, used);
    }

    pub fn storage_allocate(&self, stride: u32, capacity: u32, site: i32) -> Result<View, Stop> {
        if capacity == 0 {
            return Ok(View::EMPTY);
        }
        if capacity > VIEW_MAX_LEN {
            return Err(Stop::out_of_memory(site));
        }
        let size = storage_bytes(stride, capacity).ok_or(Stop::out_of_memory(site))?;
        let block = self.allocate_block(size, site)?;
        self.write_storage_header(block, capacity, capacity);
        Ok(View {
            address: block + STORAGE_HEADER_SIZE,
            len: capacity,
            at_storage_start: true,
        })
    }

    pub(crate) fn storage_allocate_spare(
        &self,
        stride: u32,
        needed: u32,
        site: i32,
    ) -> Result<(u32, u32), Stop> {
        let wanted = amortised_capacity(needed).min(VIEW_MAX_LEN);
        let attempt = |capacity: u32| {
            let size = storage_bytes(stride, capacity).ok_or(Stop::out_of_memory(site))?;
            self.allocate_block(size, site)
                .map(|block| (block, capacity))
        };
        match attempt(wanted) {
            Err(Stop::Defect { .. }) if wanted > needed => attempt(needed),
            other => other,
        }
    }

    fn grown_in_place(&self, view: View, stride: u32, new_len: u32, floor: u32) -> Option<View> {
        if !view.at_storage_start || view.len == 0 {
            return None;
        }
        let used = self.storage_used(view);
        if used != view.len {
            return None;
        }
        let capacity = self.storage_capacity(view);
        if capacity >= new_len {
            self.set_storage_used(view, new_len);
            return Some(View {
                len: new_len,
                ..view
            });
        }
        if stride == 0 || view.address - STORAGE_HEADER_SIZE < floor {
            return None;
        }
        let end = u64::from(view.address) + u64::from(capacity) * u64::from(stride);
        let top = self.stack_top();
        if round_up_eight(u32::try_from(end).ok()?)? != top.sp {
            return None;
        }
        let needed_end = u64::from(view.address) + u64::from(new_len) * u64::from(stride);
        let rounded_end = round_up_eight(u32::try_from(needed_end).ok()?)?;
        if rounded_end > top.limit {
            return None;
        }
        let capacity = (rounded_end - view.address) / stride;
        self.set_stack_top(StackTop {
            sp: rounded_end,
            ..top
        });
        self.write_storage_header(view.address - STORAGE_HEADER_SIZE, capacity, new_len);
        Some(View {
            len: new_len,
            ..view
        })
    }

    pub fn storage_grow(
        &self,
        view: View,
        stride: u32,
        extra: u32,
        floor: u32,
        site: i32,
    ) -> Result<View, Stop> {
        let new_len = view
            .len
            .checked_add(extra)
            .filter(|&len| len <= VIEW_MAX_LEN)
            .ok_or(Stop::out_of_memory(site))?;
        let consuming = floor != 0;
        if consuming {
            if extra == 0 {
                return Ok(view);
            }
            if let Some(grown) = self.grown_in_place(view, stride, new_len, floor) {
                return Ok(grown);
            }
        }
        if new_len == 0 {
            return Ok(View::EMPTY);
        }
        let (block, capacity) = self.storage_allocate_spare(stride, new_len, site)?;
        self.write_storage_header(block, capacity, new_len);
        let start = block + STORAGE_HEADER_SIZE;
        if view.len > 0 {
            self.platform
                .copy_within(view.address, start, view.len * stride);
        }
        Ok(View {
            address: start,
            len: new_len,
            at_storage_start: true,
        })
    }

    pub fn storage_prepend(
        &self,
        view: View,
        stride: u32,
        extra: u32,
        site: i32,
    ) -> Result<View, Stop> {
        let new_len = view
            .len
            .checked_add(extra)
            .filter(|&len| len <= VIEW_MAX_LEN)
            .ok_or(Stop::out_of_memory(site))?;
        if extra == 0 {
            return self.storage_grow(view, stride, 0, 0, site);
        }
        let (block, capacity) = self.storage_allocate_spare(stride, new_len, site)?;
        self.write_storage_header(block, capacity, new_len);
        let start = block + STORAGE_HEADER_SIZE;
        if view.len > 0 {
            self.platform
                .copy_within(view.address, start + extra * stride, view.len * stride);
        }
        Ok(View {
            address: start,
            len: new_len,
            at_storage_start: true,
        })
    }

    pub fn storage_concat(
        &self,
        view: View,
        other: View,
        stride: u32,
        floor: u32,
        site: i32,
    ) -> Result<View, Stop> {
        if other.len == 0 {
            return self.storage_grow(view, stride, 0, floor, site);
        }
        let grown = self.storage_grow(view, stride, other.len, floor, site)?;
        let destination = grown.address + view.len * stride;
        self.platform
            .copy_within(other.address, destination, other.len * stride);
        Ok(grown)
    }

    pub fn array_slice(&self, view: View, start: i64, end: i64, stride: u32) -> View {
        let length = i64::from(view.len);
        let start = start.clamp(0, length);
        let end = end.clamp(start, length);
        let count = (end - start) as u32;
        if count == 0 {
            return View::EMPTY;
        }
        View {
            address: view.address + start as u32 * stride,
            len: count,
            at_storage_start: false,
        }
    }

    pub fn array_reverse(&self, view: View, stride: u32, site: i32) -> Result<View, Stop> {
        let reversed = self.storage_allocate(stride, view.len, site)?;
        for index in 0..view.len {
            self.platform.copy_within(
                view.address + (view.len - 1 - index) * stride,
                reversed.address + index * stride,
                stride,
            );
        }
        Ok(reversed)
    }

    pub fn array_range(&self, start: i64, end: i64, site: i32) -> Result<View, Stop> {
        let count = end.saturating_sub(start).max(0);
        let count = u32::try_from(count).map_err(|_| Stop::out_of_memory(site))?;
        let range = self.storage_allocate(8, count, site)?;
        for index in 0..count {
            self.platform.store_wide(
                range.address + index * 8,
                start.wrapping_add(i64::from(index)) as u64,
            );
        }
        Ok(range)
    }
}

#[cfg(test)]
mod tests {
    use tero_abi::NO_SITE;

    use super::*;
    use crate::testing::{TestPlatform, runtime};

    fn started() -> Runtime<TestPlatform> {
        let runtime = runtime(2, 256);
        runtime.start_main_task().expect("task started");
        let saved = runtime.main_task_block() + crate::task::REGISTERS;
        runtime.copy_registers(saved, runtime.registers_address());
        runtime
    }

    fn push_word(runtime: &Runtime<TestPlatform>, view: View, stride: u32, value: u64) -> View {
        let grown = runtime
            .storage_grow(view, stride, 1, 1, NO_SITE)
            .expect("room");
        runtime
            .platform
            .store_wide(grown.address + (grown.len - 1) * stride, value);
        grown
    }

    fn words(runtime: &Runtime<TestPlatform>, view: View) -> Vec<u64> {
        (0..view.len)
            .map(|index| runtime.platform.load_wide(view.address + index * 8))
            .collect()
    }

    #[test]
    fn appending_to_the_empty_view_allocates_storage_with_room_to_grow() {
        let runtime = started();
        let first = push_word(&runtime, View::EMPTY, 8, 10);
        assert!(first.at_storage_start);
        assert_eq!(first.len, 1);
        assert_eq!(runtime.storage_capacity(first), 4);
        assert_eq!(runtime.storage_used(first), 1);
    }

    #[test]
    fn appending_with_spare_capacity_keeps_the_storage() {
        let runtime = started();
        let mut view = push_word(&runtime, View::EMPTY, 8, 1);
        let address = view.address;
        for value in 2..=4 {
            view = push_word(&runtime, view, 8, value);
        }
        assert_eq!(view.address, address);
        assert_eq!(words(&runtime, view), vec![1, 2, 3, 4]);
    }

    #[test]
    fn a_full_storage_is_copied_into_storage_twice_as_large() {
        let runtime = started();
        let mut view = View::EMPTY;
        for value in 1..=5 {
            view = runtime
                .storage_grow(view, 8, 1, u32::MAX, NO_SITE)
                .expect("room");
            runtime
                .platform
                .store_wide(view.address + (view.len - 1) * 8, value);
        }
        assert_eq!(words(&runtime, view), vec![1, 2, 3, 4, 5]);
        assert_eq!(runtime.storage_capacity(view), 10);
    }

    #[test]
    fn a_value_that_shares_storage_never_sees_a_later_item() {
        let runtime = started();
        let mut base = View::EMPTY;
        for value in 1..=2 {
            base = push_word(&runtime, base, 8, value);
        }
        let first = push_word(&runtime, base, 8, 30);
        let second = push_word(&runtime, base, 8, 40);
        assert_eq!(words(&runtime, base), vec![1, 2]);
        assert_eq!(words(&runtime, first), vec![1, 2, 30]);
        assert_eq!(words(&runtime, second), vec![1, 2, 40]);
        assert_ne!(first.address, second.address);
    }

    #[test]
    fn a_view_that_is_not_at_the_start_of_its_storage_is_copied() {
        let runtime = started();
        let mut base = View::EMPTY;
        for value in 1..=3 {
            base = push_word(&runtime, base, 8, value);
        }
        let rest = runtime.array_slice(base, 1, 3, 8);
        assert!(!rest.at_storage_start);
        let grown = push_word(&runtime, rest, 8, 9);
        assert_eq!(words(&runtime, grown), vec![2, 3, 9]);
        assert_eq!(words(&runtime, base), vec![1, 2, 3]);
    }

    #[test]
    fn a_prefix_slice_that_is_shorter_than_used_is_copied() {
        let runtime = started();
        let mut base = View::EMPTY;
        for value in 1..=3 {
            base = push_word(&runtime, base, 8, value);
        }
        let prefix = runtime.array_slice(base, 0, 2, 8);
        assert!(!prefix.at_storage_start);
        let grown = push_word(&runtime, prefix, 8, 9);
        assert_eq!(words(&runtime, grown), vec![1, 2, 9]);
        assert_eq!(words(&runtime, base), vec![1, 2, 3]);
        assert_ne!(grown.address, base.address);
    }

    #[test]
    fn extending_on_the_stack_moves_the_stack_top_forward() {
        let runtime = started();
        let first = runtime.storage_allocate(8, 2, NO_SITE).expect("storage");
        runtime.platform.store_wide(first.address, 1);
        runtime.platform.store_wide(first.address + 8, 2);
        assert_eq!(runtime.stack_top().sp, first.address + 16);
        let grown = runtime
            .storage_grow(first, 8, 1, first.address - STORAGE_HEADER_SIZE, NO_SITE)
            .expect("grown");
        assert_eq!(grown.address, first.address);
        assert_eq!(runtime.stack_top().sp, first.address + 24);
        assert_eq!(runtime.storage_capacity(grown), 3);
    }

    #[test]
    fn extension_is_refused_when_something_was_allocated_after_the_storage() {
        let runtime = started();
        let first = runtime.storage_allocate(8, 2, NO_SITE).expect("storage");
        runtime.allocate_block(8, NO_SITE).expect("something else");
        let grown = runtime
            .storage_grow(first, 8, 1, first.address - STORAGE_HEADER_SIZE, NO_SITE)
            .expect("grown");
        assert_ne!(grown.address, first.address);
    }

    #[test]
    fn extension_is_refused_when_the_storage_is_below_the_floor() {
        let runtime = started();
        let first = runtime.storage_allocate(8, 2, NO_SITE).expect("storage");
        let floor = first.address - STORAGE_HEADER_SIZE + 8;
        let grown = runtime
            .storage_grow(first, 8, 1, floor, NO_SITE)
            .expect("grown");
        assert_ne!(grown.address, first.address);
    }

    #[test]
    fn extension_is_refused_without_the_flag() {
        let runtime = started();
        let first = runtime.storage_allocate(8, 2, NO_SITE).expect("storage");
        let grown = runtime
            .storage_grow(first, 8, 1, 0, NO_SITE)
            .expect("grown");
        assert_ne!(grown.address, first.address);
    }

    #[test]
    fn extension_stops_at_the_end_of_the_segment() {
        let runtime = started();
        let top = runtime.stack_top();
        let free = top.limit - top.sp - STORAGE_HEADER_SIZE;
        let first = runtime
            .storage_allocate(1, free - 16, NO_SITE)
            .expect("nearly all the segment");
        let grown = runtime
            .storage_grow(first, 1, 64, first.address - STORAGE_HEADER_SIZE, NO_SITE)
            .expect("grown");
        assert_ne!(grown.address, first.address);
    }

    #[test]
    fn a_literal_storage_whose_capacity_equals_its_use_is_copied() {
        let runtime = started();
        let literal = runtime.storage_allocate(8, 2, NO_SITE).expect("storage");
        let grown = runtime
            .storage_grow(literal, 8, 1, 0, NO_SITE)
            .expect("grown");
        assert_ne!(grown.address, literal.address);
    }

    #[test]
    fn concatenation_copies_the_items_of_the_second_view_after_the_first() {
        let runtime = started();
        let mut left = View::EMPTY;
        let mut right = View::EMPTY;
        for value in [1, 2] {
            left = push_word(&runtime, left, 8, value);
        }
        for value in [3, 4, 5] {
            right = push_word(&runtime, right, 8, value);
        }
        let joined = runtime
            .storage_concat(left, right, 8, 0, NO_SITE)
            .expect("joined");
        assert_eq!(words(&runtime, joined), vec![1, 2, 3, 4, 5]);
        assert_eq!(words(&runtime, left), vec![1, 2]);
    }

    #[test]
    fn concatenating_a_view_with_itself_doubles_it() {
        let runtime = started();
        let mut view = View::EMPTY;
        for value in [7, 8, 9] {
            view = push_word(&runtime, view, 8, value);
        }
        let doubled = runtime
            .storage_concat(view, view, 8, 0, NO_SITE)
            .expect("doubled");
        assert_eq!(words(&runtime, doubled), vec![7, 8, 9, 7, 8, 9]);
    }

    #[test]
    fn prepending_copies_and_puts_room_in_front() {
        let runtime = started();
        let mut view = View::EMPTY;
        for value in [2, 3] {
            view = push_word(&runtime, view, 8, value);
        }
        let grown = runtime
            .storage_prepend(view, 8, 1, NO_SITE)
            .expect("prepended");
        runtime.platform.store_wide(grown.address, 1);
        assert_eq!(words(&runtime, grown), vec![1, 2, 3]);
        assert_eq!(words(&runtime, view), vec![2, 3]);
    }

    #[test]
    fn slices_clamp_and_never_copy() {
        let runtime = started();
        let mut view = View::EMPTY;
        for value in [1, 2, 3, 4] {
            view = push_word(&runtime, view, 8, value);
        }
        let middle = runtime.array_slice(view, 1, 3, 8);
        assert_eq!(words(&runtime, middle), vec![2, 3]);
        assert_eq!(middle.address, view.address + 8);
        assert_eq!(
            words(&runtime, runtime.array_slice(view, -5, 99, 8)),
            vec![1, 2, 3, 4]
        );
        assert_eq!(runtime.array_slice(view, 3, 1, 8), View::EMPTY);
        assert_eq!(runtime.array_slice(view, 9, 12, 8), View::EMPTY);
        assert!(!runtime.array_slice(view, 0, 4, 8).at_storage_start);
    }

    #[test]
    fn reversing_makes_new_storage() {
        let runtime = started();
        let mut view = View::EMPTY;
        for value in [1, 2, 3] {
            view = push_word(&runtime, view, 8, value);
        }
        let reversed = runtime.array_reverse(view, 8, NO_SITE).expect("reversed");
        assert_eq!(words(&runtime, reversed), vec![3, 2, 1]);
        assert_eq!(words(&runtime, view), vec![1, 2, 3]);
    }

    #[test]
    fn a_range_holds_its_start_up_to_but_not_its_end() {
        let runtime = started();
        let range = runtime.array_range(-1, 3, NO_SITE).expect("range");
        assert_eq!(words(&runtime, range), vec![u64::MAX, 0, 1, 2]);
        assert_eq!(runtime.array_range(5, 5, NO_SITE), Ok(View::EMPTY));
        assert_eq!(runtime.array_range(5, 1, NO_SITE), Ok(View::EMPTY));
    }

    #[test]
    fn a_range_larger_than_memory_is_the_memory_defect_with_the_site() {
        let runtime = started();
        assert_eq!(
            runtime.array_range(0, i64::MAX, 5),
            Err(Stop::out_of_memory(5))
        );
        assert_eq!(
            runtime.array_range(0, 100_000_000, 6),
            Err(Stop::out_of_memory(6))
        );
    }

    #[test]
    fn items_with_no_size_grow_without_moving_memory() {
        let runtime = started();
        let mut view = View::EMPTY;
        for _ in 0..100 {
            view = runtime.storage_grow(view, 0, 1, 0, NO_SITE).expect("grown");
        }
        assert_eq!(view.len, 100);
    }

    #[test]
    fn appending_n_items_allocates_a_number_of_bytes_linear_in_n() {
        let runtime = started();
        let mut view = View::EMPTY;
        let mut allocated: u64 = 0;
        for value in 0..10_000u64 {
            let before = runtime.stack_top().sp;
            view = push_word(&runtime, view, 8, value);
            let after = runtime.stack_top().sp;
            allocated += u64::from(after.saturating_sub(before));
        }
        assert!(
            allocated < 10_000 * 8 * 4,
            "{allocated} bytes for 10000 items"
        );
        assert_eq!(view.len, 10_000);
    }

    fn spare_array(runtime: &Runtime<TestPlatform>) -> View {
        let mut view = View::EMPTY;
        for value in [1, 2] {
            let grown = runtime.storage_grow(view, 8, 1, 1, NO_SITE).expect("room");
            runtime
                .platform
                .store_wide(grown.address + (grown.len - 1) * 8, value);
            view = grown;
        }
        assert_eq!(runtime.storage_capacity(view), 4);
        view
    }

    #[test]
    fn a_grow_that_does_not_consume_never_shares_storage_with_its_base() {
        let runtime = started();
        let base = spare_array(&runtime);
        let grown = runtime.storage_grow(base, 8, 1, 0, NO_SITE).expect("grown");
        assert_ne!(grown.address, base.address);
        runtime.platform.store_wide(grown.address, 99);
        assert_eq!(words(&runtime, base), vec![1, 2]);
        assert_eq!(words(&runtime, grown)[1..], [2, 0]);
    }

    #[test]
    fn a_grow_that_consumes_writes_into_the_spare_capacity_of_its_base() {
        let runtime = started();
        let base = spare_array(&runtime);
        let grown = runtime.storage_grow(base, 8, 1, 1, NO_SITE).expect("grown");
        assert_eq!(grown.address, base.address);
    }

    #[test]
    fn appending_nothing_without_consuming_still_copies() {
        let runtime = started();
        let base = spare_array(&runtime);
        let same = runtime.storage_grow(base, 8, 0, 0, NO_SITE).expect("copy");
        assert_ne!(same.address, base.address);
        assert_eq!(words(&runtime, same), vec![1, 2]);
        runtime.platform.store_wide(same.address, 7);
        assert_eq!(words(&runtime, base), vec![1, 2]);
        assert_eq!(
            runtime.storage_grow(base, 8, 0, 1, NO_SITE).expect("kept"),
            base
        );
    }

    #[test]
    fn a_concatenation_never_hands_back_the_storage_of_either_operand() {
        let runtime = started();
        let other = spare_array(&runtime);
        for floor in [0, 1] {
            let from_empty = runtime
                .storage_concat(View::EMPTY, other, 8, floor, NO_SITE)
                .expect("copy of other");
            assert_ne!(from_empty.address, other.address);
            assert_eq!(words(&runtime, from_empty), vec![1, 2]);
        }
        let with_nothing = runtime
            .storage_concat(other, View::EMPTY, 8, 0, NO_SITE)
            .expect("copy of base");
        assert_ne!(with_nothing.address, other.address);
    }

    #[test]
    fn slices_cannot_be_grown_in_place_even_when_they_cover_the_whole_storage() {
        let runtime = started();
        let base = spare_array(&runtime);
        let whole = runtime.array_slice(base, 0, 2, 8);
        assert!(!whole.at_storage_start);
        let grown = runtime
            .storage_grow(whole, 8, 1, 1, NO_SITE)
            .expect("grown");
        assert_ne!(grown.address, base.address);
    }
}
