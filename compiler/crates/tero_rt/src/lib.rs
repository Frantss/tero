#![cfg_attr(target_arch = "wasm32", no_std)]

mod host;
mod int_text;
mod state;

use tero_abi::{ABI_VERSION, InitArgs, InternalError, RunStatus};

pub use int_text::{IntText, MAX_INT_TEXT_LEN};
pub use state::{exit_code, registers_address, set_exit_code};

pub fn init(args: InitArgs) -> Option<u32> {
    if args.abi_version != ABI_VERSION {
        host::internal_error(InternalError::AbiMismatch);
        return None;
    }
    state::set_init_args(args);
    Some(registers_address())
}

fn not_implemented() {
    host::internal_error(InternalError::NotImplemented);
}

#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn rt_init(args: i32) -> i32 {
    let args = unsafe { (args as usize as *const InitArgs).read() };
    init(args).map_or(0, |address| address as i32)
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_run(fuel: i32) -> i32 {
    let _ = fuel;
    not_implemented();
    RunStatus::Stalled as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_exit_code() -> i32 {
    exit_code()
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_set_exit(code: i32) {
    set_exit_code(code);
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_next_deadline() -> i64 {
    -1
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_op_buffer(ticket: i32, len: i32) -> i32 {
    let _ = (ticket, len);
    not_implemented();
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_op_complete(ticket: i32, status: i32) {
    let _ = (ticket, status);
    not_implemented();
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_stack_grow(size: i32, site: i32) -> i32 {
    let _ = (size, site);
    not_implemented();
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_stack_reset(mark: i32) {
    let _ = mark;
    not_implemented();
}

#[unsafe(no_mangle)]
pub extern "C" fn rt_write_int(value: i64, site: i32) {
    let _ = (value, site);
    not_implemented();
}

#[cfg(all(target_arch = "wasm32", not(test)))]
#[panic_handler]
fn on_panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_rejects_another_abi_version() {
        let args = InitArgs {
            abi_version: ABI_VERSION + 1,
            ..InitArgs::default()
        };
        assert_eq!(init(args), None);
    }

    #[test]
    fn init_hands_out_the_register_file() {
        let args = InitArgs {
            abi_version: ABI_VERSION,
            ..InitArgs::default()
        };
        assert_eq!(init(args), Some(registers_address()));
    }

    #[test]
    fn exit_code_round_trips() {
        rt_set_exit(42);
        assert_eq!(rt_exit_code(), 42);
    }
}
