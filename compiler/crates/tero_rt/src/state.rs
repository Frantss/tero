use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicI32, Ordering};

use tero_abi::{InitArgs, Registers};

struct Shared<T>(UnsafeCell<T>);

unsafe impl<T> Sync for Shared<T> {}

static REGISTERS: Shared<Registers> = Shared(UnsafeCell::new(Registers {
    sp: 0,
    limit: 0,
    base: 0,
    task: 0,
    failure: 0,
    mappers: 0,
    fuel: 0,
}));

static INIT_ARGS: Shared<InitArgs> = Shared(UnsafeCell::new(InitArgs {
    abi_version: 0,
    static_base: 0,
    static_end: 0,
    table_base: 0,
    table_size: 0,
    main_task: 0,
}));

static EXIT_CODE: AtomicI32 = AtomicI32::new(0);

pub fn registers_address() -> u32 {
    REGISTERS.0.get() as usize as u32
}

pub fn set_init_args(args: InitArgs) {
    unsafe { INIT_ARGS.0.get().write(args) }
}

pub fn exit_code() -> i32 {
    EXIT_CODE.load(Ordering::Relaxed)
}

pub fn set_exit_code(code: i32) {
    EXIT_CODE.store(code, Ordering::Relaxed);
}
