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

pub(crate) fn write_header<P: Platform>(platform: &P, segment: u32, previous: u32, size: u32) {
    set_segment_previous(platform, segment, previous);
    platform.store(segment + SIZE_OFFSET, size);
}

pub struct Pool {
    base: Cell<u32>,
    top: Cell<u32>,
    free: Cell<u32>,
    live_bytes: Cell<u32>,
    peak_bytes: Cell<u32>,
}

impl Pool {
    pub const fn new() -> Self {
        Pool {
            base: Cell::new(0),
            top: Cell::new(0),
            free: Cell::new(FREE_LIST_END),
            live_bytes: Cell::new(0),
            peak_bytes: Cell::new(0),
        }
    }

    pub fn reset(&self, static_end: u32) -> bool {
        let Some(padded) = static_end.checked_add(SEGMENT_SIZE - 1) else {
            return false;
        };
        self.base.set(padded & !(SEGMENT_SIZE - 1));
        self.top.set(padded & !(SEGMENT_SIZE - 1));
        self.free.set(FREE_LIST_END);
        self.live_bytes.set(0);
        self.peak_bytes.set(0);
        true
    }

    pub fn base(&self) -> u32 {
        self.base.get()
    }

    pub fn acquire<P: Platform>(&self, platform: &P, segments: u32) -> Option<u32> {
        let bytes = u32::try_from(u64::from(segments) * u64::from(SEGMENT_SIZE)).ok()?;
        if bytes == 0 {
            return None;
        }
        let segment = self
            .take_free(platform, bytes, false)
            .or_else(|| self.take_free(platform, bytes, true))
            .or_else(|| self.take_fresh(platform, bytes))?;
        let live = self.live_bytes.get() + bytes;
        self.live_bytes.set(live);
        self.peak_bytes.set(live.max(self.peak_bytes.get()));
        Some(segment)
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn peak_bytes(&self) -> u32 {
        self.peak_bytes.get()
    }

    pub fn release<P: Platform>(&self, platform: &P, segment: u32) {
        let size = segment_size(platform, segment);
        self.live_bytes.set(self.live_bytes.get() - size);
        let mut link = FREE_LIST_END;
        let mut before = FREE_LIST_END;
        let mut after = self.free.get();
        while after != FREE_LIST_END && after < segment {
            link = before;
            before = after;
            after = segment_previous(platform, after);
        }
        let mut end = segment + size;
        if end == after {
            end += segment_size(platform, after);
            after = segment_previous(platform, after);
        }
        let start = if before != FREE_LIST_END && before + segment_size(platform, before) == segment
        {
            let start = before;
            before = link;
            start
        } else {
            segment
        };
        let replacement = if end == self.top.get() {
            self.top.set(start);
            FREE_LIST_END
        } else {
            write_header(platform, start, after, end - start);
            start
        };
        if before == FREE_LIST_END {
            self.free.set(replacement);
        } else {
            set_segment_previous(platform, before, replacement);
        }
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
        assert_eq!(pool.acquire(&platform, 1), Some(first));
        assert_eq!(pool.acquire(&platform, 1), Some(second));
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
        pool.acquire(&platform, 1).expect("live after span");
        pool.release(&platform, span);
        assert_eq!(pool.acquire(&platform, 1), Some(span));
        assert_eq!(pool.acquire(&platform, 1), Some(span + SEGMENT_SIZE));
        assert_eq!(pool.acquire(&platform, 1), Some(span + 2 * SEGMENT_SIZE));
        assert_eq!(pool.acquire(&platform, 1), Some(span + 4 * SEGMENT_SIZE));
    }

    #[test]
    fn a_span_skips_free_segments_that_are_too_small() {
        let platform = TestPlatform::new(2, 16);
        let pool = pool_over(&platform);
        let small = pool.acquire(&platform, 1).expect("small");
        pool.acquire(&platform, 1).expect("separator");
        let large = pool.acquire(&platform, 2).expect("large");
        pool.acquire(&platform, 1).expect("live after large");
        pool.release(&platform, small);
        pool.release(&platform, large);
        assert_eq!(pool.acquire(&platform, 2), Some(large));
        assert_eq!(pool.acquire(&platform, 1), Some(small));
    }

    #[test]
    fn adjacent_holes_and_the_unused_end_form_one_span_at_the_limit() {
        let platform = TestPlatform::new(2, 8);
        let pool = pool_over(&platform);
        let first = pool.acquire(&platform, 1).unwrap();
        let middle = pool.acquire(&platform, 2).unwrap();
        let last = pool.acquire(&platform, 2).unwrap();
        let guard = pool.acquire(&platform, 1).unwrap();
        pool.release(&platform, first);
        pool.release(&platform, last);
        pool.release(&platform, middle);
        let all = pool.acquire(&platform, 5).expect("[memory.scope.free]");
        assert_eq!(all, first);
        pool.release(&platform, all);
        pool.release(&platform, guard);
        assert_eq!(
            pool.acquire(&platform, 7),
            Some(first),
            "[memory.scope.free]"
        );
    }

    #[test]
    fn random_span_lifetimes_never_overlap_or_lose_pages() {
        for mut seed in 1..=12u64 {
            let platform = TestPlatform::new(2, 1024);
            let pool = pool_over(&platform);
            let mut next = || {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                (seed >> 32) as usize
            };
            let mut live = Vec::<(u32, u32)>::new();
            let mut pages = 0;
            let mut peak = 0;
            for _ in 0..5000 {
                if live.is_empty() || (live.len() < 24 && next() % 2 == 0) {
                    let count = 1 + (next() % 16) as u32;
                    let start = pool
                        .acquire(&platform, count)
                        .expect("[memory.alloc.model]");
                    let end = start + count * SEGMENT_SIZE;
                    assert!(
                        live.iter().all(|&(a, b)| end <= a || b <= start),
                        "[memory.value.semantics]"
                    );
                    live.push((start, end));
                    pages += count;
                    peak = peak.max(pages);
                    assert!(platform.pages() - 1 <= 3 * peak, "[memory.scope.free]");
                } else {
                    let (a, b) = live.swap_remove(next() % live.len());
                    assert_eq!(
                        segment_size(&platform, a),
                        b - a,
                        "[memory.value.semantics]"
                    );
                    pages -= (b - a) / SEGMENT_SIZE;
                    pool.release(&platform, a);
                }
                assert_eq!(pool.live_bytes.get(), pages * SEGMENT_SIZE);
                assert_eq!(pool.peak_bytes(), peak * SEGMENT_SIZE);
            }
            for (a, _) in live {
                pool.release(&platform, a);
            }
            assert_eq!(pool.top.get(), POOL_BASE, "[memory.scope.free]");
            assert_eq!(pool.free.get(), FREE_LIST_END, "[memory.scope.free]");
            assert_eq!(
                pool.acquire(&platform, platform.pages() - 1),
                Some(POOL_BASE)
            );
        }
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
