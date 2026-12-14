use crate::{Platform, Runtime, Stop, task};
use core::cell::Cell;
use core::mem::offset_of;
use tero_abi::{RunStatus, SEGMENT_HEADER_SIZE, SEGMENT_SIZE, TaskControlBlock};

const NEXT: u32 = offset_of!(TaskControlBlock, next) as u32;

pub(crate) struct Slots<const STRIDE: u32> {
    base: Cell<u32>,
    capacity: Cell<u32>,
}

impl<const STRIDE: u32> Slots<STRIDE> {
    pub const fn new() -> Self {
        Self {
            base: Cell::new(0),
            capacity: Cell::new(0),
        }
    }
    pub fn reset(&self) {
        self.base.set(0);
        self.capacity.set(0);
    }
    pub fn at(&self, index: u32) -> u32 {
        self.base.get() + index * STRIDE
    }
    pub fn reserve(&self, rt: &Runtime<impl Platform>, index: u32, site: i32) -> Result<(), Stop> {
        let old = self.capacity.get();
        if index < old {
            return Ok(());
        }
        let oom = || Stop::out_of_memory(site);
        let capacity = old
            .checked_mul(2)
            .ok_or_else(oom)?
            .max((SEGMENT_SIZE - SEGMENT_HEADER_SIZE) / STRIDE);
        let bytes = capacity
            .checked_mul(STRIDE)
            .and_then(|n| n.checked_add(SEGMENT_HEADER_SIZE))
            .ok_or_else(oom)?;
        let segment = rt
            .pool
            .acquire(&rt.platform, bytes.div_ceil(SEGMENT_SIZE))
            .ok_or_else(oom)?;
        let base = segment + SEGMENT_HEADER_SIZE;
        if old != 0 {
            rt.platform.copy_within(self.base.get(), base, old * STRIDE);
            rt.pool
                .release(&rt.platform, self.base.get() - SEGMENT_HEADER_SIZE);
        }
        self.base.set(base);
        self.capacity.set(capacity);
        Ok(())
    }
}

pub(crate) struct Ready {
    first: Cell<u32>,
    last: Cell<u32>,
    #[cfg(test)]
    pub links: Cell<u64>,
}
impl Ready {
    pub const fn new() -> Self {
        Self {
            first: Cell::new(0),
            last: Cell::new(0),
            #[cfg(test)]
            links: Cell::new(0),
        }
    }
    pub fn reset(&self) {
        self.first.set(0);
        self.last.set(0);
    }
}

impl<P: Platform> Runtime<P> {
    pub(crate) fn enqueue(&self, task: u32) {
        self.platform.store(task + task::STATE, task::state::READY);
        self.platform.store(task + NEXT, 0);
        #[cfg(test)]
        self.ready.links.set(self.ready.links.get() + 1);
        let tail = self.ready.last.replace(task);
        if tail == 0 {
            self.ready.first.set(task);
        } else {
            self.platform.store(tail + NEXT, task);
        }
    }

    pub(crate) fn dequeue(&self) -> Option<u32> {
        let task = self.ready.first.get();
        if task == 0 {
            return None;
        }
        #[cfg(test)]
        self.ready.links.set(self.ready.links.get() + 1);
        let next = self.platform.load(task + NEXT);
        self.ready.first.set(next);
        if next == 0 {
            self.ready.last.set(0);
        }
        Some(task)
    }

    pub fn run(&self, fuel: i32) -> Result<RunStatus, Stop> {
        self.require_initialised()?;
        self.set_register(tero_abi::offset::REGISTERS_FUEL, fuel as u32);
        if self.task_field(task::STATE) == task::state::NEW {
            self.start_main_task()?;
        }
        let mut resumed = false;
        loop {
            if self.task_field(task::STATE) == task::state::DONE {
                return Ok(RunStatus::Done);
            }
            if self.timers.len.get() != 0 {
                self.fire_due(self.platform.steady_now());
            }
            if self.ready.first.get() == 0 {
                if self.task_field(task::STATE) != task::state::WAITING {
                    return Err(Stop::corrupt());
                }
                return Ok(
                    if self.timers.len.get() != 0
                        || self.ops.pending.get() != 0
                        || self.task_field(task::WAITING_ON) != 0
                    {
                        RunStatus::Idle
                    } else {
                        RunStatus::Stalled
                    },
                );
            }
            if resumed && self.fuel() <= 0 {
                return Ok(RunStatus::Yield);
            }
            let next = self.dequeue().ok_or_else(Stop::corrupt)?;
            if next != self.main_task_block() {
                return Err(Stop::corrupt());
            }
            self.resume_main_task()?;
            resumed = true;
        }
    }
}
