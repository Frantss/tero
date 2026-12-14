use crate::stack::StackTop;
use crate::{Platform, Runtime, Stop};
use core::mem::offset_of;
use tero_abi::{MapperFrame, SEGMENT_HEADER_SIZE, SEGMENT_SIZE, TaskControlBlock, offset};

const SP: u32 = offset_of!(TaskControlBlock, mapper_sp) as u32;
const LIMIT: u32 = offset_of!(TaskControlBlock, mapper_limit) as u32;
const BASE: u32 = offset_of!(TaskControlBlock, mapper_base) as u32;
const SAVED_TOP: u32 = 8;

impl<P: Platform> Runtime<P> {
    fn mapper_top(&self) -> StackTop {
        let task = self.register(offset::REGISTERS_TASK);
        StackTop {
            sp: self.platform.load(task + SP),
            limit: self.platform.load(task + LIMIT),
            base: self.platform.load(task + BASE),
        }
    }

    fn set_mapper_top(&self, top: StackTop) {
        let task = self.register(offset::REGISTERS_TASK);
        self.platform.store(task + SP, top.sp);
        self.platform.store(task + LIMIT, top.limit);
        self.platform.store(task + BASE, top.base);
    }

    pub fn swap_stacks(&self) {
        let data = self.stack_top();
        self.set_stack_top(self.mapper_top());
        self.set_mapper_top(data);
    }

    pub fn mapper_frame(&self, size: u32, site: i32) -> Result<u32, Stop> {
        let bytes = size
            .checked_add(SAVED_TOP)
            .ok_or(Stop::out_of_memory(site))?;
        let previous = self.mapper_top();
        if previous.base == 0 {
            let pages = (u64::from(bytes) + u64::from(SEGMENT_HEADER_SIZE))
                .div_ceil(u64::from(SEGMENT_SIZE)) as u32;
            let seg = self
                .pool
                .acquire(&self.platform, pages)
                .ok_or(Stop::out_of_memory(site))?;
            self.set_mapper_top(StackTop::in_segment(seg, pages * SEGMENT_SIZE));
        }
        self.swap_stacks();
        let block = self.allocate_block(bytes, site);
        self.swap_stacks();
        let block = block?;
        self.platform.store(block, previous.sp);
        let frame = block + SAVED_TOP;
        self.platform
            .store(frame + offset_of!(MapperFrame, size) as u32, size);
        Ok(frame)
    }

    pub fn mapper_release(&self, head: u32) -> Result<(), Stop> {
        let mut frame = self.register(offset::REGISTERS_MAPPERS);
        if frame == head {
            return Ok(());
        }
        if head == 0 {
            self.release_stack(self.mapper_top())?;
            self.set_mapper_top(StackTop {
                sp: 0,
                limit: 0,
                base: 0,
            });
        } else {
            loop {
                if frame == 0 {
                    return Err(Stop::corrupt());
                }
                let previous = self
                    .platform
                    .load(frame + offset_of!(MapperFrame, previous) as u32);
                if previous == head {
                    break;
                }
                frame = previous;
            }
            let mark = self.platform.load(frame - SAVED_TOP);
            self.swap_stacks();
            let released = self.stack_reset(mark);
            self.swap_stacks();
            released?;
        }
        self.set_register(offset::REGISTERS_MAPPERS, head);
        Ok(())
    }
}

#[cfg(target_arch = "wasm32")]
mod exports {
    use crate::wasm::{runtime, settle};

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_mapper_frame(size: u32, site: i32) -> u32 {
        settle(runtime().mapper_frame(size, site))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_mapper_enter() {
        runtime().swap_stacks()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_mapper_leave() {
        runtime().swap_stacks()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_mapper_release(head: u32) {
        settle(runtime().mapper_release(head))
    }
}
