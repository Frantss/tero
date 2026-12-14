use std::boxed::Box;
use std::cell::RefCell;
use std::vec::Vec;

use tero_abi::{ABI_VERSION, InitArgs, SEGMENT_SIZE};

use crate::platform::Platform;
use crate::runtime::Runtime;

pub const REGISTERS: u32 = 0x100;
pub const MAIN_TASK_BLOCK: u32 = 0x200;
pub const STATIC_END: u32 = 0x1000;
pub const POOL_BASE: u32 = SEGMENT_SIZE;
pub const TABLE_BASE: u32 = 4096;
pub const PAGE: usize = SEGMENT_SIZE as usize;

type Program = Box<dyn FnMut(&TestPlatform) -> i32>;

pub struct TestPlatform {
    memory: RefCell<Vec<u8>>,
    maximum_pages: u32,
    program: RefCell<Program>,
}

impl TestPlatform {
    pub fn new(initial_pages: u32, maximum_pages: u32) -> Self {
        TestPlatform {
            memory: RefCell::new(std::vec![0; initial_pages as usize * PAGE]),
            maximum_pages,
            program: RefCell::new(Box::new(|_| 0)),
        }
    }

    pub fn run_program(&self, program: impl FnMut(&TestPlatform) -> i32 + 'static) {
        *self.program.borrow_mut() = Box::new(program);
    }

    pub fn bytes(&self, address: u32, length: usize) -> Vec<u8> {
        self.memory.borrow()[address as usize..address as usize + length].to_vec()
    }

    pub fn pages(&self) -> u32 {
        (self.memory.borrow().len() / PAGE) as u32
    }
}

impl Platform for TestPlatform {
    fn memory_pages(&self) -> u32 {
        self.pages()
    }

    fn grow_memory(&self, pages: u32) -> bool {
        let wanted = self.pages() + pages;
        if wanted > self.maximum_pages {
            return false;
        }
        self.memory.borrow_mut().resize(wanted as usize * PAGE, 0);
        true
    }

    fn load(&self, address: u32) -> u32 {
        let memory = self.memory.borrow();
        let at = address as usize;
        u32::from_le_bytes(memory[at..at + 4].try_into().expect("four bytes"))
    }

    fn store(&self, address: u32, value: u32) {
        let at = address as usize;
        self.memory.borrow_mut()[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn store_bytes(&self, address: u32, bytes: &[u8]) {
        let at = address as usize;
        self.memory.borrow_mut()[at..at + bytes.len()].copy_from_slice(bytes);
    }

    fn call_task(&self, table_index: u32) -> i32 {
        assert_eq!(table_index, TABLE_BASE);
        (self.program.borrow_mut())(self)
    }

    fn registers_address(&self) -> u32 {
        REGISTERS
    }

    fn main_task_block_address(&self) -> u32 {
        MAIN_TASK_BLOCK
    }
}

pub fn init_args() -> InitArgs {
    InitArgs {
        abi_version: ABI_VERSION,
        static_base: 1024,
        static_end: STATIC_END,
        table_base: TABLE_BASE,
        table_size: 1,
        main_task: TABLE_BASE,
    }
}

pub fn runtime(initial_pages: u32, maximum_pages: u32) -> Runtime<TestPlatform> {
    let runtime = Runtime::new(TestPlatform::new(initial_pages, maximum_pages));
    runtime.init(init_args()).expect("initialised");
    runtime
}
