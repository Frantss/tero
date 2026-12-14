use crate::scheduler::Slots;
use crate::{Platform, Runtime, Stop, task};
use core::cell::Cell;
use tero_abi::offset;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Timer {
    deadline: i128,
    sequence: u64,
    task: u32,
    handle: u32,
}

pub(crate) struct Timers {
    heap: Slots<32>,
    pub len: Cell<u32>,
    sequence: Cell<u64>,
    #[cfg(test)]
    pub(crate) visits: Cell<u64>,
}
impl Timers {
    pub const fn new() -> Self {
        Self {
            heap: Slots::new(),
            len: Cell::new(0),
            sequence: Cell::new(0),
            #[cfg(test)]
            visits: Cell::new(0),
        }
    }
    pub fn reset(&self) {
        self.heap.reset();
        self.len.set(0);
        self.sequence.set(0);
    }
    fn load(&self, p: &impl Platform, i: u32) -> Timer {
        #[cfg(test)]
        self.visits.set(self.visits.get() + 1);
        let a = self.heap.at(i);
        Timer {
            deadline: i128::from(p.load_wide(a)) | (i128::from(p.load_wide(a + 8)) << 64),
            sequence: p.load_wide(a + 16),
            task: p.load(a + 24),
            handle: p.load(a + 28),
        }
    }
    fn store(&self, p: &impl Platform, i: u32, value: Timer) {
        let a = self.heap.at(i);
        p.store_wide(a, value.deadline as u64);
        p.store_wide(a + 8, (value.deadline >> 64) as u64);
        p.store_wide(a + 16, value.sequence);
        p.store(a + 24, value.task);
        p.store(a + 28, value.handle);
        p.store(value.handle, i + 1);
    }
    fn remove(&self, p: &impl Platform, mut i: u32) {
        let n = self.len.get() - 1;
        self.len.set(n);
        if i == n {
            return;
        }
        let last = self.load(p, n);
        if i != 0 && last < self.load(p, (i - 1) / 2) {
            self.insert(p, i, last);
            return;
        }
        while 2 * i + 1 < n {
            let mut child = 2 * i + 1;
            let mut smaller = self.load(p, child);
            if child + 1 < n {
                let right = self.load(p, child + 1);
                if right < smaller {
                    child += 1;
                    smaller = right;
                }
            }
            if last <= smaller {
                break;
            }
            self.store(p, i, smaller);
            i = child;
        }
        self.store(p, i, last);
    }
    fn insert(&self, p: &impl Platform, mut i: u32, value: Timer) {
        while i != 0 {
            let parent = (i - 1) / 2;
            let before = self.load(p, parent);
            if before <= value {
                break;
            }
            self.store(p, i, before);
            i = parent;
        }
        self.store(p, i, value);
    }
}

impl<P: Platform> Runtime<P> {
    pub fn next_deadline(&self) -> i64 {
        if self.timers.len.get() == 0 {
            return -1;
        }
        self.timers
            .load(&self.platform, 0)
            .deadline
            .min(i128::from(i64::MAX)) as i64
    }

    pub(crate) fn deadline(&self, at: u32, site: i32) -> Result<Option<i128>, Stop> {
        let fields = self.duration_at(at);
        if fields[..4] != [0; 4] {
            return Err(Stop::Defect {
                rule: tero_abi::RuntimeRule::ExactDuration,
                site,
            });
        }
        let ns = crate::time::compute::total(fields);
        Ok((ns > 0).then(|| i128::from(self.platform.steady_now()) + ns))
    }

    /// `Clock.wait`. A positive duration parks the task until its steady deadline. A zero or
    /// negative one reads no clock and sets no timer: the task yields, going to the back of
    /// the ready queue ([host.clock.not_positive]).
    pub fn wait_duration(&self, at: u32, site: i32) -> Result<bool, Stop> {
        let Some(deadline) = self.deadline(at, site)? else {
            let current = self.register(offset::REGISTERS_TASK);
            if current == 0 {
                return Err(Stop::corrupt());
            }
            self.platform
                .store(current + task::STATE, task::state::READY);
            return Ok(true);
        };
        self.park(deadline, site)?;
        Ok(true)
    }

    pub(crate) fn park(&self, deadline: i128, site: i32) -> Result<(), Stop> {
        let current = self.register(offset::REGISTERS_TASK);
        if current == 0 {
            return Err(Stop::corrupt());
        }
        self.schedule(current, deadline, site)?;
        self.platform
            .store(current + task::STATE, task::state::WAITING);
        Ok(())
    }

    fn schedule(&self, task: u32, deadline: i128, site: i32) -> Result<(), Stop> {
        self.schedule_alarm(task, deadline, task + crate::tasks::TIMER, site)
    }

    pub(crate) fn schedule_alarm(
        &self,
        task: u32,
        deadline: i128,
        handle: u32,
        site: i32,
    ) -> Result<(), Stop> {
        let t = &self.timers;
        let i = t.len.get();
        t.heap.reserve(self, i, site)?;
        let sequence = t.sequence.get();
        t.sequence
            .set(sequence.checked_add(1).ok_or_else(Stop::corrupt)?);
        t.len.set(i + 1);
        t.insert(
            &self.platform,
            i,
            Timer {
                task,
                deadline,
                sequence,
                handle,
            },
        );
        Ok(())
    }

    pub(crate) fn remove_timer(&self, handle: u32) {
        if let Some(index) = self.platform.load(handle).checked_sub(1) {
            self.timers.remove(&self.platform, index);
            self.platform.store(handle, 0);
        }
    }
    pub(crate) fn fire_due(&self, now: i64) -> Result<(), Stop> {
        while self.timers.len.get() != 0 {
            let timer = self.timers.load(&self.platform, 0);
            if timer.deadline > i128::from(now) {
                break;
            }
            self.remove_timer(timer.handle);
            if timer.handle == timer.task + crate::tasks::TIMER {
                if self.platform.load(timer.task + crate::tasks::ENTRY)
                    == crate::machines::NATIVE_TIMER
                {
                    self.platform
                        .store(timer.task + task::STATE, task::state::DONE);
                    self.finish_job(timer.task, tero_abi::status::READY)?;
                } else {
                    self.enqueue(timer.task);
                }
            } else {
                self.timeout(timer.task, timer.handle);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::{MAIN_TASK_BLOCK, runtime};
    use tero_abi::{NO_SITE, RunStatus, SEGMENT_HEADER_SIZE, SEGMENT_SIZE, TaskControlBlock};

    #[test]
    fn fake_clock_settles_by_deadline_then_creation() {
        let rt = runtime(2, 8);
        let ids = [0x800, 0x400, 0x600, 0x300];
        for (id, deadline) in ids.into_iter().zip([9, 5, 9, 9]) {
            rt.schedule(id, deadline, NO_SITE).unwrap();
        }
        rt.fire_due(4).unwrap();
        assert_eq!(rt.dequeue(), None);
        rt.fire_due(5).unwrap();
        assert_eq!(rt.dequeue(), Some(0x400), "[host.test.fake_clock_form]");
        assert_eq!(rt.next_deadline(), 9);
        rt.fire_due(9).unwrap();
        for id in [0x800, 0x600, 0x300] {
            assert_eq!(rt.dequeue(), Some(id), "[host.test.settle]");
        }
        assert_eq!(rt.next_deadline(), -1);
    }

    #[test]
    fn idle_ticks_only_inspect_the_root_and_allocate_nothing() {
        let rt = runtime(2, 4);
        rt.platform.run_program(|_| tero_abi::status::PENDING);
        rt.schedule(MAIN_TASK_BLOCK, 100, NO_SITE).unwrap();
        assert_eq!(rt.run(3), Ok(RunStatus::Idle));
        let pages = rt.platform.pages();
        for n in [1000, 100_000] {
            rt.timers.visits.set(0);
            for _ in 0..n {
                assert_eq!(rt.run(2), Ok(RunStatus::Idle));
            }
            assert_eq!(rt.timers.visits.get(), n);
            assert_eq!(rt.platform.pages(), pages);
        }
        rt.platform.now.set(100);
        rt.platform.run_program(|_| tero_abi::status::READY);
        assert_eq!(rt.run(1), Ok(RunStatus::Done));
    }

    #[test]
    fn heap_work_at_two_sizes() {
        for n in [1000u32, 100_000] {
            let rt = runtime(2, 512);
            let stride = size_of::<TaskControlBlock>() as u32;
            let first = rt
                .pool
                .acquire(
                    &rt.platform,
                    (stride * n + SEGMENT_HEADER_SIZE).div_ceil(SEGMENT_SIZE),
                )
                .unwrap()
                + SEGMENT_HEADER_SIZE;
            for i in 0..n {
                rt.schedule(first + i * stride, i128::from(n - i), NO_SITE)
                    .unwrap();
            }
            rt.fire_due(n as i64).unwrap();
            for i in (0..n).rev() {
                assert_eq!(rt.dequeue(), Some(first + i * stride));
            }
            assert_eq!(rt.ready.links.get(), u64::from(n) * 2);
            let visits = rt.timers.visits.get();
            println!("waits={n} heap reads={visits}");
            assert!(visits <= u64::from(n * (3 * n.ilog2() + 2)));
        }
    }
}
