use tero_abi::{InternalError, RunStatus, offset, status};

use crate::platform::Platform;
use crate::runtime::{Runtime, Stop};
use crate::stack::StackTop;
use crate::task;

impl<P: Platform> Runtime<P> {
    pub fn run(&self, fuel: i32) -> Result<RunStatus, Stop> {
        self.require_initialised()?;
        self.set_register(offset::REGISTERS_FUEL, fuel as u32);
        let mut resumed = false;
        loop {
            match self.task_field(task::STATE) {
                task::state::NEW => self.start_main_task()?,
                task::state::READY => {
                    if resumed && self.fuel() <= 0 {
                        return Ok(RunStatus::Yield);
                    }
                    resumed = true;
                    self.resume_main_task()?;
                }
                task::state::WAITING => return Ok(self.parked_status()),
                task::state::DONE => return Ok(RunStatus::Done),
                _ => return Err(Stop::corrupt()),
            }
        }
    }

    pub(crate) fn start_main_task(&self) -> Result<(), Stop> {
        let segment = self
            .pool
            .acquire(&self.platform, 1)
            .ok_or(Stop::out_of_memory(tero_abi::NO_SITE))?;
        let top = StackTop::in_segment(segment, tero_abi::SEGMENT_SIZE);
        self.set_task_field(task::ID, 0);
        self.set_task_field(task::FIRST_SEGMENT, segment);
        let saved = self.main_task_block() + task::REGISTERS;
        let platform = &self.platform;
        platform.store(saved + offset::REGISTERS_SP, top.sp);
        platform.store(saved + offset::REGISTERS_LIMIT, top.limit);
        platform.store(saved + offset::REGISTERS_BASE, top.base);
        platform.store(saved + offset::REGISTERS_TASK, self.main_task_block());
        self.set_task_field(task::STATE, task::state::READY);
        Ok(())
    }

    fn resume_main_task(&self) -> Result<(), Stop> {
        let fuel = self.fuel();
        let saved = self.main_task_block() + task::REGISTERS;
        self.copy_registers(saved, self.registers_address());
        self.set_register(offset::REGISTERS_FUEL, fuel.saturating_sub(1) as u32);
        self.set_task_field(task::STATE, task::state::RUNNING);
        let returned = self.platform.call_task(self.main_task.get());
        self.copy_registers(self.registers_address(), saved);
        match returned {
            status::READY => self.finish_main_task(),
            status::PENDING => {
                if self.task_field(task::STATE) == task::state::RUNNING {
                    self.set_task_field(task::STATE, task::state::WAITING);
                }
                Ok(())
            }
            _ => Err(Stop::Internal(InternalError::Corrupt)),
        }
    }

    fn finish_main_task(&self) -> Result<(), Stop> {
        let saved = self.main_task_block() + task::REGISTERS;
        let top = StackTop {
            sp: self.platform.load(saved + offset::REGISTERS_SP),
            limit: self.platform.load(saved + offset::REGISTERS_LIMIT),
            base: self.platform.load(saved + offset::REGISTERS_BASE),
        };
        self.release_stack(top)?;
        self.set_task_field(task::FIRST_SEGMENT, 0);
        self.set_task_field(task::STATE, task::state::DONE);
        Ok(())
    }

    fn parked_status(&self) -> RunStatus {
        if self.task_field(task::WAITING_ON) != 0 {
            RunStatus::Idle
        } else {
            RunStatus::Stalled
        }
    }

    fn fuel(&self) -> i32 {
        self.register(offset::REGISTERS_FUEL) as i32
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use tero_abi::{ABI_VERSION, InitArgs, NO_SITE, SEGMENT_HEADER_SIZE, SEGMENT_SIZE};

    use super::*;
    use crate::testing::{POOL_BASE, TABLE_BASE, TestPlatform, init_args, runtime};

    fn load_registers(platform: &TestPlatform) -> StackTop {
        StackTop {
            sp: platform.load(crate::testing::REGISTERS + offset::REGISTERS_SP),
            limit: platform.load(crate::testing::REGISTERS + offset::REGISTERS_LIMIT),
            base: platform.load(crate::testing::REGISTERS + offset::REGISTERS_BASE),
        }
    }

    #[test]
    fn init_hands_out_the_register_file() {
        let runtime = Runtime::new(TestPlatform::new(2, 16));
        assert_eq!(runtime.init(init_args()), Ok(crate::testing::REGISTERS));
    }

    #[test]
    fn init_rejects_another_abi_version() {
        let runtime = Runtime::new(TestPlatform::new(2, 16));
        let args = InitArgs {
            abi_version: ABI_VERSION + 1,
            ..init_args()
        };
        assert_eq!(
            runtime.init(args),
            Err(Stop::Internal(InternalError::AbiMismatch))
        );
    }

    #[test]
    fn init_rejects_a_main_task_outside_the_table() {
        let runtime = Runtime::new(TestPlatform::new(2, 16));
        for main_task in [0, TABLE_BASE - 1, TABLE_BASE + 1] {
            let args = InitArgs {
                main_task,
                ..init_args()
            };
            assert_eq!(runtime.init(args), Err(Stop::corrupt()));
        }
    }

    #[test]
    fn init_reads_the_arguments_from_memory() {
        let runtime = Runtime::new(TestPlatform::new(2, 16));
        let at = 0x400;
        let args = init_args();
        for (index, word) in [
            args.abi_version,
            args.static_base,
            args.static_end,
            args.table_base,
            args.table_size,
            args.main_task,
        ]
        .into_iter()
        .enumerate()
        {
            runtime.platform.store(at + index as u32 * 4, word);
        }
        assert_eq!(runtime.init_at(at), Ok(crate::testing::REGISTERS));
    }

    #[test]
    fn running_before_init_is_corrupt() {
        let runtime = Runtime::new(TestPlatform::new(2, 16));
        assert_eq!(runtime.run(10), Err(Stop::corrupt()));
    }

    #[test]
    fn the_exit_code_round_trips_and_starts_at_zero() {
        let runtime = runtime(2, 16);
        assert_eq!(runtime.exit_code(), 0);
        runtime.set_exit_code(42);
        assert_eq!(runtime.exit_code(), 42);
    }

    #[test]
    fn a_task_that_returns_ready_is_done_and_returns_its_stack_to_the_pool() {
        let runtime = runtime(2, 16);
        runtime.platform.run_program(|platform| {
            let registers = load_registers(platform);
            assert_eq!(registers.base, POOL_BASE + SEGMENT_HEADER_SIZE);
            assert_eq!(registers.limit, POOL_BASE + SEGMENT_SIZE);
            status::READY
        });
        assert_eq!(runtime.run(100), Ok(RunStatus::Done));
        assert_eq!(runtime.run(100), Ok(RunStatus::Done));
        assert_eq!(runtime.pool.acquire(&runtime.platform, 1), Some(POOL_BASE));
    }

    #[test]
    fn the_task_sees_its_control_block_in_the_register_file() {
        let runtime = runtime(2, 16);
        runtime.platform.run_program(|platform| {
            let task = platform.load(crate::testing::REGISTERS + offset::REGISTERS_TASK);
            assert_eq!(task, crate::testing::MAIN_TASK_BLOCK);
            assert_eq!(platform.load(task + task::STATE), task::state::RUNNING);
            status::READY
        });
        assert_eq!(runtime.run(100), Ok(RunStatus::Done));
    }

    #[test]
    fn every_stack_segment_the_task_linked_is_released_when_it_ends() {
        let runtime = Rc::new(runtime(2, 16));
        let program = Rc::clone(&runtime);
        runtime.platform.run_program(move |platform| {
            let registers = load_registers(platform);
            program
                .stack_grow(SEGMENT_SIZE - SEGMENT_HEADER_SIZE, NO_SITE)
                .expect("second");
            program
                .stack_grow(SEGMENT_SIZE - SEGMENT_HEADER_SIZE, NO_SITE)
                .expect("third");
            assert_ne!(load_registers(platform).base, registers.base);
            status::READY
        });
        assert_eq!(runtime.run(100), Ok(RunStatus::Done));
        let mut reused: Vec<u32> = (0..4)
            .map(|_| runtime.pool.acquire(&runtime.platform, 1).expect("segment") / SEGMENT_SIZE)
            .collect();
        reused.sort_unstable();
        assert_eq!(reused, [1, 2, 3, 4]);
    }

    #[test]
    fn a_task_that_waits_on_a_ticket_is_idle() {
        let runtime = runtime(2, 16);
        runtime.platform.run_program(|platform| {
            platform.store(crate::testing::MAIN_TASK_BLOCK + task::WAITING_ON, 5);
            status::PENDING
        });
        assert_eq!(runtime.run(100), Ok(RunStatus::Idle));
        assert_eq!(runtime.run(100), Ok(RunStatus::Idle));
    }

    #[test]
    fn a_task_that_waits_on_nothing_is_stalled() {
        let runtime = runtime(2, 16);
        runtime.platform.run_program(|_| status::PENDING);
        assert_eq!(runtime.run(100), Ok(RunStatus::Stalled));
    }

    #[test]
    fn a_task_that_stays_ready_is_resumed_until_the_fuel_is_spent() {
        let runtime = runtime(2, 16);
        let resumptions = Rc::new(Cell::new(0));
        let counter = Rc::clone(&resumptions);
        runtime.platform.run_program(move |platform| {
            counter.set(counter.get() + 1);
            platform.store(
                crate::testing::MAIN_TASK_BLOCK + task::STATE,
                task::state::READY,
            );
            status::PENDING
        });
        assert_eq!(runtime.run(3), Ok(RunStatus::Yield));
        assert_eq!(resumptions.get(), 3);
        assert_eq!(runtime.run(2), Ok(RunStatus::Yield));
        assert_eq!(resumptions.get(), 5);
    }

    #[test]
    fn every_call_makes_progress_even_with_no_fuel() {
        let runtime = runtime(2, 16);
        runtime.platform.run_program(|_| status::READY);
        assert_eq!(runtime.run(0), Ok(RunStatus::Done));
    }

    #[test]
    fn the_task_registers_survive_a_park_and_a_resume() {
        let runtime = runtime(2, 16);
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        runtime.platform.run_program(move |platform| {
            let registers = load_registers(platform);
            counter.set(counter.get() + 1);
            if counter.get() == 1 {
                platform.store(
                    crate::testing::REGISTERS + offset::REGISTERS_SP,
                    registers.sp + 64,
                );
                platform.store(
                    crate::testing::MAIN_TASK_BLOCK + task::STATE,
                    task::state::READY,
                );
                status::PENDING
            } else {
                assert_eq!(registers.sp, registers.base + 64);
                status::READY
            }
        });
        assert_eq!(runtime.run(1), Ok(RunStatus::Yield));
        assert_eq!(runtime.run(1), Ok(RunStatus::Done));
    }

    #[test]
    fn a_task_status_the_runtime_does_not_know_is_corrupt() {
        let runtime = runtime(2, 16);
        runtime.platform.run_program(|_| status::FAILED_BASE);
        assert_eq!(runtime.run(100), Err(Stop::corrupt()));
    }

    #[test]
    fn starting_without_memory_for_a_stack_is_the_memory_defect() {
        let runtime = runtime(1, 1);
        assert_eq!(runtime.run(100), Err(Stop::out_of_memory(NO_SITE)));
    }
}
