use core::cell::Cell;
use core::mem::offset_of;

use tero_abi::{SEGMENT_SIZE, SegmentHeader};

use crate::platform::Platform;

const PREVIOUS_OFFSET: u32 = offset_of!(SegmentHeader, previous) as u32;
const SIZE_OFFSET: u32 = offset_of!(SegmentHeader, size) as u32;
const PAGE_SIZE: u64 = 65_536;
const FREE_LIST_END: u32 = 0;

pub fn segment_previous<P: Platform>(platform: &P, segment: u32) -> u32 {
    platform.load(segment + PREVIOUS_OFFSET)
}

const PREVIOUS_SP: u32 = offset_of!(SegmentHeader, previous_sp) as u32;
pub fn previous_sp(p: &impl Platform, seg: u32) -> u32 {
    p.load(seg + PREVIOUS_SP)
}
pub fn link_stack(p: &impl Platform, seg: u32, previous: u32, sp: u32) {
    set_segment_previous(p, seg, previous);
    p.store(seg + PREVIOUS_SP, sp);
}

fn set_segment_previous<P: Platform>(platform: &P, segment: u32, previous: u32) {
    platform.store(segment + PREVIOUS_OFFSET, previous);
}

pub fn segment_size<P: Platform>(platform: &P, segment: u32) -> u32 {
    platform.load(segment + SIZE_OFFSET)
}

fn write_header<P: Platform>(platform: &P, segment: u32, previous: u32, size: u32) {
    set_segment_previous(platform, segment, previous);
    platform.store(segment + SIZE_OFFSET, size);
}

pub struct Pool {
    top: Cell<u32>,
    free: Cell<u32>,
}

impl Pool {
    pub const fn new() -> Self {
        Pool {
            top: Cell::new(0),
            free: Cell::new(FREE_LIST_END),
        }
    }

    pub fn reset(&self, static_end: u32) -> bool {
        let Some(padded) = static_end.checked_add(SEGMENT_SIZE - 1) else {
            return false;
        };
        self.top.set(padded & !(SEGMENT_SIZE - 1));
        self.free.set(FREE_LIST_END);
        true
    }

    pub fn acquire<P: Platform>(&self, platform: &P, segments: u32) -> Option<u32> {
        let bytes = u32::try_from(u64::from(segments) * u64::from(SEGMENT_SIZE)).ok()?;
        if bytes == 0 {
            return None;
        }
        self.take_free(platform, bytes, false)
            .or_else(|| self.take_free(platform, bytes, true))
            .or_else(|| self.take_fresh(platform, bytes))
    }

    pub fn release<P: Platform>(&self, platform: &P, segment: u32) {
        let size = segment_size(platform, segment);
        write_header(platform, segment, self.free.get(), size);
        self.free.set(segment);
    }

    fn take_free<P: Platform>(&self, platform: &P, bytes: u32, split: bool) -> Option<u32> {
        let mut link: Option<u32> = None;
        let mut candidate = self.free.get();
        while candidate != FREE_LIST_END {
            let size = segment_size(platform, candidate);
            let next = segment_previous(platform, candidate);
            if size == bytes || (split && size > bytes) {
                let remainder = size - bytes;
                let replacement = if remainder == 0 {
                    next
                } else {
                    let rest = candidate + bytes;
                    write_header(platform, rest, next, remainder);
                    rest
                };
                match link {
                    Some(before) => set_segment_previous(platform, before, replacement),
                    None => self.free.set(replacement),
                }
                write_header(platform, candidate, 0, bytes);
                return Some(candidate);
            }
            link = Some(candidate);
            candidate = next;
        }
        None
    }

    fn take_fresh<P: Platform>(&self, platform: &P, bytes: u32) -> Option<u32> {
        let segment = self.top.get();
        let end = u64::from(segment) + u64::from(bytes);
        if end > u64::from(u32::MAX) {
            return None;
        }
        let have = u64::from(platform.memory_pages());
        let need = end.div_ceil(PAGE_SIZE);
        if need > have && !platform.grow_memory((need - have) as u32) {
            return None;
        }
        self.top.set(end as u32);
        write_header(platform, segment, 0, bytes);
        Some(segment)
    }
}

impl Default for Pool {
    fn default() -> Self {
        Pool::new()
    }
}

#[cfg(test)]
mod tests {
    use tero_abi::SEGMENT_SIZE;

    use super::*;
    use crate::testing::{POOL_BASE, TestPlatform};

    fn pool_over(platform: &TestPlatform) -> Pool {
        let pool = Pool::new();
        assert!(pool.reset(0x1000));
        assert_eq!(platform.pages(), 2);
        pool
    }

    #[test]
    fn fresh_segments_follow_the_static_data_one_after_another() {
        let platform = TestPlatform::new(2, 16);
        let pool = pool_over(&platform);
        let first = pool.acquire(&platform, 1).expect("first");
        let second = pool.acquire(&platform, 1).expect("second");
        assert_eq!(first, POOL_BASE);
        assert_eq!(second, POOL_BASE + SEGMENT_SIZE);
        assert_eq!(segment_size(&platform, first), SEGMENT_SIZE);
        assert_eq!(segment_previous(&platform, first), 0);
    }

    #[test]
    fn memory_grows_only_when_the_pool_runs_past_its_end() {
        let platform = TestPlatform::new(2, 16);
        let pool = pool_over(&platform);
        pool.acquire(&platform, 1).expect("fits in the second page");
        assert_eq!(platform.pages(), 2);
        pool.acquire(&platform, 1).expect("needs a third page");
        assert_eq!(platform.pages(), 3);
    }

    #[test]
    fn a_released_segment_is_handed_out_again_before_new_memory() {
        let platform = TestPlatform::new(2, 16);
        let pool = pool_over(&platform);
        let first = pool.acquire(&platform, 1).expect("first");
        let second = pool.acquire(&platform, 1).expect("second");
        pool.release(&platform, first);
        pool.release(&platform, second);
        assert_eq!(pool.acquire(&platform, 1), Some(second));
        assert_eq!(pool.acquire(&platform, 1), Some(first));
        assert_eq!(
            pool.acquire(&platform, 1),
            Some(POOL_BASE + 2 * SEGMENT_SIZE)
        );
    }

    #[test]
    fn a_span_is_adjacent_segments_with_one_header() {
        let platform = TestPlatform::new(2, 16);
        let pool = pool_over(&platform);
        let span = pool.acquire(&platform, 3).expect("span");
        assert_eq!(segment_size(&platform, span), 3 * SEGMENT_SIZE);
        assert_eq!(pool.acquire(&platform, 1), Some(span + 3 * SEGMENT_SIZE));
    }

    #[test]
    fn a_released_span_is_split_for_smaller_requests() {
        let platform = TestPlatform::new(2, 16);
        let pool = pool_over(&platform);
        let span = pool.acquire(&platform, 3).expect("span");
        pool.release(&platform, span);
        assert_eq!(pool.acquire(&platform, 1), Some(span));
        assert_eq!(pool.acquire(&platform, 1), Some(span + SEGMENT_SIZE));
        assert_eq!(pool.acquire(&platform, 1), Some(span + 2 * SEGMENT_SIZE));
        assert_eq!(pool.acquire(&platform, 1), Some(span + 3 * SEGMENT_SIZE));
    }

    #[test]
    fn a_span_skips_free_segments_that_are_too_small() {
        let platform = TestPlatform::new(2, 16);
        let pool = pool_over(&platform);
        let small = pool.acquire(&platform, 1).expect("small");
        let large = pool.acquire(&platform, 2).expect("large");
        pool.release(&platform, small);
        pool.release(&platform, large);
        assert_eq!(pool.acquire(&platform, 2), Some(large));
        assert_eq!(pool.acquire(&platform, 1), Some(small));
    }

    #[test]
    fn the_pool_stops_at_the_memory_maximum() {
        let platform = TestPlatform::new(2, 5);
        let pool = pool_over(&platform);
        for _ in 0..4 {
            assert!(pool.acquire(&platform, 1).is_some());
        }
        assert_eq!(pool.acquire(&platform, 1), None);
        assert_eq!(platform.pages(), 5);
    }

    #[test]
    fn a_span_that_does_not_fit_leaves_the_pool_unchanged() {
        let platform = TestPlatform::new(2, 5);
        let pool = pool_over(&platform);
        assert_eq!(pool.acquire(&platform, 5), None);
        assert_eq!(platform.pages(), 2);
        assert_eq!(pool.acquire(&platform, 4), Some(POOL_BASE));
    }

    #[test]
    fn a_request_that_cannot_be_addressed_fails() {
        let platform = TestPlatform::new(2, 5);
        let pool = pool_over(&platform);
        assert_eq!(pool.acquire(&platform, 65_536), None);
        assert_eq!(pool.acquire(&platform, 0), None);
    }

    #[test]
    fn the_last_segment_below_four_gibibytes_is_never_handed_out() {
        let platform = TestPlatform::new(2, 5);
        let pool = Pool::new();
        assert!(pool.reset(0xFFFE_0001));
        assert_eq!(pool.acquire(&platform, 1), None);
    }

    #[test]
    fn static_data_that_reaches_the_address_limit_is_refused() {
        assert!(!Pool::new().reset(u32::MAX));
    }
}
