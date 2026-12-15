use crate::{Platform, Runtime, Stop, pool, task};
use core::mem::{offset_of, size_of};
use tero_abi::{RuntimeRule, SEGMENT_HEADER_SIZE, TaskControlBlock, View, offset, status};

const PARENT: u32 = offset_of!(TaskControlBlock, parent) as u32;
const RESULT: u32 = offset_of!(TaskControlBlock, result_slot) as u32;
const CALLBACK: u32 = offset_of!(TaskControlBlock, callback) as u32;
pub(crate) const ARGUMENT: u32 = offset_of!(TaskControlBlock, argument) as u32;
const DESTINATION: u32 = offset_of!(TaskControlBlock, destination) as u32;
pub(crate) const ENTRY: u32 = offset_of!(TaskControlBlock, entry) as u32;
pub(crate) const RESUME: u32 = offset_of!(TaskControlBlock, resume_code) as u32;
pub(crate) const TIMER: u32 = offset_of!(TaskControlBlock, timer) as u32;
const GROUP: u32 = offset_of!(TaskControlBlock, group) as u32;
const WITHIN: u32 = offset_of!(TaskControlBlock, within) as u32;
const CANCEL: u32 = offset_of!(TaskControlBlock, cancel_until) as u32;
pub(crate) const TOP: u32 = offset_of!(TaskControlBlock, innermost) as u32;

pub(crate) const CHILD_RESULT: u32 = (size_of::<TaskControlBlock>() as u32).next_multiple_of(8);
pub(crate) const SEGMENT: u32 = CHILD_RESULT + 16;
pub(crate) const CHILD_SIZE: u32 = SEGMENT + 1024;

const ITEMS: u32 = 0;
const LENGTH: u32 = 4;
const NEXT: u32 = 8;
const ACTIVE: u32 = 12;
const WORKERS: u32 = 16;
const CAPACITY: u32 = 20;
const OUTPUT: u32 = 24;
const INPUT_STRIDE: u32 = 28;
const OUTPUT_STRIDE: u32 = 32;
const RUN: u32 = 36;
const COPY: u32 = 40;
const FIRST: u32 = 44;
const SITE: u32 = 48;
const WON: u32 = 52;
const CANCELLED: u32 = 56;
const ERROR_WRAPPER: u32 = 60;
const ERROR_ITEMS: u32 = 64;
const GROUP_SIZE: u32 = 72;

pub struct TaskGroup {
    pub items: View,
    pub limit: i64,
    pub callback: u32,
    pub entry: u32,
    pub copy: u32,
    pub input_stride: u32,
    pub output_stride: u32,
    pub first: bool,
    pub result: u32,
    pub site: i32,
}

impl<P: Platform> Runtime<P> {
    pub fn task_group(&self, args: TaskGroup) -> Result<i32, Stop> {
        let TaskGroup {
            items,
            limit,
            callback,
            entry,
            copy,
            input_stride,
            output_stride,
            first,
            result,
            site,
        } = args;
        if limit < 1 {
            return Err(Stop::Defect {
                rule: RuntimeRule::TaskLimit,
                site,
            });
        }
        let p = &self.platform;
        let parent = self.register(offset::REGISTERS_TASK);
        if first && items.len == 0 {
            self.no_runs_failed(result, output_stride, site)?;
            return Ok(status::READY);
        }
        let output = if first {
            result
        } else {
            let view = self.storage_allocate(output_stride, items.len, site)?;
            p.store_wide(result, view.pack() as u64);
            view.address
        };
        if items.len == 0 {
            return Ok(status::READY);
        }
        let capacity = limit.min(i64::from(items.len)) as u32;
        let bytes = capacity
            .checked_mul(CHILD_SIZE)
            .ok_or(Stop::out_of_memory(site))?;
        let group = self.allocate_block(GROUP_SIZE, site)?;
        let workers = self.allocate_block(bytes, site)?;
        for (field, value) in [
            (ITEMS, items.address),
            (LENGTH, items.len),
            (NEXT, capacity),
            (ACTIVE, capacity),
            (WORKERS, workers),
            (CAPACITY, capacity),
            (OUTPUT, output),
            (INPUT_STRIDE, input_stride),
            (OUTPUT_STRIDE, output_stride),
            (RUN, callback),
            (COPY, copy),
            (FIRST, first as u32),
            (SITE, site as u32),
            (WON, 0),
            (CANCELLED, 0),
            (ERROR_WRAPPER, 0),
            (ERROR_ITEMS, 0),
        ] {
            p.store(group + field, value);
        }
        p.store(parent + GROUP, group);
        for index in 0..capacity {
            self.spawn(parent, group, workers + index * CHILD_SIZE, index, entry);
        }
        Ok(status::PENDING)
    }

    /// `Tasks.first` of no items: zero runs all failed, so the result is `Result.Err` with an
    /// empty array and nothing is started ([tasks.first.empty]).
    fn no_runs_failed(&self, result: u32, stride: u32, site: i32) -> Result<(), Stop> {
        let p = &self.platform;
        let errors = self.storage_allocate(stride, 0, site)?;
        let wrapper = self.allocate_block(16, site)?;
        p.store(wrapper, 1);
        p.store_wide(wrapper + 8, errors.pack() as u64);
        p.store(result, wrapper);
        Ok(())
    }

    pub(crate) fn prepare_child(&self, parent: u32, child: u32, entry: u32) {
        let p = &self.platform;
        for word in 0..task::BLOCK_WORDS {
            p.store(child + word * 4, 0);
        }
        let segment = child + SEGMENT;
        pool::write_header(p, segment, 0, CHILD_SIZE - SEGMENT);
        let saved = child + task::REGISTERS;
        p.store(saved + offset::REGISTERS_TASK, child);
        p.store(saved + offset::REGISTERS_SP, segment + SEGMENT_HEADER_SIZE);
        p.store(
            saved + offset::REGISTERS_BASE,
            segment + SEGMENT_HEADER_SIZE,
        );
        p.store(saved + offset::REGISTERS_LIMIT, child + CHILD_SIZE);
        p.store(child + task::FIRST_SEGMENT, segment);
        p.store(child + PARENT, parent);
        p.store(child + ENTRY, entry);
        p.store(child + RESULT, child + CHILD_RESULT);
    }
    pub(crate) fn release_child(&self, child: u32) {
        let p = &self.platform;
        let mut segment =
            p.load(child + task::REGISTERS + offset::REGISTERS_BASE) - SEGMENT_HEADER_SIZE;
        while segment != child + SEGMENT {
            let prev = pool::segment_previous(p, segment);
            self.pool.release(p, segment);
            segment = prev;
        }
    }

    fn spawn(&self, parent: u32, group: u32, child: u32, index: u32, entry: u32) {
        self.prepare_child(parent, child, entry);
        let p = &self.platform;
        p.store(child + task::ID, index + 1);
        p.store(child + CALLBACK, p.load(group + RUN));
        p.store(
            child + ARGUMENT,
            p.load(group + ITEMS) + index * p.load(group + INPUT_STRIDE),
        );
        p.store(
            child + DESTINATION,
            p.load(group + OUTPUT)
                + if p.load(group + FIRST) == 0 {
                    index * p.load(group + OUTPUT_STRIDE)
                } else {
                    0
                },
        );
        self.enqueue(child);
    }

    /// The array of errors of `Tasks.first`, one slot for each item, allocated when the first
    /// run fails. A run that fails writes its error into the slot of its own item, so the
    /// errors are in item order whatever order the runs end in ([tasks.first.error_order]).
    fn error_items(&self, group: u32, length: u32, site: i32) -> Result<u32, Stop> {
        let p = &self.platform;
        if p.load(group + ERROR_WRAPPER) != 0 {
            return Ok(p.load(group + ERROR_ITEMS));
        }
        let errors = self.storage_allocate(p.load(group + OUTPUT_STRIDE), length, site)?;
        let wrapper = self.allocate_block(16, site)?;
        p.store(wrapper, 1);
        p.store_wide(wrapper + 8, errors.pack() as u64);
        p.store(p.load(group + OUTPUT), wrapper);
        p.store(group + ERROR_WRAPPER, wrapper);
        p.store(group + ERROR_ITEMS, errors.address);
        Ok(errors.address)
    }

    pub(crate) fn finish_child(&self, child: u32, code: i32) -> Result<(), Stop> {
        let p = &self.platform;
        let parent = p.load(child + PARENT);
        p.store(child + task::STATE, task::state::DONE);
        if parent == 0 {
            return self.finish_job(child, code);
        }
        if p.load(child + task::ID) == 0 {
            self.finish_watch(child, parent);
            return Ok(());
        }
        let group = p.load(parent + GROUP);
        let first = p.load(group + FIRST) != 0;
        let length = p.load(group + LENGTH);
        let site = p.load(group + SITE) as i32;
        let mut stopped = p.load(group + CANCELLED) != 0 || p.load(group + WON) != 0;
        let value = child + CHILD_RESULT;
        if !stopped && code == status::READY {
            let won = first && p.load(p.load(value)) == 0;
            let failed = first && !won;
            if !first || won || failed {
                let saved = parent + task::REGISTERS;
                let fuel = self.fuel();
                self.copy_registers(saved, self.registers_address());
                self.set_register(offset::REGISTERS_TASK, child);
                if failed {
                    let items = self.error_items(group, length, site)?;
                    let index = p.load(child + task::ID) - 1;
                    p.store(
                        child + DESTINATION,
                        items + index * p.load(group + OUTPUT_STRIDE),
                    );
                }
                let status = self.platform.call_task(p.load(group + COPY));
                if status != status::READY {
                    return Err(Stop::corrupt());
                }
                self.set_register(offset::REGISTERS_TASK, parent);
                self.set_register(offset::REGISTERS_FUEL, fuel as u32);
                self.copy_registers(self.registers_address(), saved);
            }
            if won {
                p.store(group + WON, 1);
                self.cancel_children(group);
                stopped = true;
            }
        }
        self.release_child(child);
        let next = p.load(group + NEXT);
        if !stopped && next < length {
            p.store(group + NEXT, next + 1);
            self.spawn(parent, group, child, next, p.load(child + ENTRY));
            return Ok(());
        }
        let active = p.load(group + ACTIVE) - 1;
        p.store(group + ACTIVE, active);
        if active == 0 {
            p.store(parent + GROUP, 0);
            self.enqueue(parent);
        }
        Ok(())
    }
}
const OUTER: u32 = 16;
const LIMIT: u32 = 20;
const SHIELD: u32 = tero_abi::FRAME_SLOTS_OFFSET + 8;
const ALARM: u32 = 32;
const ORIGIN: u32 = 28;
const WATCH: u32 = 36;
const JOIN: u32 = 40;
const DEPTH: u32 = 44;
const TIMEOUT_SIZE: u32 = 48;

impl<P: Platform> Runtime<P> {
    pub fn within(
        &self,
        duration: u32,
        parent: u32,
        body: u32,
        slot: u32,
        site: i32,
    ) -> Result<u32, Stop> {
        let task = self.register(offset::REGISTERS_TASK);
        // A zero or negative limit has passed already: the alarm is due now, so the function
        // stops at its first capability call ([host.clock.not_positive]).
        let deadline = match self.deadline(duration, site)? {
            Some(deadline) => deadline,
            None => i128::from(self.platform.steady_now()),
        };
        let frame = self.allocate_block(TIMEOUT_SIZE, site)?;
        let p = &self.platform;
        p.store(frame + offset::FRAME_PARENT, parent);
        p.store(frame + offset::FRAME_BODY, body);
        p.store(frame + offset::FRAME_RESUME_POINT, 0);
        p.store(frame + offset::FRAME_RESULT_SLOT, slot);
        p.store(frame + SHIELD, p.load(parent + SHIELD));
        let outer = p.load(task + WITHIN);
        p.store(frame + OUTER, outer);
        p.store(
            frame + DEPTH,
            if outer == 0 {
                0
            } else {
                p.load(outer + DEPTH) + 1
            },
        );
        p.store(frame + LIMIT, duration);
        p.store(frame + ORIGIN, site as u32);
        p.store(frame + WATCH, 0);
        p.store(frame + JOIN, u32::MAX);
        p.store(task + WITHIN, frame);
        p.store(task + TOP, frame);
        self.schedule_alarm(task, deadline, frame + ALARM, site)?;
        Ok(frame)
    }

    pub fn clock_watch(&self, frame: u32, clock: u32, entry: u32) -> Result<(), Stop> {
        let p = &self.platform;
        if crate::time::compute::total(self.duration_at(p.load(frame + LIMIT))) <= 0 {
            return Ok(());
        }
        self.remove_timer(frame + ALARM);
        let child = self.allocate_block(CHILD_SIZE, p.load(frame + ORIGIN) as i32)?;
        self.prepare_child(self.register(offset::REGISTERS_TASK), child, entry);
        p.store(child + CALLBACK, clock);
        p.store(child + ARGUMENT, frame + LIMIT);
        p.store(child + DESTINATION, frame);
        p.store(frame + WATCH, child);
        self.enqueue(child);
        Ok(())
    }

    fn finish_watch(&self, child: u32, parent: u32) {
        let p = &self.platform;
        let frame = p.load(child + DESTINATION);
        self.release_child(child);
        p.store(frame + WATCH, 0);
        let join = p.load(frame + JOIN);
        if join == u32::MAX {
            self.timeout(parent, frame + ALARM);
        } else {
            if p.load(parent + RESUME) == 0 {
                p.store(parent + RESUME, join);
            }
            self.enqueue(parent);
        }
    }

    pub fn within_end(&self, frame: u32, code: i32) -> Result<i32, Stop> {
        let p = &self.platform;
        let task = self.register(offset::REGISTERS_TASK);
        let watch = p.load(frame + WATCH);
        if watch != 0 {
            p.store(frame + JOIN, code as u32);
            let group = self.mark_cancelled(watch, u32::MAX);
            if group != 0 {
                self.cancel_children(group);
            }
            return Ok(status::PENDING);
        }
        let cancel = p.load(task + CANCEL);
        let site = p.load(frame + ORIGIN) as i32;
        if code == status::READY && cancel == frame {
            // The limit passed but no capability call stopped the work: it gives its value
            // ([tasks.within.late_value]).
            p.store(task + CANCEL, 0);
        }
        self.remove_timer(frame + ALARM);
        p.store(task + TOP, p.load(frame + offset::FRAME_PARENT));
        p.store(task + WITHIN, p.load(frame + OUTER));
        if code == status::CANCELLED && cancel == frame {
            p.store(task + CANCEL, 0);
            let failure = self.allocate_block(8, site)?;
            p.store(failure, 0);
            p.store(failure + 4, p.load(frame + LIMIT));
            self.set_register(offset::REGISTERS_FAILURE, failure);
            return Ok(status::FAILED_BASE);
        }
        Ok(code)
    }

    pub fn task_poll(&self) -> Result<i32, Stop> {
        let task = self.register(offset::REGISTERS_TASK);
        if self.timers.len.get() != 0 {
            self.fire_due(self.platform.steady_now())?;
            return Ok(self.take_code(task));
        }
        Ok(status::READY)
    }

    pub(crate) fn take_code(&self, task: u32) -> i32 {
        let code = self.platform.load(task + RESUME);
        self.platform.store(task + RESUME, 0);
        code as i32
    }

    pub(crate) fn timeout(&self, task: u32, handle: u32) {
        let frame = handle - ALARM;
        let p = &self.platform;
        let cancel = p.load(task + CANCEL);
        if cancel == 0 {
            let group = self.mark_cancelled(task, frame);
            if group != 0 {
                self.cancel_children(group);
            }
        } else if cancel != u32::MAX && p.load(frame + DEPTH) < p.load(cancel + DEPTH) {
            p.store(task + CANCEL, frame);
        }
    }

    pub(crate) fn mark_cancelled(&self, task: u32, until: u32) -> u32 {
        let p = &self.platform;
        if p.load(task + task::STATE) == task::state::DONE {
            return 0;
        }
        let already = p.load(task + CANCEL);
        p.store(task + CANCEL, until);
        if already != 0 {
            return 0;
        }
        let top = p.load(task + TOP);
        if top != 0 && p.load(top + SHIELD) != 0 {
            let owner = p.load(top + SHIELD);
            p.store(owner + SHIELD + 4, 1);
            return 0;
        }
        p.store(task + RESUME, status::CANCELLED as u32);
        if top != 0
            && top == p.load(task + WITHIN)
            && p.load(top + WATCH) != 0
            && p.load(top + JOIN) != u32::MAX
        {
            return 0;
        }
        let group = p.load(task + GROUP);
        if group != 0 {
            return group;
        }
        self.drop_machine_wait(task);
        self.remove_timer(task + TIMER);
        let ticket = p.load(task + task::WAITING_ON);
        if ticket != 0 {
            self.cancel_operation(ticket);
        }
        if p.load(task + task::STATE) == task::state::WAITING {
            self.enqueue(task);
        }
        0
    }

    pub(crate) fn cancel_children(&self, root: u32) {
        let p = &self.platform;
        p.store(root + CANCELLED, 1);
        let mut group = root;
        let mut worker = p.load(group + WORKERS);
        loop {
            let nested = self.mark_cancelled(worker, u32::MAX);
            if nested != 0 {
                p.store(nested + CANCELLED, 1);
                group = nested;
                worker = p.load(group + WORKERS);
                continue;
            }
            loop {
                let last = p.load(group + WORKERS) + (p.load(group + CAPACITY) - 1) * CHILD_SIZE;
                if worker != last {
                    worker += CHILD_SIZE;
                    break;
                }
                if group == root {
                    return;
                }
                worker = p.load(worker + PARENT);
                group = p.load(p.load(worker + PARENT) + GROUP);
            }
        }
    }
}
#[cfg(target_arch = "wasm32")]
mod exports {
    use super::*;
    use crate::wasm::{runtime, settle};

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_task_group(
        items: i64,
        limit: i64,
        callback: u32,
        entry: u32,
        copy: u32,
        input_stride: u32,
        output_stride: u32,
        first: u32,
        result: u32,
        site: i32,
    ) -> i32 {
        settle(runtime().task_group(TaskGroup {
            items: View::unpack(items),
            limit,
            callback,
            entry,
            copy,
            input_stride,
            output_stride,
            first: first != 0,
            result,
            site,
        }))
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn rt_within(
        duration: u32,
        parent: u32,
        body: u32,
        slot: u32,
        site: i32,
    ) -> u32 {
        settle(runtime().within(duration, parent, body, slot, site))
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn rt_clock_watch(frame: u32, clock: u32, entry: u32) {
        settle(runtime().clock_watch(frame, clock, entry))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn rt_within_end(frame: u32, code: i32) -> i32 {
        settle(runtime().within_end(frame, code))
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn rt_task_poll() -> i32 {
        settle(runtime().task_poll())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{MAIN_TASK_BLOCK, REGISTERS, TABLE_BASE, runtime};
    use std::rc::Rc;
    use tero_abi::{NO_SITE, RunStatus, SEGMENT_SIZE};

    #[test]
    fn returning_past_a_deadline_before_an_operation_gives_the_value() {
        let rt = runtime(2, 8);
        rt.start_main_task().unwrap();
        let task = rt.dequeue().unwrap();
        rt.copy_registers(task + task::REGISTERS, REGISTERS);
        let duration = rt.allocate_block(80, NO_SITE).unwrap();
        rt.platform.store_wide(duration + 72, 5);
        let parent = rt.allocate_block(64, NO_SITE).unwrap();
        let frame = rt.within(duration, parent, 0, 0, 42).unwrap();
        rt.platform.now.set(6);
        assert_eq!(
            rt.within_end(frame, status::READY),
            Ok(status::READY),
            "[tasks.within.late_value]"
        );
        assert_eq!(rt.timers.len.get(), 0);
    }
    #[test]
    fn simultaneous_deadlines_keep_the_outer_scope_without_walking_ancestors() {
        for count in [1_000u32, 100_000] {
            let rt = runtime(2, 512);
            rt.start_main_task().unwrap();
            let task = rt.dequeue().unwrap();
            rt.platform.store(task + task::STATE, task::state::RUNNING);
            rt.copy_registers(task + task::REGISTERS, REGISTERS);
            let duration = rt.allocate_block(80, NO_SITE).unwrap();
            rt.platform.store_wide(duration + 72, 10);
            let parent = rt.allocate_block(64, NO_SITE).unwrap();
            let outer = rt.within(duration, parent, 0, 0, NO_SITE).unwrap();
            let mut top = outer;
            for _ in 1..count {
                top = rt.within(duration, top, 0, 0, NO_SITE).unwrap();
            }
            rt.platform.now.set(10);
            assert_eq!(
                rt.task_poll().unwrap(),
                status::CANCELLED,
                "[tasks.cancel.scope]"
            );
            assert_eq!(rt.platform.load(task + CANCEL), outer);
            assert_eq!(rt.next_deadline(), -1);
            let reads = rt.timers.visits.get();
            assert!(reads <= u64::from(count * (3 * count.ilog2() + 3)));
            println!("nested deadlines={count} heap reads={reads}");
        }
    }
    #[test]
    fn idle_children_have_independent_stacks_and_linear_queue_work() {
        for n in [1_000, 100_000] {
            let rt = Rc::new(runtime(2, 4096));
            let weak = Rc::downgrade(&rt);
            let mut started = false;
            rt.platform.run_program(move |p| {
                let rt = weak.upgrade().unwrap();
                let current = p.load(REGISTERS + offset::REGISTERS_TASK);
                if current == MAIN_TASK_BLOCK {
                    if started {
                        return status::READY;
                    }
                    started = true;
                    return rt
                        .task_group(TaskGroup {
                            items: View {
                                address: 0,
                                len: n,
                                at_storage_start: false,
                            },
                            limit: i64::from(n),
                            callback: 0,
                            entry: TABLE_BASE,
                            copy: TABLE_BASE,
                            input_stride: 0,
                            output_stride: 0,
                            first: false,
                            result: 0x500,
                            site: NO_SITE,
                        })
                        .unwrap();
                }
                if p.load(current + task::STATE) == task::state::DONE {
                    return status::READY;
                }
                let sp = p.load(REGISTERS + offset::REGISTERS_SP);
                let id = p.load(current + task::ID);
                assert_eq!(
                    sp,
                    current + SEGMENT + SEGMENT_HEADER_SIZE,
                    "[tasks.memory.separate]"
                );
                if p.load(current + TOP) == 0 {
                    p.store(current + TOP, 1);
                    p.store(sp, id);
                    rt.park(10, NO_SITE).unwrap();
                    status::PENDING
                } else {
                    assert_eq!(p.load(sp), id, "[tasks.memory.separate]");
                    status::READY
                }
            });
            assert_eq!(rt.run(i32::MAX), Ok(RunStatus::Idle));
            let pages = rt.platform.pages();
            let idle_links = rt.ready.links.get();
            assert_eq!(idle_links, 2 * u64::from(n + 1));
            rt.platform.now.set(10);
            assert_eq!(rt.run(i32::MAX), Ok(RunStatus::Done));
            let links = rt.ready.links.get();
            assert_eq!(links, 4 * u64::from(n + 1));
            println!(
                "tasks={n} links={links} idle_pages={pages} idle_bytes={} bytes_per_child={CHILD_SIZE}",
                pages * SEGMENT_SIZE
            );
        }
    }
}
