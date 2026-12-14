use tero_abi::{SEGMENT_HEADER_SIZE, SEGMENT_SIZE, offset};

use crate::int_text::IntText;
use crate::platform::Platform;
use crate::pool::{segment_previous, segment_size, set_segment_previous};
use crate::runtime::{Runtime, Stop};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StackTop {
    pub sp: u32,
    pub limit: u32,
    pub base: u32,
}

impl StackTop {
    pub fn in_segment(segment: u32, size: u32) -> StackTop {
        StackTop {
            sp: segment + SEGMENT_HEADER_SIZE,
            limit: segment + size,
            base: segment + SEGMENT_HEADER_SIZE,
        }
    }

    fn segment(self) -> Result<u32, Stop> {
        self.base
            .checked_sub(SEGMENT_HEADER_SIZE)
            .ok_or(Stop::corrupt())
    }
}

impl<P: Platform> Runtime<P> {
    pub(crate) fn stack_top(&self) -> StackTop {
        StackTop {
            sp: self.register(offset::REGISTERS_SP),
            limit: self.register(offset::REGISTERS_LIMIT),
            base: self.register(offset::REGISTERS_BASE),
        }
    }

    pub(crate) fn set_stack_top(&self, top: StackTop) {
        self.set_register(offset::REGISTERS_SP, top.sp);
        self.set_register(offset::REGISTERS_LIMIT, top.limit);
        self.set_register(offset::REGISTERS_BASE, top.base);
    }

    pub fn stack_grow(&self, size: u32, site: i32) -> Result<u32, Stop> {
        self.require_initialised()?;
        let rounded = size
            .checked_add(7)
            .map(|padded| padded & !7)
            .ok_or(Stop::out_of_memory(site))?;
        let block = self.link_segment(rounded, site)?;
        let mut top = self.stack_top();
        top.sp = block + rounded;
        self.set_stack_top(top);
        Ok(block)
    }

    pub fn stack_reset(&self, mark: u32) -> Result<(), Stop> {
        self.require_initialised()?;
        let mut top = self.stack_top();
        if top.base <= mark && mark <= top.sp {
            top.sp = mark;
            self.set_stack_top(top);
            return Ok(());
        }
        let current = top.segment()?;
        if contains(current, segment_size(&self.platform, current), mark) {
            return Err(Stop::corrupt());
        }
        let mut released = current;
        loop {
            let previous = segment_previous(&self.platform, released);
            self.pool.release(&self.platform, released);
            if previous == 0 {
                return Err(Stop::corrupt());
            }
            let size = segment_size(&self.platform, previous);
            if contains(previous, size, mark) {
                let mut landed = StackTop::in_segment(previous, size);
                landed.sp = mark;
                self.set_stack_top(landed);
                return Ok(());
            }
            released = previous;
        }
    }

    pub fn write_int(&self, value: i64, site: i32) -> Result<(), Stop> {
        self.require_initialised()?;
        let text = IntText::new(value);
        let bytes = text.as_bytes();
        let length = bytes.len() as u32;
        let top = self.stack_top();
        let fits = u64::from(top.sp) + u64::from(length) <= u64::from(top.limit);
        let start = if fits {
            top.sp
        } else {
            self.link_segment(length, site)?
        };
        self.platform.store_bytes(start, bytes);
        let mut top = self.stack_top();
        top.sp = start + length;
        self.set_stack_top(top);
        Ok(())
    }

    pub(crate) fn link_segment(&self, payload: u32, site: i32) -> Result<u32, Stop> {
        let top = self.stack_top();
        let previous = top.segment()?;
        let segments =
            (u64::from(payload) + u64::from(SEGMENT_HEADER_SIZE)).div_ceil(u64::from(SEGMENT_SIZE));
        let segment = u32::try_from(segments)
            .ok()
            .and_then(|count| self.pool.acquire(&self.platform, count))
            .ok_or(Stop::out_of_memory(site))?;
        set_segment_previous(&self.platform, segment, previous);
        let size = segment_size(&self.platform, segment);
        let linked = StackTop::in_segment(segment, size);
        self.set_stack_top(linked);
        Ok(linked.base)
    }

    pub(crate) fn release_stack(&self, top: StackTop) -> Result<(), Stop> {
        let mut segment = top.segment()?;
        while segment != 0 {
            let previous = segment_previous(&self.platform, segment);
            self.pool.release(&self.platform, segment);
            segment = previous;
        }
        Ok(())
    }
}

fn contains(segment: u32, size: u32, address: u32) -> bool {
    address >= segment + SEGMENT_HEADER_SIZE
        && u64::from(address) <= u64::from(segment) + u64::from(size)
}

#[cfg(test)]
mod tests {
    use tero_abi::{NO_SITE, SEGMENT_SIZE};

    use super::*;
    use crate::testing::{POOL_BASE, TestPlatform, runtime};

    const PAYLOAD: u32 = SEGMENT_SIZE - SEGMENT_HEADER_SIZE;

    fn started(maximum_pages: u32) -> Runtime<TestPlatform> {
        let runtime = runtime(2, maximum_pages);
        runtime.start_main_task().expect("task started");
        let saved = runtime.main_task_block() + crate::task::REGISTERS;
        runtime.copy_registers(saved, runtime.registers_address());
        runtime
    }

    fn allocate(runtime: &Runtime<TestPlatform>, size: u32) -> Result<u32, Stop> {
        let top = runtime.stack_top();
        let rounded = (size + 7) & !7;
        let end = top.sp + rounded;
        if end > top.limit {
            runtime.stack_grow(size, NO_SITE)
        } else {
            runtime.set_stack_top(StackTop { sp: end, ..top });
            Ok(top.sp)
        }
    }

    fn release(runtime: &Runtime<TestPlatform>, mark: u32) {
        let top = runtime.stack_top();
        if top.base <= mark && mark <= top.sp {
            runtime.set_stack_top(StackTop { sp: mark, ..top });
        } else {
            runtime.stack_reset(mark).expect("reset");
        }
    }

    fn segment_of(address: u32) -> u32 {
        address / SEGMENT_SIZE
    }

    #[test]
    fn a_started_stack_is_one_empty_segment() {
        let runtime = started(16);
        let top = runtime.stack_top();
        assert_eq!(top.base, POOL_BASE + SEGMENT_HEADER_SIZE);
        assert_eq!(top.sp, top.base);
        assert_eq!(top.limit, POOL_BASE + SEGMENT_SIZE);
    }

    #[test]
    fn allocations_that_fit_stay_in_the_segment() {
        let runtime = started(16);
        let first = allocate(&runtime, 100).expect("first");
        let second = allocate(&runtime, 100).expect("second");
        assert_eq!(second, first + 104);
        assert_eq!(segment_of(first), segment_of(second));
    }

    #[test]
    fn a_block_that_does_not_fit_starts_a_linked_segment() {
        let runtime = started(16);
        let first_top = runtime.stack_top();
        allocate(&runtime, 40_000).expect("first");
        let block = allocate(&runtime, 40_000).expect("second");
        let top = runtime.stack_top();
        assert_eq!(block, POOL_BASE + SEGMENT_SIZE + SEGMENT_HEADER_SIZE);
        assert_eq!(top.base, block);
        assert_eq!(top.sp, block + 40_000);
        assert_eq!(top.limit, POOL_BASE + 2 * SEGMENT_SIZE);
        assert_eq!(
            segment_previous(&runtime.platform, block - SEGMENT_HEADER_SIZE),
            first_top.base - SEGMENT_HEADER_SIZE
        );
    }

    #[test]
    fn sizes_are_rounded_up_to_eight_bytes() {
        let runtime = started(16);
        allocate(&runtime, PAYLOAD - 4).expect("fills the segment");
        let block = runtime.stack_grow(5, NO_SITE).expect("grown");
        assert_eq!(runtime.stack_top().sp, block + 8);
        assert_eq!(block % 8, 0);
    }

    #[test]
    fn three_segments_are_linked_and_released_to_a_mark_in_the_first() {
        let runtime = started(16);
        let mark = runtime.stack_top().sp;
        let blocks: Vec<u32> = (0..3)
            .map(|_| allocate(&runtime, 40_000).expect("block"))
            .collect();
        let segments: Vec<u32> = blocks.iter().map(|block| segment_of(*block)).collect();
        assert_eq!(segments, [1, 2, 3]);
        release(&runtime, mark);
        let top = runtime.stack_top();
        assert_eq!(top.sp, mark);
        assert_eq!(top.limit, POOL_BASE + SEGMENT_SIZE);
        let again: Vec<u32> = (0..2)
            .map(|_| segment_of(allocate(&runtime, 40_000).expect("block")))
            .collect();
        assert_eq!(again, [1, 2]);
    }

    #[test]
    fn a_mark_in_the_middle_segment_keeps_the_segments_below_it() {
        let runtime = started(16);
        allocate(&runtime, 40_000).expect("first");
        let middle = allocate(&runtime, 40_000).expect("second");
        let mark = runtime.stack_top().sp;
        allocate(&runtime, 40_000).expect("third");
        release(&runtime, mark);
        let top = runtime.stack_top();
        assert_eq!(top.sp, mark);
        assert_eq!(top.base, middle);
        assert_eq!(top.limit, POOL_BASE + 2 * SEGMENT_SIZE);
    }

    #[test]
    fn a_mark_at_the_end_of_a_full_segment_lands_in_that_segment() {
        let runtime = started(16);
        allocate(&runtime, PAYLOAD).expect("fills the segment");
        let top = runtime.stack_top();
        assert_eq!(top.sp, top.limit);
        let mark = top.sp;
        allocate(&runtime, 8).expect("next segment");
        release(&runtime, mark);
        assert_eq!(runtime.stack_top(), top);
    }

    #[test]
    fn a_block_larger_than_a_segment_takes_a_span() {
        let runtime = started(16);
        let mark = runtime.stack_top().sp;
        let size = 3 * SEGMENT_SIZE;
        let block = allocate(&runtime, size).expect("span");
        let top = runtime.stack_top();
        assert_eq!(
            segment_size(&runtime.platform, block - SEGMENT_HEADER_SIZE),
            4 * SEGMENT_SIZE
        );
        assert_eq!(top.sp, block + size);
        assert_eq!(top.limit, block - SEGMENT_HEADER_SIZE + 4 * SEGMENT_SIZE);
        release(&runtime, mark);
        assert_eq!(runtime.stack_top().sp, mark);
    }

    #[test]
    fn running_out_of_memory_is_the_memory_defect_with_the_site_of_the_allocation() {
        let runtime = started(4);
        for _ in 0..3 {
            allocate(&runtime, PAYLOAD).expect("a segment of the pool");
        }
        let before = runtime.stack_top();
        assert_eq!(runtime.stack_grow(PAYLOAD, 7), Err(Stop::out_of_memory(7)));
        assert_eq!(runtime.stack_top(), before);
    }

    #[test]
    fn a_request_beyond_the_address_space_is_the_memory_defect() {
        let runtime = started(16);
        for size in [u32::MAX, u32::MAX - 7, 0xFFFF_F000] {
            assert_eq!(runtime.stack_grow(size, 3), Err(Stop::out_of_memory(3)));
        }
    }

    #[test]
    fn memory_is_reused_so_a_loop_over_a_boundary_never_exhausts_it() {
        let runtime = started(4);
        let mark = runtime.stack_top().sp;
        for _ in 0..1000 {
            allocate(&runtime, 40_000).expect("first");
            allocate(&runtime, 40_000).expect("second");
            release(&runtime, mark);
        }
        assert_eq!(runtime.stack_top().sp, mark);
    }

    #[test]
    fn a_mark_that_is_in_no_segment_is_corrupt() {
        let runtime = started(16);
        allocate(&runtime, 40_000).expect("first");
        allocate(&runtime, 40_000).expect("second");
        assert_eq!(runtime.stack_reset(8), Err(Stop::corrupt()));
    }

    #[test]
    fn a_mark_above_the_top_of_the_current_segment_is_corrupt() {
        let runtime = started(16);
        let top = runtime.stack_top();
        assert_eq!(runtime.stack_reset(top.sp + 8), Err(Stop::corrupt()));
    }

    #[test]
    fn write_int_appends_the_digits_without_padding() {
        let runtime = started(16);
        let start = runtime.stack_top().sp;
        runtime.write_int(-1_234_567, NO_SITE).expect("written");
        runtime.write_int(0, NO_SITE).expect("written");
        assert_eq!(runtime.stack_top().sp, start + 8 + 1);
        assert_eq!(runtime.platform.bytes(start, 9), b"-12345670");
    }

    #[test]
    fn write_int_writes_the_smallest_int_in_full() {
        let runtime = started(16);
        let start = runtime.stack_top().sp;
        runtime.write_int(i64::MIN, NO_SITE).expect("written");
        assert_eq!(runtime.platform.bytes(start, 20), b"-9223372036854775808");
        assert_eq!(runtime.stack_top().sp, start + 20);
    }

    #[test]
    fn write_int_starts_a_new_segment_when_the_digits_do_not_fit() {
        let runtime = started(16);
        allocate(&runtime, PAYLOAD - 8).expect("nearly full");
        runtime.write_int(i64::MIN, NO_SITE).expect("written");
        let top = runtime.stack_top();
        assert_eq!(top.base, POOL_BASE + SEGMENT_SIZE + SEGMENT_HEADER_SIZE);
        assert_eq!(top.sp, top.base + 20);
        assert_eq!(
            runtime.platform.bytes(top.base, 20),
            b"-9223372036854775808"
        );
    }

    #[test]
    fn write_int_out_of_memory_is_the_memory_defect_with_its_site() {
        let runtime = started(3);
        for _ in 0..2 {
            allocate(&runtime, PAYLOAD).expect("a segment of the pool");
        }
        assert_eq!(runtime.write_int(1, 9), Err(Stop::out_of_memory(9)));
    }

    #[test]
    fn the_stack_needs_a_started_task() {
        let runtime = runtime(2, 16);
        assert_eq!(runtime.stack_grow(8, NO_SITE), Err(Stop::corrupt()));
    }
}
