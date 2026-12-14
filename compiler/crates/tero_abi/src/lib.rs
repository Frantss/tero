#![no_std]

use core::mem::{offset_of, size_of};

pub const ABI_VERSION: u32 = 1;

pub const ALLOC_ALIGN: u32 = 8;
pub const SEGMENT_SIZE: u32 = 65_536;
pub const SEGMENT_HEADER_SIZE: u32 = size_of::<SegmentHeader>() as u32;
pub const FIRST_STATIC_ADDRESS: u32 = 1_024;
pub const RUNTIME_TABLE_RESERVE: u32 = 4_096;
pub const NO_SITE: i32 = -1;

pub mod module {
    pub const MEMORY: &str = "env";
    pub const LINK: &str = "tero_link";
    pub const HOST: &str = "tero_host";
    pub const RUNTIME: &str = "tero_rt";
}

pub mod name {
    pub const MEMORY: &str = "memory";
    pub const TABLE: &str = "__indirect_function_table";
    pub const STATIC_BASE: &str = "static_base";
    pub const TABLE_BASE: &str = "table_base";
    pub const LINK_SECTION: &str = "tero";
    pub const RUNTIME_HEAP_BASE: &str = "__heap_base";
}

pub mod export {
    pub const INIT: &str = "tero_init";
    pub const RUN: &str = "tero_run";
    pub const EXIT_CODE: &str = "tero_exit_code";
    pub const NEXT_DEADLINE: &str = "tero_next_deadline";
    pub const OP_BUFFER: &str = "tero_op_buffer";
    pub const OP_COMPLETE: &str = "tero_op_complete";
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValKind {
    I32,
    I64,
    F64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Milestone {
    M1,
    M2,
    M3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FunctionSpec {
    pub name: &'static str,
    pub params: &'static [ValKind],
    pub results: &'static [ValKind],
    pub since: Milestone,
}

use ValKind::{I32, I64};

const fn spec(
    name: &'static str,
    params: &'static [ValKind],
    results: &'static [ValKind],
    since: Milestone,
) -> FunctionSpec {
    FunctionSpec {
        name,
        params,
        results,
        since,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostImport {
    Write,
    Defect,
    InternalError,
    SteadyNow,
    WallNow,
    OpStart,
    OpCancel,
}

impl HostImport {
    pub const ALL: [HostImport; 7] = [
        HostImport::Write,
        HostImport::Defect,
        HostImport::InternalError,
        HostImport::SteadyNow,
        HostImport::WallNow,
        HostImport::OpStart,
        HostImport::OpCancel,
    ];

    pub const fn spec(self) -> FunctionSpec {
        match self {
            HostImport::Write => spec("write", &[I32, I32, I32], &[], Milestone::M1),
            HostImport::Defect => spec("defect", &[I32, I32], &[], Milestone::M1),
            HostImport::InternalError => spec("internal_error", &[I32], &[], Milestone::M1),
            HostImport::SteadyNow => spec("steady_now", &[], &[I64], Milestone::M3),
            HostImport::WallNow => spec("wall_now", &[], &[I64], Milestone::M3),
            HostImport::OpStart => spec("op_start", &[I32, I32, I32, I32], &[], Milestone::M3),
            HostImport::OpCancel => spec("op_cancel", &[I32], &[], Milestone::M3),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RuntimeImport {
    Init,
    Run,
    ExitCode,
    SetExit,
    NextDeadline,
    OpBuffer,
    OpComplete,
    StackGrow,
    StackReset,
    WriteInt,
}

impl RuntimeImport {
    pub const ALL: [RuntimeImport; 10] = [
        RuntimeImport::Init,
        RuntimeImport::Run,
        RuntimeImport::ExitCode,
        RuntimeImport::SetExit,
        RuntimeImport::NextDeadline,
        RuntimeImport::OpBuffer,
        RuntimeImport::OpComplete,
        RuntimeImport::StackGrow,
        RuntimeImport::StackReset,
        RuntimeImport::WriteInt,
    ];

    pub const fn spec(self) -> FunctionSpec {
        match self {
            RuntimeImport::Init => spec("rt_init", &[I32], &[I32], Milestone::M1),
            RuntimeImport::Run => spec("rt_run", &[I32], &[I32], Milestone::M1),
            RuntimeImport::ExitCode => spec("rt_exit_code", &[], &[I32], Milestone::M1),
            RuntimeImport::SetExit => spec("rt_set_exit", &[I32], &[], Milestone::M1),
            RuntimeImport::NextDeadline => spec("rt_next_deadline", &[], &[I64], Milestone::M3),
            RuntimeImport::OpBuffer => spec("rt_op_buffer", &[I32, I32], &[I32], Milestone::M3),
            RuntimeImport::OpComplete => spec("rt_op_complete", &[I32, I32], &[], Milestone::M3),
            RuntimeImport::StackGrow => spec("rt_stack_grow", &[I32, I32], &[I32], Milestone::M1),
            RuntimeImport::StackReset => spec("rt_stack_reset", &[I32], &[], Milestone::M1),
            RuntimeImport::WriteInt => spec("rt_write_int", &[I64, I32], &[], Milestone::M1),
        }
    }

    pub const fn syncs_registers(self) -> bool {
        matches!(
            self,
            RuntimeImport::Run
                | RuntimeImport::StackGrow
                | RuntimeImport::StackReset
                | RuntimeImport::WriteInt
        )
    }
}

pub mod status {
    pub const READY: i32 = 0;
    pub const PENDING: i32 = 1;
    pub const CANCELLED: i32 = 2;
    pub const FAILED_BASE: i32 = 16;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum RunStatus {
    Done = 0,
    Idle = 1,
    Yield = 2,
    Stalled = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Stream {
    Stdout = 1,
    Stderr = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum InternalError {
    NotImplemented = 1,
    Unreachable = 2,
    AbiMismatch = 3,
    Corrupt = 4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum RuntimeRule {
    Memory = 0,
    RecursionStack = 1,
    Overflow = 2,
    ExitCode = 3,
    TaskLimit = 4,
    ExactDuration = 5,
}

impl RuntimeRule {
    pub const ALL: [RuntimeRule; 6] = [
        RuntimeRule::Memory,
        RuntimeRule::RecursionStack,
        RuntimeRule::Overflow,
        RuntimeRule::ExitCode,
        RuntimeRule::TaskLimit,
        RuntimeRule::ExactDuration,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            RuntimeRule::Memory => "memory.defect.memory",
            RuntimeRule::RecursionStack => "functions.recursion.stack",
            RuntimeRule::Overflow => "memory.defect.overflow",
            RuntimeRule::ExitCode => "host.entry.exit_code",
            RuntimeRule::TaskLimit => "tasks.limit.below_one",
            RuntimeRule::ExactDuration => "host.clock.exact_duration",
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Registers {
    pub sp: u32,
    pub limit: u32,
    pub base: u32,
    pub task: u32,
    pub failure: u32,
    pub mappers: u32,
    pub fuel: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InitArgs {
    pub abi_version: u32,
    pub static_base: u32,
    pub static_end: u32,
    pub table_base: u32,
    pub table_size: u32,
    pub main_task: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SegmentHeader {
    pub previous: u32,
    pub size: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TaskControlBlock {
    pub state: u32,
    pub id: u32,
    pub parent: u32,
    pub registers: Registers,
    pub first_segment: u32,
    pub innermost: u32,
    pub result_slot: u32,
    pub cancel_until: u32,
    pub waiting_on: u32,
    pub next: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameHeader {
    pub body: u32,
    pub resume_point: u32,
    pub parent: u32,
    pub result_slot: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HandlerRecord {
    pub operations: u32,
    pub environment: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClosureHeader {
    pub code: u32,
    pub descriptor: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClosureDescriptor {
    pub size: u32,
    pub copy: u32,
    pub relocate: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StorageHeader {
    pub capacity: u32,
    pub used: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MapHeader {
    pub index_capacity: u32,
    pub index_offset: u32,
    pub storage: StorageHeader,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MapperRecord {
    pub closure: u32,
    pub target_status: i32,
    pub previous: u32,
}

pub const VIEW_STORAGE_START: u32 = 1 << 31;
pub const VIEW_MAX_LEN: u32 = VIEW_STORAGE_START - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub address: u32,
    pub len: u32,
    pub at_storage_start: bool,
}

impl View {
    pub const EMPTY: View = View {
        address: 0,
        len: 0,
        at_storage_start: false,
    };

    pub const fn pack(self) -> i64 {
        let flag = if self.at_storage_start {
            VIEW_STORAGE_START
        } else {
            0
        };
        (((self.len | flag) as u64) << 32 | self.address as u64) as i64
    }

    pub const fn unpack(packed: i64) -> View {
        let high = (packed as u64 >> 32) as u32;
        View {
            address: packed as u64 as u32,
            len: high & VIEW_MAX_LEN,
            at_storage_start: high & VIEW_STORAGE_START != 0,
        }
    }
}

pub const SUM_TAG_OFFSET: u32 = 0;
pub const SUM_TAG_SIZE: u32 = 4;
pub const HANDLER_EVIDENCE_OFFSET: u32 = size_of::<HandlerRecord>() as u32;
pub const CLOSURE_CAPTURES_OFFSET: u32 = size_of::<ClosureHeader>() as u32;
pub const STORAGE_HEADER_SIZE: u32 = size_of::<StorageHeader>() as u32;
pub const MAP_HEADER_SIZE: u32 = size_of::<MapHeader>() as u32;
pub const FRAME_SLOTS_OFFSET: u32 = size_of::<FrameHeader>() as u32;

pub mod offset {
    use super::*;

    pub const REGISTERS_SP: u32 = offset_of!(Registers, sp) as u32;
    pub const REGISTERS_LIMIT: u32 = offset_of!(Registers, limit) as u32;
    pub const REGISTERS_BASE: u32 = offset_of!(Registers, base) as u32;
    pub const REGISTERS_TASK: u32 = offset_of!(Registers, task) as u32;
    pub const REGISTERS_FAILURE: u32 = offset_of!(Registers, failure) as u32;
    pub const REGISTERS_MAPPERS: u32 = offset_of!(Registers, mappers) as u32;
    pub const REGISTERS_FUEL: u32 = offset_of!(Registers, fuel) as u32;
    pub const FRAME_BODY: u32 = offset_of!(FrameHeader, body) as u32;
    pub const FRAME_RESUME_POINT: u32 = offset_of!(FrameHeader, resume_point) as u32;
    pub const FRAME_PARENT: u32 = offset_of!(FrameHeader, parent) as u32;
    pub const FRAME_RESULT_SLOT: u32 = offset_of!(FrameHeader, result_slot) as u32;
    pub const HANDLER_OPERATIONS: u32 = offset_of!(HandlerRecord, operations) as u32;
    pub const HANDLER_ENVIRONMENT: u32 = offset_of!(HandlerRecord, environment) as u32;
    pub const CLOSURE_CODE: u32 = offset_of!(ClosureHeader, code) as u32;
    pub const CLOSURE_DESCRIPTOR: u32 = offset_of!(ClosureHeader, descriptor) as u32;
    pub const STORAGE_CAPACITY: u32 = offset_of!(StorageHeader, capacity) as u32;
    pub const STORAGE_USED: u32 = offset_of!(StorageHeader, used) as u32;
    pub const MAPPER_CLOSURE: u32 = offset_of!(MapperRecord, closure) as u32;
    pub const MAPPER_TARGET_STATUS: u32 = offset_of!(MapperRecord, target_status) as u32;
    pub const MAPPER_PREVIOUS: u32 = offset_of!(MapperRecord, previous) as u32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_round_trip() {
        for at_storage_start in [false, true] {
            let view = View {
                address: 0xdead_beef,
                len: VIEW_MAX_LEN,
                at_storage_start,
            };
            assert_eq!(View::unpack(view.pack()), view);
        }
        assert_eq!(View::EMPTY.pack(), 0);
    }

    #[test]
    fn shared_records_keep_their_sizes() {
        assert_eq!(size_of::<Registers>(), 28);
        assert_eq!(size_of::<InitArgs>(), 24);
        assert_eq!(size_of::<FrameHeader>(), 16);
        assert_eq!(size_of::<HandlerRecord>(), 8);
        assert_eq!(size_of::<ClosureHeader>(), 8);
        assert_eq!(SEGMENT_HEADER_SIZE, 8);
        assert_eq!(STORAGE_HEADER_SIZE, 8);
        assert_eq!(MAP_HEADER_SIZE, 16);
    }
}
