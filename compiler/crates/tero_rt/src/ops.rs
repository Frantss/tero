use crate::scheduler::Slots;
use crate::{Platform, Runtime, Stop, task};
use core::cell::Cell;
use tero_abi::{NO_SITE, offset};

pub(crate) struct Operations {
    slots: Slots<16>,
    used: Cell<u32>,
    free: Cell<u32>,
    pub pending: Cell<u32>,
    #[cfg(test)]
    lookups: Cell<u64>,
}
const MASK: u32 = (1 << 24) - 1;
const TASK: u32 = 4;
const RESPONSE: u32 = 8;
const BUFFERED: u32 = 12;

impl Operations {
    pub const fn new() -> Self {
        Self {
            slots: Slots::new(),
            used: Cell::new(0),
            free: Cell::new(0),
            pending: Cell::new(0),
            #[cfg(test)]
            lookups: Cell::new(0),
        }
    }
    pub fn reset(&self) {
        self.slots.reset();
        self.used.set(0);
        self.free.set(0);
        self.pending.set(0);
    }
}

impl<P: Platform> Runtime<P> {
    pub fn op_begin(&self, response: u32, site: i32) -> Result<u32, Stop> {
        let current = self.register(offset::REGISTERS_TASK);
        let top = self.stack_top();
        if current == 0
            || self.platform.load(current + task::WAITING_ON) != 0
            || response < top.base
            || response & 3 != 0
            || response.checked_add(12).is_none_or(|end| end > top.sp)
        {
            return Err(Stop::corrupt());
        }
        let op = &self.ops;
        let mut ticket = op.free.get();
        if ticket == 0 {
            let index = op.used.get();
            if index == MASK {
                return Err(Stop::out_of_memory(site));
            }
            op.slots.reserve(self, index, site)?;
            ticket = index + 1;
            op.used.set(ticket);
        } else {
            let slot = op.slots.at((ticket & MASK) - 1);
            op.free.set(self.platform.load(slot));
        }
        let slot = op.slots.at((ticket & MASK) - 1);
        self.platform.store(slot, ticket);
        self.platform.store(slot + TASK, current);
        self.platform.store(slot + RESPONSE, response);
        self.platform.store(slot + BUFFERED, 0);
        self.platform.store(current + task::WAITING_ON, ticket);
        op.pending.set(op.pending.get() + 1);
        Ok(ticket)
    }

    fn operation(&self, ticket: u32) -> Option<(u32, u32)> {
        #[cfg(test)]
        self.ops.lookups.set(self.ops.lookups.get() + 1);
        let index = (ticket & MASK).checked_sub(1)?;
        if index >= self.ops.used.get() {
            return None;
        }
        let slot = self.ops.slots.at(index);
        let owner = self.platform.load(slot + TASK);
        (owner != 0
            && self.platform.load(slot) == ticket
            && self.platform.load(owner + task::STATE) == task::state::WAITING)
            .then_some((slot, owner))
    }

    pub fn op_buffer(&self, ticket: u32, length: u32) -> Result<u32, Stop> {
        let Some((slot, owner)) = self.operation(ticket) else {
            return Ok(0);
        };
        if self.platform.load(slot + BUFFERED) != 0 {
            return Err(Stop::corrupt());
        }
        let saved = owner + task::REGISTERS;
        let old = self.stack_top();
        self.set_stack_top(crate::stack::StackTop {
            sp: self.platform.load(saved + offset::REGISTERS_SP),
            base: self.platform.load(saved + offset::REGISTERS_BASE),
            limit: self.platform.load(saved + offset::REGISTERS_LIMIT),
        });
        let result = self.allocate_block(length.max(1), NO_SITE);
        let top = self.stack_top();
        self.set_stack_top(old);
        let address = result?;
        self.platform.store(saved + offset::REGISTERS_SP, top.sp);
        self.platform
            .store(saved + offset::REGISTERS_BASE, top.base);
        self.platform
            .store(saved + offset::REGISTERS_LIMIT, top.limit);
        let response = self.platform.load(slot + RESPONSE);
        self.platform.store(response, address);
        self.platform.store(response + 4, length);
        self.platform.store(slot + BUFFERED, 1);
        Ok(address)
    }

    pub(crate) fn cancel_operation(&self, ticket: u32) {
        let Some((slot, owner)) = self.operation(ticket) else {
            return;
        };
        self.platform.cancel_operation(ticket);
        self.retire(slot, owner, ticket);
    }

    pub fn op_complete(&self, ticket: u32, status: i32) {
        let Some((slot, owner)) = self.operation(ticket) else {
            return;
        };
        let response = self.platform.load(slot + RESPONSE);
        if self.platform.load(slot + BUFFERED) == 0 {
            self.platform.store_wide(response, 0);
        }
        self.platform.store(response + 8, status as u32);
        self.retire(slot, owner, ticket);
        self.enqueue(owner);
    }
    fn retire(&self, slot: u32, owner: u32, ticket: u32) {
        self.platform.store(owner + task::WAITING_ON, 0);
        self.platform.store(slot + TASK, 0);
        self.platform.store(slot, self.ops.free.get());
        if let Some(next) = ticket.checked_add(1 << 24) {
            self.ops.free.set(next);
        }
        self.ops.pending.set(self.ops.pending.get() - 1);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::runtime;

    #[test]
    fn pending_operations_use_one_lookup_per_reply() {
        for n in [1000u32, 100_000] {
            use tero_abi::{SEGMENT_HEADER_SIZE, SEGMENT_SIZE, TaskControlBlock};
            let rt = runtime(2, 512);
            let stride = size_of::<TaskControlBlock>() as u32 + 16;
            let base = rt
                .pool
                .acquire(
                    &rt.platform,
                    (stride * n + SEGMENT_HEADER_SIZE).div_ceil(SEGMENT_SIZE),
                )
                .unwrap()
                + SEGMENT_HEADER_SIZE;
            for i in 0..n {
                let owner = base + i * stride;
                rt.set_register(offset::REGISTERS_TASK, owner);
                rt.set_register(offset::REGISTERS_SP, owner + stride);
                assert_eq!(rt.op_begin(owner + stride - 16, 0), Ok(i + 1));
                rt.platform.store(owner + task::STATE, task::state::WAITING);
            }
            assert_eq!(rt.ops.pending.get(), n);
            for i in (0..n).rev() {
                rt.op_complete(i + 1, 0);
            }
            for i in (0..n).rev() {
                assert_eq!(rt.dequeue(), Some(base + i * stride));
            }
            assert_eq!(rt.ops.lookups.get(), u64::from(n));
            assert_eq!(rt.ops.pending.get(), 0);
        }
    }

    #[test]
    fn replies_grow_the_parked_stack_and_late_completions_do_not_wake_reused_slots() {
        let rt = runtime(2, 16);
        rt.start_main_task().unwrap();
        let task = rt.dequeue().unwrap();
        let saved = task + task::REGISTERS;
        for i in 0..2 {
            rt.copy_registers(saved, rt.registers_address());
            let response = rt.allocate_block(16, 0).unwrap();
            let ticket = rt.op_begin(response, 0).unwrap();
            rt.copy_registers(rt.registers_address(), saved);
            rt.set_task_field(task::STATE, task::state::WAITING);
            if i != 0 {
                rt.op_complete(1, 9);
                assert_eq!(rt.dequeue(), None);
                assert_eq!(rt.op_buffer(1, 100), Ok(0));
            }
            let buf = rt.op_buffer(ticket, 70_000).unwrap();
            assert_ne!(buf, 0);
            rt.platform.store(buf, 123);
            rt.op_complete(ticket, 42);
            assert_eq!(rt.dequeue(), Some(task));
            assert_eq!(rt.platform.load(rt.platform.load(response)), 123);
            assert_eq!(rt.platform.load(response + 4), 70_000);
            assert_eq!(rt.platform.load(response + 8), 42);
            assert_eq!(rt.ops.pending.get(), 0);
        }
    }
}
