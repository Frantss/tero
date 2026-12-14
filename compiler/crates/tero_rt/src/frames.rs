use crate::pool::{segment_previous, segment_size, set_segment_previous};
use crate::stack::StackTop;
use crate::{Platform, Runtime, Stop};
use tero_abi::{FrameRoot, SEGMENT_HEADER_SIZE, SEGMENT_SIZE};

#[derive(Clone, Copy)]
pub(crate) struct Forwarding {
    segment: u32,
    capacity: u32,
    count: u32,
}

const ENTRY: u32 = 12;

impl Forwarding {
    pub const EMPTY: Self = Self {
        segment: 0,
        capacity: 0,
        count: 0,
    };

    fn slot(self, index: u32) -> u32 {
        self.segment + SEGMENT_HEADER_SIZE + index * ENTRY
    }

    fn find(self, p: &impl Platform, address: u32, length: u32) -> u32 {
        let mask = self.capacity - 1;
        let mut index = (address.rotate_right(3) ^ length).wrapping_mul(0x9e3779b9) & mask;
        loop {
            let slot = self.slot(index);
            let key = p.load(slot);
            if key == 0 || (key == address && p.load(slot + 4) == length) {
                return slot;
            }
            index = (index + 1) & mask;
        }
    }

    fn insert(&mut self, p: &impl Platform, address: u32, length: u32, dest: u32) {
        let slot = self.find(p, address, length);
        if p.load(slot) == 0 {
            self.count += 1;
        }
        p.store(slot, address);
        p.store(slot + 4, length);
        p.store(slot + 8, dest);
    }
}

impl<P: Platform> Runtime<P> {
    pub fn copy_lookup(&self, address: u32, length: u32) -> u32 {
        let table = self.forwarding.get();
        if table.count == 0 {
            return 0;
        }
        let slot = table.find(&self.platform, address, length);
        self.platform.load(slot + 8)
    }

    pub fn copy_record(&self, address: u32, length: u32, dest: u32, site: i32) -> Result<(), Stop> {
        let p = &self.platform;
        let mut table = self.forwarding.get();
        if table.count >= table.capacity / 2 {
            let capacity = (table.capacity * 2).max(32);
            let bytes = u64::from(capacity) * u64::from(ENTRY) + u64::from(SEGMENT_HEADER_SIZE);
            let pages = bytes.div_ceil(u64::from(SEGMENT_SIZE)) as u32;
            let segment = self
                .pool
                .acquire(p, pages)
                .ok_or(Stop::out_of_memory(site))?;
            let mut next = Forwarding {
                segment,
                capacity,
                count: 0,
            };
            for i in 0..capacity {
                let slot = next.slot(i);
                p.store(slot, 0);
                p.store(slot + 8, 0);
            }
            for i in 0..table.capacity {
                let slot = table.slot(i);
                let key = p.load(slot);
                if key != 0 {
                    next.insert(p, key, p.load(slot + 4), p.load(slot + 8));
                }
            }
            self.copy_end();
            table = next;
        }
        table.insert(p, address, length, dest);
        self.forwarding.set(table);
        Ok(())
    }

    pub fn copy_end(&self) {
        let table = self.forwarding.replace(Forwarding::EMPTY);
        if table.segment != 0 {
            self.pool.release(&self.platform, table.segment);
        }
    }

    pub fn frame_peak(&self, mark: u32, reset: u32) -> Result<u32, Stop> {
        if reset == 1 {
            self.peak.set((mark, 0));
            return Ok(0);
        }
        let (floor, peak) = self.peak.get();
        if floor == 0 {
            return Ok(0);
        }
        let p = &self.platform;
        let top = self.stack_top();
        let mut seg = top.base - SEGMENT_HEADER_SIZE;
        let mut end = top.sp;
        let mut bytes = 0;
        loop {
            let base = seg + SEGMENT_HEADER_SIZE;
            if (base..=end).contains(&floor) {
                bytes += end - floor;
                break;
            }
            bytes += end - base;
            seg = segment_previous(p, seg);
            if seg == 0 {
                return Err(Stop::corrupt());
            }
            end = seg + segment_size(p, seg);
        }
        let high = peak.max(bytes);
        self.peak.set((floor, high));
        Ok(if reset == 2 { bytes } else { high })
    }
    pub fn frame_room(&self, mark: u32) -> Result<u32, Stop> {
        let p = &self.platform;
        let mut seg = self.stack_top().base - SEGMENT_HEADER_SIZE;
        while seg != 0 {
            let limit = seg + segment_size(p, seg);
            if (seg + SEGMENT_HEADER_SIZE..=limit).contains(&mark) {
                return Ok(limit - mark);
            }
            seg = segment_previous(p, seg);
        }
        Err(Stop::corrupt())
    }

    fn slide_segment(&self, roots: u32, count: u32, start: u32, limit: u32) -> Result<u32, Stop> {
        let p = &self.platform;
        let mut cursor = start;
        let mut lower = start;
        loop {
            let mut source = limit;
            let mut next = 0;
            for i in 0..count {
                let root = roots + i * size_of::<FrameRoot>() as u32;
                let address = p.load(root);
                if (lower..source).contains(&address) {
                    source = address;
                    next = root;
                }
            }
            if next == 0 {
                return Ok(cursor);
            }
            let size = p.load(next + 4);
            if size == 0 || size > limit - source {
                return Err(Stop::corrupt());
            }
            if cursor != source {
                p.copy_within(source, cursor, size);
                p.store(next, cursor);
            }
            cursor += size;
            lower = source + size;
        }
    }

    pub fn frame_slide(&self, mark: u32, roots: u32, count: u32, first: u32) -> Result<(), Stop> {
        let p = &self.platform;
        let mut link = 0;
        let mut seg = self.stack_top().base - SEGMENT_HEADER_SIZE;
        if first != 0 {
            link = first - SEGMENT_HEADER_SIZE;
            seg = segment_previous(p, link);
        }
        while seg != 0 {
            let previous = segment_previous(p, seg);
            let mut top = StackTop::in_segment(seg, segment_size(p, seg));
            let last = (top.base..=top.limit).contains(&mark);
            let start = if last { mark } else { top.base };
            top.sp = self.slide_segment(roots, count, start, top.limit)?;
            if top.sp > start || last {
                if link == 0 {
                    self.set_stack_top(top);
                } else {
                    set_segment_previous(p, link, seg);
                }
                if last {
                    return Ok(());
                }
                link = seg;
            } else {
                self.pool.release(p, seg);
            }
            seg = previous;
        }
        Err(Stop::corrupt())
    }
}

#[cfg(target_arch = "wasm32")]
mod exports {
    use crate::wasm::{runtime, settle};

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_copy_lookup(address: u32, length: u32) -> u32 {
        runtime().copy_lookup(address, length)
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_copy_record(address: u32, length: u32, dest: u32, site: i32) {
        settle(runtime().copy_record(address, length, dest, site));
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_copy_end() {
        runtime().copy_end();
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_frame_peak(mark: u32, reset: u32) -> u32 {
        settle(runtime().frame_peak(mark, reset))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_frame_room(mark: u32) -> u32 {
        settle(runtime().frame_room(mark))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_frame_slide(mark: u32, roots: u32, count: u32, first: u32) {
        settle(runtime().frame_slide(mark, roots, count, first));
    }
}
