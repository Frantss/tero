use core::mem::{offset_of, size_of};

use tero_abi::{Registers, TaskControlBlock};

pub mod state {
    pub const NEW: u32 = 0;
    pub const READY: u32 = 1;
    pub const RUNNING: u32 = 2;
    pub const WAITING: u32 = 3;
    pub const DONE: u32 = 4;
}

pub const STATE: u32 = offset_of!(TaskControlBlock, state) as u32;
pub const ID: u32 = offset_of!(TaskControlBlock, id) as u32;
pub const REGISTERS: u32 = offset_of!(TaskControlBlock, registers) as u32;
pub const FIRST_SEGMENT: u32 = offset_of!(TaskControlBlock, first_segment) as u32;
pub const WAITING_ON: u32 = offset_of!(TaskControlBlock, waiting_on) as u32;
pub const BLOCK_WORDS: u32 = (size_of::<TaskControlBlock>() / 4) as u32;
pub const REGISTER_WORDS: u32 = (size_of::<Registers>() / 4) as u32;
