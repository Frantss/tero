#![cfg_attr(target_arch = "wasm32", no_std)]

pub mod decimal;
pub mod float;
mod frames;
pub mod int;
mod int_text;
mod machines;
pub use machines::MachineRequest;
mod map;
mod mappers;
mod ops;
mod platform;
mod pool;
mod regions;
mod run;
mod runtime;
mod scheduler;
mod stack;
mod storage;
mod string;
mod task;
mod tasks;
pub use tasks::TaskGroup;
mod time;
mod time_parse;
mod timers;
mod walk;

#[cfg(test)]
mod testing;
#[cfg(target_arch = "wasm32")]
mod wasm;
#[cfg(target_arch = "wasm32")]
mod wasm_collections;
#[cfg(target_arch = "wasm32")]
mod wasm_numbers;

pub use int_text::{IntText, MAX_INT_TEXT_LEN};
pub use map::Callbacks;
pub use platform::Platform;
pub use pool::Pool;
pub use runtime::{Runtime, Stop};
pub use task::state as task_state;
