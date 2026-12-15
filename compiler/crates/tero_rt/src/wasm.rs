use core::arch::wasm32;
use core::cell::UnsafeCell;
use core::ptr;

use tero_abi::{Registers, RunStatus, TaskControlBlock};

use crate::platform::Platform;
use crate::runtime::{Runtime, Stop};

mod imports {
    #[link(wasm_import_module = "tero_host")]
    unsafe extern "C" {
        pub fn op_cancel(ticket: u32);
        pub fn steady_now() -> i64;
        pub fn undecided(rule: i32, site: i32);
        pub fn defect(rule: i32, site: i32);
        pub fn internal_error(code: i32);
    }
}

struct Shared<T>(UnsafeCell<T>);

unsafe impl<T> Sync for Shared<T> {}

static REGISTERS: Shared<Registers> = Shared(UnsafeCell::new(unsafe { core::mem::zeroed() }));
static MAIN_TASK: Shared<TaskControlBlock> =
    Shared(UnsafeCell::new(unsafe { core::mem::zeroed() }));
static RUNTIME: Shared<Runtime<Linear>> = Shared(UnsafeCell::new(Runtime::new(Linear)));

pub(crate) struct Linear;

impl Platform for Linear {
    fn cancel_operation(&self, ticket: u32) {
        unsafe {
            imports::op_cancel(ticket);
        }
    }
    fn steady_now(&self) -> i64 {
        unsafe { imports::steady_now() }
    }
    fn memory_pages(&self) -> u32 {
        wasm32::memory_size(0) as u32
    }

    fn grow_memory(&self, pages: u32) -> bool {
        wasm32::memory_grow(0, pages as usize) != usize::MAX
    }

    fn load(&self, address: u32) -> u32 {
        unsafe { ptr::read_volatile(address as usize as *const u32) }
    }

    fn store(&self, address: u32, value: u32) {
        unsafe { ptr::write_volatile(address as usize as *mut u32, value) }
    }

    fn store_bytes(&self, address: u32, bytes: &[u8]) {
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), address as usize as *mut u8, bytes.len())
        }
    }

    fn bytes(&self, address: u32, length: u32) -> &[u8] {
        unsafe { core::slice::from_raw_parts(address as usize as *const u8, length as usize) }
    }

    fn copy_within(&self, from: u32, to: u32, length: u32) {
        unsafe {
            ptr::copy(
                from as usize as *const u8,
                to as usize as *mut u8,
                length as usize,
            )
        }
    }

    fn call_equal(&self, table_index: u32, left: u32, right: u32) -> bool {
        let equal = unsafe {
            core::mem::transmute::<usize, extern "C" fn(i32, i32) -> i32>(table_index as usize)
        };
        equal(left as i32, right as i32) != 0
    }

    fn call_hash(&self, table_index: u32, key: u32) -> u64 {
        let hash = unsafe {
            core::mem::transmute::<usize, extern "C" fn(i32) -> i64>(table_index as usize)
        };
        hash(key as i32) as u64
    }

    fn call_machine(&self, slot: u32, machine: u32, input: u32) -> u32 {
        let callback =
            unsafe { core::mem::transmute::<usize, extern "C" fn(u32, u32) -> u32>(slot as usize) };
        callback(machine, input)
    }
    fn call_task(&self, table_index: u32) -> i32 {
        let entry =
            unsafe { core::mem::transmute::<usize, extern "C" fn() -> i32>(table_index as usize) };
        entry()
    }

    fn registers_address(&self) -> u32 {
        REGISTERS.0.get() as usize as u32
    }

    fn main_task_block_address(&self) -> u32 {
        MAIN_TASK.0.get() as usize as u32
    }
}

pub(crate) fn runtime() -> &'static Runtime<Linear> {
    unsafe { &*RUNTIME.0.get() }
}

fn report(stop: Stop) {
    match stop {
        Stop::Undecided { rule, site } => unsafe { imports::undecided(rule as i32, site) },
        Stop::Defect { rule, site } => unsafe { imports::defect(rule as i32, site) },
        Stop::Internal(error) => unsafe { imports::internal_error(error as i32) },
    }
}

pub(crate) fn settle<T>(result: Result<T, Stop>) -> T {
    match result {
        Ok(value) => value,
        Err(stop) => {
            report(stop);
            wasm32::unreachable()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_init(args: i32) -> i32 {
    match runtime().init_at(args as u32) {
        Ok(registers) => registers as i32,
        Err(stop) => {
            report(stop);
            0
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_run(fuel: i32) -> i32 {
    let status: RunStatus = settle(runtime().run(fuel));
    status as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_peak_segment_bytes() -> u32 {
    runtime().pool.peak_bytes()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_exit_code() -> i32 {
    runtime().exit_code()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_set_exit(code: i32) {
    runtime().set_exit_code(code);
}

#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
pub extern "C" fn debug_timer_count() -> u32 {
    runtime().timers.len.get()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_next_deadline() -> i64 {
    runtime().next_deadline()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_op_begin(response: i32, site: i32) -> i32 {
    settle(runtime().op_begin(response as u32, site)) as i32
}
#[unsafe(no_mangle)]
pub extern "C" fn rt_op_buffer(ticket: i32, len: i32) -> i32 {
    settle(runtime().op_buffer(ticket as u32, len as u32)) as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_op_complete(ticket: i32, status: i32) {
    runtime().op_complete(ticket as u32, status);
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_stack_grow(size: i32, site: i32) -> i32 {
    settle(runtime().stack_grow(size as u32, site)) as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_stack_reset(mark: i32) {
    settle(runtime().stack_reset(mark as u32));
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_write_int(value: i64, site: i32) {
    settle(runtime().write_int(value, site));
}

#[cfg(not(test))]
#[panic_handler]
fn on_panic(_: &core::panic::PanicInfo) -> ! {
    wasm32::unreachable()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_time(operation: i32, a: i64, b: i64, c: u32, site: i32) -> u32 {
    let op = settle(
        tero_abi::TimeOp::ALL
            .get(operation as usize)
            .copied()
            .ok_or_else(Stop::corrupt),
    );
    settle(runtime().time_op(op, a, b, c, site))
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_time_field(kind: i32, value: u32, field: u32, site: i32) -> i64 {
    let op = settle(
        tero_abi::TimeField::ALL
            .get(field as usize)
            .copied()
            .ok_or_else(Stop::corrupt),
    );
    settle(runtime().time_field(kind, value, op, site))
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_wait(duration: u32, site: i32) -> i32 {
    i32::from(settle(runtime().wait_duration(duration, site)))
}
