use core::cell::Cell;

use tero_abi::{ABI_VERSION, InitArgs, InternalError, RuntimeRule};

use crate::frames::Forwarding;
use crate::platform::Platform;
use crate::pool::Pool;
use crate::task;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Undecided { rule: RuntimeRule, site: i32 },
    Defect { rule: RuntimeRule, site: i32 },
    Internal(InternalError),
}

impl Stop {
    pub const fn out_of_memory(site: i32) -> Stop {
        Stop::Defect {
            rule: RuntimeRule::Memory,
            site,
        }
    }

    pub const fn corrupt() -> Stop {
        Stop::Internal(InternalError::Corrupt)
    }
}

pub struct Runtime<P: Platform> {
    pub(crate) machine_epoch: Cell<u32>,
    pub(crate) regions: crate::regions::Regions,
    pub(crate) ready: crate::scheduler::Ready,
    pub(crate) timers: crate::timers::Timers,
    pub(crate) ops: crate::ops::Operations,
    pub(crate) platform: P,
    pub(crate) pool: Pool,
    pub(crate) main_task: Cell<u32>,
    pub(crate) work: Cell<u32>,
    pub(crate) peak: Cell<(u32, u32)>,
    pub(crate) forwarding: Cell<Forwarding>,
    exit_code: Cell<i32>,
    initialised: Cell<bool>,
}

impl<P: Platform> Runtime<P> {
    pub const fn new(platform: P) -> Self {
        Runtime {
            machine_epoch: Cell::new(0),
            regions: crate::regions::Regions::new(),
            ready: crate::scheduler::Ready::new(),
            timers: crate::timers::Timers::new(),
            ops: crate::ops::Operations::new(),
            platform,
            pool: Pool::new(),
            main_task: Cell::new(0),
            work: Cell::new(0),
            peak: Cell::new((0, 0)),
            forwarding: Cell::new(Forwarding::EMPTY),
            exit_code: Cell::new(0),
            initialised: Cell::new(false),
        }
    }

    pub fn init_at(&self, address: u32) -> Result<u32, Stop> {
        let word = |index: u32| self.platform.load(address + index * 4);
        self.init(InitArgs {
            abi_version: word(0),
            static_base: word(1),
            static_end: word(2),
            table_base: word(3),
            table_size: word(4),
            main_task: word(5),
        })
    }

    pub fn init(&self, args: InitArgs) -> Result<u32, Stop> {
        if args.abi_version != ABI_VERSION {
            return Err(Stop::Internal(InternalError::AbiMismatch));
        }
        let table_end = args.table_base.checked_add(args.table_size);
        let main_in_table =
            args.main_task >= args.table_base && table_end.is_some_and(|end| args.main_task < end);
        if args.static_end < args.static_base || !main_in_table || !self.pool.reset(args.static_end)
        {
            return Err(Stop::corrupt());
        }
        self.ready.reset();
        self.timers.reset();
        self.machine_epoch.set(0);
        self.regions.reset();
        self.ops.reset();
        self.work.set(0);
        self.peak.set((0, 0));
        self.forwarding.set(Forwarding::EMPTY);
        self.main_task.set(args.main_task);
        self.exit_code.set(0);
        for word in 0..task::BLOCK_WORDS {
            self.platform.store(self.main_task_block() + word * 4, 0);
        }
        for word in 0..task::REGISTER_WORDS {
            self.platform.store(self.registers_address() + word * 4, 0);
        }
        self.initialised.set(true);
        Ok(self.registers_address())
    }

    pub fn exit_code(&self) -> i32 {
        self.exit_code.get()
    }

    pub fn set_exit_code(&self, code: i32) {
        self.exit_code.set(code);
    }

    pub(crate) fn require_initialised(&self) -> Result<(), Stop> {
        if self.initialised.get() {
            Ok(())
        } else {
            Err(Stop::corrupt())
        }
    }

    pub(crate) fn registers_address(&self) -> u32 {
        self.platform.registers_address()
    }

    pub(crate) fn main_task_block(&self) -> u32 {
        self.platform.main_task_block_address()
    }

    pub(crate) fn register(&self, offset: u32) -> u32 {
        self.platform.load(self.registers_address() + offset)
    }

    pub(crate) fn set_register(&self, offset: u32, value: u32) {
        self.platform
            .store(self.registers_address() + offset, value);
    }

    pub(crate) fn task_field(&self, offset: u32) -> u32 {
        self.platform.load(self.main_task_block() + offset)
    }

    pub(crate) fn set_task_field(&self, offset: u32, value: u32) {
        self.platform.store(self.main_task_block() + offset, value);
    }

    pub(crate) fn copy_registers(&self, from: u32, to: u32) {
        for word in 0..task::REGISTER_WORDS {
            self.platform
                .store(to + word * 4, self.platform.load(from + word * 4));
        }
    }
}
