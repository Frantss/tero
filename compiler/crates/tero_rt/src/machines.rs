use crate::{Platform, Runtime, Stop, pool, stack::StackTop, task, tasks};
use core::mem::offset_of;
use tero_abi::{
    NO_SITE, RuntimeRule, SEGMENT_HEADER_SIZE, SEGMENT_SIZE, TaskControlBlock, machine::*, offset,
    status,
};

const WAIT_NODE: u32 = offset_of!(TaskControlBlock, machine_wait) as u32;
const NEXT: u32 = HEADER;
const FIRST: u32 = NEXT + 4;
const LAST: u32 = FIRST + 4;
const DONE_LIST: u32 = LAST + 4;
const GENERATION: u32 = DONE_LIST + 4;
const ACTIVE: u32 = GENERATION + 4;
const FREE: u32 = ACTIVE + 4;
const HALF: u32 = FREE + 4;
const RUNNER: u32 = (HALF + 4).next_multiple_of(8);
const ARENA_SIZE: u32 = 208;
const LEFT: u32 = (RUNNER + size_of::<TaskControlBlock>() as u32).next_multiple_of(8);
const RIGHT: u32 = LEFT + ARENA_SIZE;
const QUEUE: u32 = RIGHT + ARENA_SIZE;
const SIZE: u32 = QUEUE + ARENA_SIZE;
const LINK: u32 = 0;
const OP: u32 = 4;
const EVENT: u32 = 8;
const ASKER: u32 = 12;
const DEST: u32 = 16;
const LAYOUT: u32 = 20;
const ENDED: u32 = 24;
const DONE_PREV: u32 = EVENT;
const STAMP: u32 = 28;
const NODE_SIZE: u32 = 32;
const COMPLETION: u32 = 4;
const JOB_NEXT: u32 = WORK_HEADER;
const JOB_DESC: u32 = JOB_NEXT + 4;
const JOB_STAMP: u32 = JOB_DESC + 4;
const JOB_PREV: u32 = JOB_STAMP + 4;
const CHILD: u32 = 32;
pub(crate) const NATIVE_TIMER: u32 = u32::MAX;
pub(crate) const RUN_MACHINE: u32 = u32::MAX - 1;

pub struct MachineRequest {
    pub scope: u32,
    pub address: u64,
    pub op: u32,
    pub event: u32,
    pub dest: u32,
    pub layout: u32,
    pub ended: u32,
    pub site: i32,
}

impl<P: Platform> Runtime<P> {
    fn arena_top(&self, a: u32) -> StackTop {
        let p = &self.platform;
        StackTop {
            sp: p.load(a),
            limit: p.load(a + 4),
            base: p.load(a + 8),
        }
    }

    fn save_arena(&self, a: u32, top: StackTop) {
        let p = &self.platform;
        p.store(a, top.sp);
        p.store(a + 4, top.limit);
        p.store(a + 8, top.base);
    }

    fn in_arena<T>(&self, a: u32, body: impl FnOnce() -> Result<T, Stop>) -> Result<T, Stop> {
        let saved = self.stack_top();
        self.set_stack_top(self.arena_top(a));
        let result = body();
        self.save_arena(a, self.stack_top());
        self.set_stack_top(saved);
        result
    }

    fn reset_arena(&self, a: u32) {
        let first = a + 16;
        let mut segment = self.arena_top(a).base - SEGMENT_HEADER_SIZE;
        while segment != first {
            let previous = pool::segment_previous(&self.platform, segment);
            self.pool.release(&self.platform, segment);
            segment = previous;
        }
        self.save_arena(a, StackTop::in_segment(first, ARENA_SIZE - 16));
    }

    pub fn machine_open(&self, scope: u32) -> Result<(), Stop> {
        let p = &self.platform;
        let epoch = self
            .machine_epoch
            .get()
            .checked_add(1)
            .ok_or(Stop::out_of_memory(NO_SITE))?;
        self.machine_epoch.set(epoch);
        self.region_opened(epoch, NO_SITE)?;
        p.store(scope + SCOPE_EPOCH, epoch);
        p.store(scope + SCOPE_HEAD, 0);
        p.store(scope + SCOPE_JOIN, 0);
        p.store(scope + SCOPE_LIVE, 0);
        let first = self
            .pool
            .acquire(p, 1)
            .ok_or(Stop::out_of_memory(NO_SITE))?;
        self.save_arena(scope + ARENA, StackTop::in_segment(first, SEGMENT_SIZE));
        Ok(())
    }

    fn description(&self, m: u32) -> u32 {
        self.platform
            .load(self.platform.load(m + SCOPE) + DESCRIPTION)
    }

    fn machine_state(&self, m: u32) -> u32 {
        self.description(m) + STATES + self.platform.load(m + STATE) * STATE_SIZE
    }

    fn invoke(&self, m: u32, field: u32, input: u32) -> u32 {
        let p = &self.platform;
        let slot = p.load(field);
        if slot == 0 {
            return input;
        }
        p.call_machine(p.load(p.load(m + SCOPE) + TABLE) + slot - 1, m, input)
    }

    pub fn machine_start(&self, scope: u32, params: u32, site: i32) -> Result<u64, Stop> {
        let p = &self.platform;
        let desc = p.load(scope + DESCRIPTION);
        let m = self.in_arena(scope + ARENA, || {
            let m = self.allocate_block(SIZE, site)?;
            p.store_bytes(m, &[0; SIZE as usize]);
            p.store(m + SCOPE, scope);
            p.store(m + PARAMETERS, self.invoke(m, desc + COPY_PARAMS, params));
            Ok(m)
        })?;
        p.store(m + NEXT, p.load(scope + SCOPE_HEAD));
        p.store(scope + SCOPE_HEAD, m);
        p.store(m + RUNNER + tasks::ENTRY, RUN_MACHINE);
        p.store(m + RUNNER + task::STATE, task::state::WAITING);
        for a in [m + LEFT, m + RIGHT, m + QUEUE] {
            pool::write_header(p, a + 16, 0, ARENA_SIZE - 16);
            self.save_arena(a, StackTop::in_segment(a + 16, ARENA_SIZE - 16));
        }
        p.store(m + HALF, m + LEFT);
        p.store(m + STATE, p.load(desc + START));
        self.in_arena(m + LEFT, || {
            let initial = self.invoke(m, desc + INITIAL, 0);
            p.store(m + CONTEXT, self.invoke(m, desc + COPY_CONTEXT, initial));
            Ok(())
        })?;
        self.enter_jobs(m)?;
        Ok((u64::from(p.load(scope + SCOPE_EPOCH)) << 32) | u64::from(m))
    }

    fn queue_node(&self, m: u32, node: u32) {
        let p = &self.platform;
        let last = p.load(m + LAST);
        p.store(node + LINK, 0);
        if last == 0 {
            p.store(m + FIRST, node);
            self.enqueue(m + RUNNER);
        } else {
            p.store(last + LINK, node);
        }
        p.store(m + LAST, node);
    }

    pub fn machine_ask(&self, r: MachineRequest) -> Result<i32, Stop> {
        let p = &self.platform;
        let m = r.address as u32;
        // An address works through any region while its machine runs. Once the region that
        // started the machine has ended, so has the machine ([machines.capability.other_region]).
        let epoch = (r.address >> 32) as u32;
        if !self.region_is_open(epoch) || p.load(p.load(m + SCOPE) + SCOPE_JOIN) != 0 {
            if r.op == DONE {
                return Err(Stop::Defect {
                    rule: RuntimeRule::OtherRegion,
                    site: r.site,
                });
            }
            self.set_register(offset::REGISTERS_FAILURE, 0);
            return Ok(r.ended as i32);
        }
        if p.load(self.machine_state(m) + FINAL) != 0 {
            if r.op == DONE {
                // The final state and its context stay in the machine's region until the
                // region ends, so `done` gives the final snapshot at once, every time
                // ([machines.done.already_ended]).
                let snapshot = self.snapshot(m, r.layout)?;
                p.store(r.dest, snapshot);
                return Ok(status::READY);
            }
            self.set_register(offset::REGISTERS_FAILURE, 0);
            return Ok(r.ended as i32);
        }
        let node = if r.op == DONE {
            self.allocate_block(NODE_SIZE, r.site)?
        } else {
            self.in_arena(m + QUEUE, || {
                let n = self.allocate_block(NODE_SIZE, r.site)?;
                if r.op <= WAIT {
                    p.store(
                        n + EVENT,
                        self.invoke(m, self.description(m) + COPY_EVENT, r.event),
                    );
                }
                Ok(n)
            })?
        };
        p.store(node + OP, r.op);
        p.store(node + ASKER, 0);
        if r.op != SEND {
            let t = self.register(offset::REGISTERS_TASK);
            p.store(t + WAIT_NODE, node);
            p.store(node + ASKER, t);
            p.store(node + DEST, r.dest);
            p.store(node + LAYOUT, r.layout);
            p.store(node + ENDED, r.ended);
        }
        if r.op == DONE {
            let next = p.load(m + DONE_LIST);
            p.store(node + LINK, next);
            p.store(node + DONE_PREV, m + DONE_LIST);
            if next != 0 {
                p.store(next + DONE_PREV, node + LINK);
            }
            p.store(m + DONE_LIST, node);
        } else {
            self.queue_node(m, node);
        }
        Ok(if r.op == SEND {
            status::READY
        } else {
            status::PENDING
        })
    }

    pub(crate) fn drop_machine_wait(&self, t: u32) {
        let node = self.platform.load(t + WAIT_NODE);
        if node != 0 {
            let p = &self.platform;
            if p.load(node + OP) == DONE {
                let prev = p.load(node + DONE_PREV);
                let next = p.load(node + LINK);
                p.store(prev, next);
                if next != 0 {
                    p.store(next + DONE_PREV, prev);
                }
            }
            p.store(node + ASKER, 0);
            self.platform.store(t + WAIT_NODE, 0);
        }
    }

    fn snapshot(&self, m: u32, layout: u32) -> Result<u32, Stop> {
        let p = &self.platform;
        let tag = p.load(m + STATE);
        let result = self.allocate_block(8, NO_SITE)?;
        let state = if p.load(layout) == 0 {
            tag
        } else {
            let plan = layout + p.load(layout + 4 + 4 * tag);
            let state = self.allocate_block(p.load(plan), NO_SITE)?;
            p.store(state, tag);
            let fields = self.invoke(m, self.machine_state(m) + COPY_FIELDS, p.load(m + FIELDS));
            for i in 0..p.load(plan + 4) {
                let entry = plan + 8 + i * 12;
                p.copy_within(
                    fields + p.load(entry),
                    state + p.load(entry + 4),
                    p.load(entry + 8),
                );
            }
            state
        };
        p.store(result, state);
        p.store(
            result + 4,
            self.invoke(m, self.description(m) + COPY_CONTEXT, p.load(m + CONTEXT)),
        );
        Ok(result)
    }

    fn answer(&self, m: u32, node: u32, rejection: Option<u32>, ended: bool) -> Result<(), Stop> {
        let p = &self.platform;
        let t = p.load(node + ASKER);
        if t == 0 {
            return Ok(());
        }
        let saved = t + task::REGISTERS;
        let fuel = self.fuel();
        self.copy_registers(saved, self.registers_address());
        let code = if ended {
            self.set_register(offset::REGISTERS_FAILURE, 0);
            p.load(node + ENDED)
        } else if let Some(reason) = rejection {
            let value = self.invoke(m, self.description(m) + COPY_REJECTION, reason);
            self.set_register(offset::REGISTERS_FAILURE, value);
            2 * status::FAILED_BASE as u32 + 1 - p.load(node + ENDED)
        } else {
            p.store(
                p.load(node + DEST),
                self.snapshot(m, p.load(node + LAYOUT))?,
            );
            status::READY as u32
        };
        self.copy_registers(self.registers_address(), saved);
        self.set_register(offset::REGISTERS_FUEL, fuel as u32);
        p.store(t + WAIT_NODE, 0);
        p.store(t + tasks::RESUME, code);
        self.enqueue(t);
        Ok(())
    }

    fn transition(&self, m: u32, node: u32) -> Result<Option<u32>, Stop> {
        let p = &self.platform;
        let desc = self.description(m);
        let op = p.load(node + OP);
        if op == SNAPSHOT || (op >= COMPLETION && p.load(node + STAMP) != p.load(m + GENERATION)) {
            return Ok(None);
        }
        let state = self.machine_state(m);
        let callback = if op >= COMPLETION { op } else { state + ON };
        let old = p.load(m + HALF);
        let new = if old == m + LEFT { m + RIGHT } else { m + LEFT };
        let outcome = self.in_arena(m + QUEUE, || {
            Ok(self.invoke(m, callback, p.load(node + EVENT)))
        })?;
        let tag = p.load(outcome);
        if tag > p.load(desc + COUNT) {
            return Ok(Some(p.load(outcome + 4)));
        }
        let has_context = p.load(desc + COPY_CONTEXT) != 0;
        let context = if has_context { p.load(outcome + 4) } else { 0 };
        let fields = if tag == 0 {
            p.load(m + FIELDS)
        } else {
            p.load(outcome + if has_context { 8 } else { 4 })
        };
        if tag != 0 {
            self.cancel_jobs(m);
            p.store(m + STATE, tag - 1);
        }
        self.in_arena(new, || {
            p.store(m + CONTEXT, self.invoke(m, desc + COPY_CONTEXT, context));
            p.store(
                m + FIELDS,
                self.invoke(m, self.machine_state(m) + COPY_FIELDS, fields),
            );
            Ok(())
        })?;
        p.store(m + HALF, new);
        self.reset_arena(old);
        if tag != 0 {
            self.enter_jobs(m)?;
        }
        Ok(None)
    }

    pub(crate) fn machine_turn(&self, runner: u32) -> Result<(), Stop> {
        let p = &self.platform;
        self.set_register(offset::REGISTERS_FUEL, self.fuel().saturating_sub(1) as u32);
        let m = runner - RUNNER;
        let scope = p.load(m + SCOPE);
        if p.load(scope + SCOPE_JOIN) != 0 {
            return self.leave_scope(scope);
        }
        let node = p.load(m + FIRST);
        let ended = p.load(self.machine_state(m) + FINAL) != 0;
        let mark = self.arena_top(m + QUEUE).sp;
        let rejection = if ended {
            None
        } else {
            self.transition(m, node)?
        };
        self.answer(m, node, rejection, ended)?;
        self.in_arena(m + QUEUE, || self.stack_reset(mark))?;
        if !ended && p.load(self.machine_state(m) + FINAL) != 0 {
            let mut done = p.load(m + DONE_LIST);
            while done != 0 {
                self.answer(m, done, None, false)?;
                done = p.load(done + LINK);
            }
            p.store(m + DONE_LIST, 0);
        }
        let next = p.load(node + LINK);
        p.store(m + FIRST, next);
        if next != 0 {
            self.enqueue(runner);
        } else {
            p.store(m + LAST, 0);
            p.store(runner + task::STATE, task::state::WAITING);
            self.reset_arena(m + QUEUE);
        }
        Ok(())
    }

    fn cancel_jobs(&self, m: u32) {
        let p = &self.platform;
        let mut job = p.load(m + ACTIVE);
        while job != 0 {
            let child = job + CHILD;
            let group = self.mark_cancelled(child, u32::MAX);
            if group != 0 {
                self.cancel_children(group);
            }
            job = p.load(job + JOB_NEXT);
        }
    }

    fn finish_scope(&self, scope: u32) -> Result<(), Stop> {
        let p = &self.platform;
        self.region_closed(p.load(scope + SCOPE_EPOCH));
        let mut m = p.load(scope + SCOPE_HEAD);
        while m != 0 {
            for a in [m + LEFT, m + RIGHT, m + QUEUE] {
                self.reset_arena(a);
            }
            m = p.load(m + NEXT);
        }
        self.release_stack(self.arena_top(scope + ARENA))
    }

    fn leave_scope(&self, scope: u32) -> Result<(), Stop> {
        let p = &self.platform;
        let live = p.load(scope + SCOPE_LIVE) - 1;
        p.store(scope + SCOPE_LIVE, live);
        let join = p.load(scope + SCOPE_JOIN);
        if join != 0 && live == 0 {
            self.finish_scope(scope)?;
            self.enqueue(join);
        }
        Ok(())
    }

    pub fn machine_close(&self, scope: u32) -> Result<i32, Stop> {
        let p = &self.platform;
        let mut m = p.load(scope + SCOPE_HEAD);
        while m != 0 {
            self.cancel_jobs(m);
            if p.load(m + FIRST) != 0 {
                p.store(scope + SCOPE_LIVE, p.load(scope + SCOPE_LIVE) + 1);
            }
            m = p.load(m + NEXT);
        }
        if p.load(scope + SCOPE_LIVE) == 0 {
            self.finish_scope(scope)?;
            return Ok(status::READY);
        }
        p.store(scope + SCOPE_JOIN, self.register(offset::REGISTERS_TASK));
        Ok(status::PENDING)
    }

    fn enter_jobs(&self, m: u32) -> Result<(), Stop> {
        let p = &self.platform;
        let state = self.machine_state(m);
        let desc = self.description(m);
        let scope = p.load(m + SCOPE);
        let generation = p
            .load(m + GENERATION)
            .checked_add(1)
            .ok_or(Stop::corrupt())?;
        p.store(m + GENERATION, generation);
        p.store(m + ACTIVE, 0);
        if p.load(state + JOB_COUNT) == 0 {
            return Ok(());
        }
        for i in 0..p.load(state + JOB_COUNT) {
            let spec = desc + p.load(state + JOBS) + i * JOB_SIZE;
            let site = p.load(spec + SITE) as i32;
            let mut job = p.load(m + FREE);
            if job == 0 {
                job = self.in_arena(scope + ARENA, || {
                    self.allocate_block(CHILD + tasks::CHILD_SIZE, site)
                })?;
            } else {
                p.store(m + FREE, p.load(job + JOB_NEXT));
            }
            let child = job + CHILD;
            let timer = p.load(spec + DURATION) != 0;
            let clock = if timer {
                p.load(scope + EVIDENCE + p.load(spec + CLOCK) * 4)
            } else {
                0
            };
            let native = timer && clock < self.pool.base();
            let entry = if native {
                NATIVE_TIMER
            } else {
                if p.load(spec + BEGIN) == 0 {
                    return Err(Stop::Internal(tero_abi::InternalError::NotImplemented));
                }
                p.load(scope + TABLE) + p.load(spec + BEGIN) - 1
            };
            self.prepare_child(0, child, entry);
            p.store(job + WORK_MACHINE, m);
            p.store(job + WORK_CLOCK, clock);
            p.store(job + JOB_DESC, spec);
            p.store(job + JOB_STAMP, generation);
            p.store(
                child + tasks::ARGUMENT,
                if timer { job + WORK_INPUT } else { job },
            );
            p.store(child + offset_of!(TaskControlBlock, callback) as u32, clock);
            let mut immediate = false;
            let saved = self.stack_top();
            let registers = child + task::REGISTERS;
            self.set_stack_top(StackTop::in_segment(
                p.load(child + task::FIRST_SEGMENT),
                tasks::CHILD_SIZE - tasks::SEGMENT,
            ));
            if timer {
                let source = self.invoke(m, spec + DURATION, 0);
                let duration =
                    self.allocate_block(size_of::<tero_abi::DurationRecord>() as u32, site)?;
                p.copy_within(
                    source,
                    duration,
                    size_of::<tero_abi::DurationRecord>() as u32,
                );
                p.store(job + WORK_INPUT, duration);
                let parts = self.duration_at(duration);
                if parts[..4] != [0; 4] {
                    return Err(Stop::Defect {
                        rule: RuntimeRule::ExactDuration,
                        site,
                    });
                }
                let ns = crate::time::compute::total(parts);
                immediate = ns <= 0;
                if native && !immediate {
                    let now = p.steady_now();
                    self.schedule_alarm(child, i128::from(now) + ns, child + tasks::TIMER, site)?;
                    p.store(child + task::STATE, task::state::WAITING);
                }
            } else {
                let frozen = self.allocate_block(HEADER, site)?;
                p.copy_within(m, frozen, HEADER);
                p.store(
                    frozen + CONTEXT,
                    self.invoke(m, desc + COPY_CONTEXT, p.load(m + CONTEXT)),
                );
                p.store(
                    frozen + FIELDS,
                    self.invoke(m, state + COPY_FIELDS, p.load(m + FIELDS)),
                );
                p.store(job + WORK_INPUT, frozen);
            }
            let top = self.stack_top();
            p.store(registers + offset::REGISTERS_SP, top.sp);
            p.store(registers + offset::REGISTERS_BASE, top.base);
            p.store(registers + offset::REGISTERS_LIMIT, top.limit);
            self.set_stack_top(saved);
            let next = p.load(m + ACTIVE);
            p.store(job + JOB_NEXT, next);
            p.store(job + JOB_PREV, m + ACTIVE);
            if next != 0 {
                p.store(next + JOB_PREV, job + JOB_NEXT);
            }
            p.store(m + ACTIVE, job);
            p.store(scope + SCOPE_LIVE, p.load(scope + SCOPE_LIVE) + 1);
            if immediate {
                // A zero or negative duration fires at once, behind the events already in the
                // queue ([machines.after.not_positive]).
                p.store(child + task::STATE, task::state::DONE);
                self.finish_job(child, status::READY)?;
            } else if !native {
                self.enqueue(child);
            }
        }
        Ok(())
    }

    pub(crate) fn finish_job(&self, child: u32, code: i32) -> Result<(), Stop> {
        let p = &self.platform;
        let job = child - CHILD;
        let m = p.load(job + WORK_MACHINE);
        let scope = p.load(m + SCOPE);
        let stamp = p.load(job + JOB_STAMP);
        if stamp == p.load(m + GENERATION) {
            let prev = p.load(job + JOB_PREV);
            let next = p.load(job + JOB_NEXT);
            p.store(prev, next);
            if next != 0 {
                p.store(next + JOB_PREV, prev);
            }
            if code == status::READY && p.load(scope + SCOPE_JOIN) == 0 {
                let spec = p.load(job + JOB_DESC);
                let node = self.in_arena(m + QUEUE, || {
                    let n = self.allocate_block(NODE_SIZE, p.load(spec + SITE) as i32)?;
                    let result = if p.load(spec + DURATION) == 0 {
                        self.invoke(m, spec + COPY_RESULT, p.load(child + tasks::CHILD_RESULT))
                    } else {
                        0
                    };
                    p.store(n + EVENT, result);
                    Ok(n)
                })?;
                p.store(node + OP, spec + COMPLETE);
                p.store(node + ASKER, 0);
                p.store(node + STAMP, stamp);
                self.queue_node(m, node);
            }
        }
        self.release_child(child);
        p.store(job + JOB_NEXT, p.load(m + FREE));
        p.store(m + FREE, job);
        self.leave_scope(scope)
    }
}

#[cfg(target_arch = "wasm32")]
mod exports {
    use super::*;
    use crate::wasm::{runtime, settle};
    #[unsafe(no_mangle)]
    pub extern "C" fn rt_machine_open(scope: u32) {
        settle(runtime().machine_open(scope))
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn rt_machine_start(scope: u32, params: u32, site: i32) -> u64 {
        settle(runtime().machine_start(scope, params, site))
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn rt_machine_ask(
        scope: u32,
        address: u64,
        op: u32,
        event: u32,
        dest: u32,
        layout: u32,
        ended: u32,
        site: i32,
    ) -> i32 {
        settle(runtime().machine_ask(MachineRequest {
            scope,
            address,
            op,
            event,
            dest,
            layout,
            ended,
            site,
        }))
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn rt_machine_close(scope: u32) -> i32 {
        settle(runtime().machine_close(scope))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{REGISTERS, runtime};
    #[test]
    fn fifo_and_state_dispatch_costs_are_independent_of_region_size() {
        for count in [1_000, 100_000] {
            let rt = runtime(2, 2048);
            rt.start_main_task().unwrap();
            let main = rt.dequeue().unwrap();
            rt.copy_registers(main + task::REGISTERS, REGISTERS);
            let p = &rt.platform;
            let scope = rt.allocate_block(EVIDENCE, NO_SITE).unwrap();
            let desc = rt
                .allocate_block(STATES + count * STATE_SIZE, NO_SITE)
                .unwrap();
            p.store(scope + DESCRIPTION, desc);
            p.store(desc + START, count - 1);
            p.store(desc + COUNT, count);
            rt.machine_open(scope).unwrap();
            p.loads.set(0);
            let mut address = 0;
            for _ in 0..count {
                address = rt.machine_start(scope, 0, NO_SITE).unwrap();
            }
            let starts = p.loads.replace(0);
            let value = rt.allocate_block(8, NO_SITE).unwrap();
            p.store(value, 0);
            let start = rt.ready.links.get();
            for _ in 0..count {
                let request = MachineRequest {
                    scope,
                    address,
                    op: SEND,
                    event: value,
                    dest: 0,
                    layout: 0,
                    ended: 16,
                    site: NO_SITE,
                };
                assert_eq!(
                    rt.machine_ask(request),
                    Ok(status::READY),
                    "[machines.send]"
                );
            }
            let sends = p.loads.replace(0);
            let mut turns = 0;
            while let Some(runner) = rt.dequeue() {
                rt.machine_turn(runner).unwrap();
                turns += 1;
            }
            assert_eq!(turns, count, "[machines.on.one_at_a_time]");
            let dispatch = p.loads.replace(0);
            assert!(
                starts < 100 * u64::from(count)
                    && sends < 60 * u64::from(count)
                    && dispatch < 180 * u64::from(count),
                "[machines.on.one_at_a_time] {starts} {sends} {dispatch}"
            );
            let links = rt.ready.links.get() - start;
            assert_eq!(links, 2 * u64::from(count), "[machines.work.ordering]");
            assert_eq!(
                rt.machine_close(scope),
                Ok(status::READY),
                "[machines.capability.region_end]"
            );
            println!(
                "machines={count} states={count} queued={count} turns={turns} links={links} start_reads={starts} send_reads={sends} turn_reads={dispatch} pages={}",
                p.pages()
            );
        }
    }
}
