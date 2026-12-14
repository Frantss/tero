use crate::pool::{link_stack, previous_sp};
use crate::{Platform, Runtime, Stop};
use tero_abi::{SEGMENT_HEADER_SIZE, SEGMENT_SIZE};

const SLOT: u32 = 16;

impl<P: Platform> Runtime<P> {
    pub fn walk_top(&self) -> u32 {
        self.work.get()
    }

    pub fn walk_push(&self, site: i32) -> Result<u32, Stop> {
        let top = self.work.get();
        let slot = if top == 0 || top % SEGMENT_SIZE == SEGMENT_SIZE - SLOT {
            let p = &self.platform;
            let segment = self.pool.acquire(p, 1).ok_or(Stop::out_of_memory(site))?;
            link_stack(p, segment, top & !(SEGMENT_SIZE - 1), top);
            segment + SEGMENT_HEADER_SIZE
        } else {
            top + SLOT
        };
        self.work.set(slot);
        Ok(slot)
    }

    pub fn walk_pop(&self) -> Result<u32, Stop> {
        let top = self.work.get();
        if top == 0 {
            return Err(Stop::corrupt());
        }
        let previous = if top % SEGMENT_SIZE == SEGMENT_HEADER_SIZE {
            let segment = top - SEGMENT_HEADER_SIZE;
            let saved = previous_sp(&self.platform, segment);
            self.pool.release(&self.platform, segment);
            saved
        } else {
            top - SLOT
        };
        self.work.set(previous);
        Ok(previous)
    }
}

#[cfg(target_arch = "wasm32")]
mod exports {
    use crate::wasm::{runtime, settle};

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_walk_top() -> u32 {
        runtime().walk_top()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_walk_push(site: i32) -> u32 {
        settle(runtime().walk_push(site))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_walk_pop() -> u32 {
        settle(runtime().walk_pop())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{STATIC_END, TestPlatform};

    #[test]
    fn nested_walks_restore_their_floor_and_release_every_scratch_segment() {
        let r = Runtime::new(TestPlatform::new(2, 4));
        assert!(r.pool.reset(STATIC_END));
        let p = &r.platform;
        let slots = (SEGMENT_SIZE - SEGMENT_HEADER_SIZE) / SLOT;
        let floor = r.walk_push(71).unwrap();
        for i in 1..3 * slots {
            let addr = r.walk_push(71).unwrap();
            p.store(addr, i);
        }
        assert_eq!(
            r.walk_push(71),
            Err(Stop::out_of_memory(71)),
            "[memory.defect.memory]"
        );
        for i in (1..3 * slots).rev() {
            assert_eq!(p.load(r.walk_top()), i, "[memory.value.semantics]");
            r.walk_pop().unwrap();
        }
        assert_eq!(r.walk_top(), floor);
        assert_eq!(r.walk_pop(), Ok(0));
        assert!(r.pool.acquire(p, 3).is_some(), "[memory.scope.free]");
    }
}
