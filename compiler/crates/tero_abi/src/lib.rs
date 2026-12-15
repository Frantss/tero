#![no_std]

use core::mem::{offset_of, size_of};

pub const ABI_VERSION: u32 = 6;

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

use ValKind::{F64, I32, I64};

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
    ExplicitDefect,
    Undecided,
    InternalError,
    SteadyNow,
    WallNow,
    OpStart,
    OpCancel,
}

impl HostImport {
    pub const ALL: [HostImport; 9] = [
        HostImport::Write,
        HostImport::Defect,
        HostImport::ExplicitDefect,
        HostImport::Undecided,
        HostImport::InternalError,
        HostImport::SteadyNow,
        HostImport::WallNow,
        HostImport::OpStart,
        HostImport::OpCancel,
    ];

    pub const fn spec(self) -> FunctionSpec {
        match self {
            HostImport::Write => spec("write", &[I32, I32, I32], &[], Milestone::M1),
            HostImport::Undecided => spec("undecided", &[I32, I32], &[], Milestone::M3),
            HostImport::Defect => spec("defect", &[I32, I32], &[], Milestone::M1),
            HostImport::ExplicitDefect => {
                spec("explicit_defect", &[I32, I32, I32, I32], &[], Milestone::M3)
            }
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
    OpBegin,
    OpBuffer,
    OpComplete,
    StackGrow,
    StackReset,
    CopyLookup,
    CopyRecord,
    CopyEnd,
    FrameSlide,
    FrameRoom,
    FramePeak,
    WalkTop,
    WalkPush,
    WalkPop,
    MapperFrame,
    MapperEnter,
    MapperLeave,
    MapperRelease,
    WriteInt,
    StorageAllocate,
    StorageGrow,
    StoragePrepend,
    StorageConcat,
    ArraySlice,
    ArrayReverse,
    ArrayRange,
    StringLength,
    StringSlice,
    StringSearch,
    StringCodePoints,
    StringSplit,
    StringJoin,
    StringTrim,
    StringCase,
    StringReplace,
    StringRepeat,
    StringMatchTemplate,
    MapFind,
    MapInsert,
    MapRemove,
    MapEntries,
    SetToArray,
    WriteFloat,
    WriteFloatLiteral,
    WriteDecimal,
    Decimal,
    DecimalCompare,
    Float,
    FloatCompare,
    Parse,
    Sum,
    Time,
    TaskGroup,
    Within,
    MachineOpen,
    MachineStart,
    MachineAsk,
    MachineClose,
    ClockWatch,
    WithinEnd,
    TaskPoll,
    TimeField,
    Wait,
    WriteTime,
    DurationCompare,
    MapRehash,
}

impl RuntimeImport {
    pub const ALL: [RuntimeImport; 71] = [
        RuntimeImport::Init,
        RuntimeImport::Run,
        RuntimeImport::ExitCode,
        RuntimeImport::SetExit,
        RuntimeImport::NextDeadline,
        RuntimeImport::OpBegin,
        RuntimeImport::OpBuffer,
        RuntimeImport::OpComplete,
        RuntimeImport::StackGrow,
        RuntimeImport::StackReset,
        RuntimeImport::CopyLookup,
        RuntimeImport::CopyRecord,
        RuntimeImport::CopyEnd,
        RuntimeImport::FrameSlide,
        RuntimeImport::FrameRoom,
        RuntimeImport::FramePeak,
        RuntimeImport::WalkTop,
        RuntimeImport::WalkPush,
        RuntimeImport::WalkPop,
        RuntimeImport::MapperFrame,
        RuntimeImport::MapperEnter,
        RuntimeImport::MapperLeave,
        RuntimeImport::MapperRelease,
        RuntimeImport::WriteInt,
        RuntimeImport::StorageAllocate,
        RuntimeImport::StorageGrow,
        RuntimeImport::StoragePrepend,
        RuntimeImport::StorageConcat,
        RuntimeImport::ArraySlice,
        RuntimeImport::ArrayReverse,
        RuntimeImport::ArrayRange,
        RuntimeImport::StringLength,
        RuntimeImport::StringSlice,
        RuntimeImport::StringSearch,
        RuntimeImport::StringCodePoints,
        RuntimeImport::StringSplit,
        RuntimeImport::StringJoin,
        RuntimeImport::StringTrim,
        RuntimeImport::StringCase,
        RuntimeImport::StringReplace,
        RuntimeImport::StringRepeat,
        RuntimeImport::StringMatchTemplate,
        RuntimeImport::MapFind,
        RuntimeImport::MapInsert,
        RuntimeImport::MapRemove,
        RuntimeImport::MapEntries,
        RuntimeImport::SetToArray,
        RuntimeImport::WriteFloat,
        RuntimeImport::WriteFloatLiteral,
        RuntimeImport::WriteDecimal,
        RuntimeImport::Decimal,
        RuntimeImport::DecimalCompare,
        RuntimeImport::Float,
        RuntimeImport::FloatCompare,
        RuntimeImport::Parse,
        RuntimeImport::Sum,
        RuntimeImport::Time,
        RuntimeImport::TaskGroup,
        RuntimeImport::Within,
        RuntimeImport::MachineOpen,
        RuntimeImport::MachineStart,
        RuntimeImport::MachineAsk,
        RuntimeImport::MachineClose,
        RuntimeImport::ClockWatch,
        RuntimeImport::WithinEnd,
        RuntimeImport::TaskPoll,
        RuntimeImport::TimeField,
        RuntimeImport::Wait,
        RuntimeImport::WriteTime,
        RuntimeImport::DurationCompare,
        RuntimeImport::MapRehash,
    ];

    pub const fn spec(self) -> FunctionSpec {
        match self {
            RuntimeImport::Init => spec("rt_init", &[I32], &[I32], Milestone::M1),
            RuntimeImport::Run => spec("rt_run", &[I32], &[I32], Milestone::M1),
            RuntimeImport::ExitCode => spec("rt_exit_code", &[], &[I32], Milestone::M1),
            RuntimeImport::SetExit => spec("rt_set_exit", &[I32], &[], Milestone::M1),
            RuntimeImport::NextDeadline => spec("rt_next_deadline", &[], &[I64], Milestone::M3),
            RuntimeImport::OpBegin => spec("rt_op_begin", &[I32, I32], &[I32], Milestone::M3),
            RuntimeImport::OpBuffer => spec("rt_op_buffer", &[I32, I32], &[I32], Milestone::M3),
            RuntimeImport::OpComplete => spec("rt_op_complete", &[I32, I32], &[], Milestone::M3),
            RuntimeImport::StackGrow => spec("rt_stack_grow", &[I32, I32], &[I32], Milestone::M1),
            RuntimeImport::StackReset => spec("rt_stack_reset", &[I32], &[], Milestone::M1),
            RuntimeImport::CopyLookup => spec("rt_copy_lookup", &[I32, I32], &[I32], Milestone::M2),
            RuntimeImport::CopyRecord => {
                spec("rt_copy_record", &[I32, I32, I32, I32], &[], Milestone::M2)
            }
            RuntimeImport::CopyEnd => spec("rt_copy_end", &[], &[], Milestone::M2),
            RuntimeImport::FrameSlide => {
                spec("rt_frame_slide", &[I32, I32, I32, I32], &[], Milestone::M2)
            }
            RuntimeImport::FrameRoom => spec("rt_frame_room", &[I32], &[I32], Milestone::M2),
            RuntimeImport::FramePeak => spec("rt_frame_peak", &[I32, I32], &[I32], Milestone::M2),
            RuntimeImport::WalkTop => spec("rt_walk_top", &[], &[I32], Milestone::M2),
            RuntimeImport::WalkPush => spec("rt_walk_push", &[I32], &[I32], Milestone::M2),
            RuntimeImport::WalkPop => spec("rt_walk_pop", &[], &[I32], Milestone::M2),
            RuntimeImport::MapperFrame => {
                spec("rt_mapper_frame", &[I32, I32], &[I32], Milestone::M2)
            }
            RuntimeImport::MapperEnter => spec("rt_mapper_enter", &[], &[], Milestone::M2),
            RuntimeImport::MapperLeave => spec("rt_mapper_leave", &[], &[], Milestone::M2),
            RuntimeImport::MapperRelease => spec("rt_mapper_release", &[I32], &[], Milestone::M2),
            RuntimeImport::WriteInt => spec("rt_write_int", &[I64, I32], &[], Milestone::M1),
            RuntimeImport::StorageAllocate => spec(
                "rt_storage_allocate",
                &[I32, I32, I32],
                &[I64],
                Milestone::M2,
            ),
            RuntimeImport::StorageGrow => spec(
                "rt_storage_grow",
                &[I64, I32, I32, I32, I32],
                &[I64],
                Milestone::M2,
            ),
            RuntimeImport::StoragePrepend => spec(
                "rt_storage_prepend",
                &[I64, I32, I32, I32],
                &[I64],
                Milestone::M2,
            ),
            RuntimeImport::StorageConcat => spec(
                "rt_storage_concat",
                &[I64, I64, I32, I32, I32],
                &[I64],
                Milestone::M2,
            ),
            RuntimeImport::ArraySlice => spec(
                "rt_array_slice",
                &[I64, I64, I64, I32],
                &[I64],
                Milestone::M2,
            ),
            RuntimeImport::ArrayReverse => {
                spec("rt_array_reverse", &[I64, I32, I32], &[I64], Milestone::M2)
            }
            RuntimeImport::ArrayRange => {
                spec("rt_array_range", &[I64, I64, I32], &[I64], Milestone::M2)
            }
            RuntimeImport::StringLength => spec("rt_string_length", &[I64], &[I64], Milestone::M2),
            RuntimeImport::StringSlice => {
                spec("rt_string_slice", &[I64, I64, I64], &[I64], Milestone::M2)
            }
            RuntimeImport::StringSearch => {
                spec("rt_string_search", &[I64, I64, I32], &[I32], Milestone::M2)
            }
            RuntimeImport::StringCodePoints => {
                spec("rt_string_code_points", &[I64, I32], &[I64], Milestone::M2)
            }
            RuntimeImport::StringSplit => {
                spec("rt_string_split", &[I64, I64, I32], &[I64], Milestone::M2)
            }
            RuntimeImport::StringJoin => {
                spec("rt_string_join", &[I64, I64, I32], &[I64], Milestone::M2)
            }
            RuntimeImport::StringTrim => spec("rt_string_trim", &[I64, I32], &[I64], Milestone::M2),
            RuntimeImport::StringCase => {
                spec("rt_string_case", &[I64, I32, I32], &[I64], Milestone::M2)
            }
            RuntimeImport::StringReplace => spec(
                "rt_string_replace",
                &[I64, I64, I64, I32],
                &[I64],
                Milestone::M2,
            ),
            RuntimeImport::StringRepeat => {
                spec("rt_string_repeat", &[I64, I64, I32], &[I64], Milestone::M2)
            }
            RuntimeImport::StringMatchTemplate => spec(
                "rt_string_match_template",
                &[I64, I32, I32, I32],
                &[I64],
                Milestone::M2,
            ),
            RuntimeImport::MapFind => spec(
                "rt_map_find",
                &[I64, I32, I32, I32, I32],
                &[I32],
                Milestone::M2,
            ),
            RuntimeImport::MapInsert => spec(
                "rt_map_insert",
                &[I64, I32, I32, I32, I32, I32, I32],
                &[I64],
                Milestone::M2,
            ),
            RuntimeImport::MapRemove => spec(
                "rt_map_remove",
                &[I64, I32, I32, I32, I32, I32],
                &[I64],
                Milestone::M2,
            ),
            RuntimeImport::MapEntries => {
                spec("rt_map_entries", &[I64, I32, I32], &[I64], Milestone::M2)
            }
            RuntimeImport::SetToArray => {
                spec("rt_set_to_array", &[I64, I32, I32], &[I64], Milestone::M2)
            }
            RuntimeImport::WriteFloat => spec("rt_write_float", &[F64, I32], &[I32], Milestone::M2),
            RuntimeImport::WriteFloatLiteral => {
                spec("rt_write_float_literal", &[F64, I32], &[I32], Milestone::M2)
            }
            RuntimeImport::WriteDecimal => {
                spec("rt_write_decimal", &[I64, I64, I32], &[], Milestone::M2)
            }
            RuntimeImport::Decimal => spec(
                "rt_decimal",
                &[I32, I64, I64, I64, I64],
                &[I32],
                Milestone::M2,
            ),
            RuntimeImport::DecimalCompare => spec(
                "rt_decimal_compare",
                &[I64, I64, I64, I64],
                &[I32],
                Milestone::M2,
            ),
            RuntimeImport::Float => spec("rt_float", &[I32, F64, F64], &[F64], Milestone::M2),
            RuntimeImport::FloatCompare => {
                spec("rt_float_compare", &[F64, F64], &[I32], Milestone::M2)
            }
            RuntimeImport::Parse => spec("rt_parse", &[I32, I64], &[I32], Milestone::M2),
            RuntimeImport::Sum => spec("rt_sum", &[I32, I64], &[I32], Milestone::M2),
            RuntimeImport::Time => {
                spec("rt_time", &[I32, I64, I64, I32, I32], &[I32], Milestone::M3)
            }
            RuntimeImport::TaskGroup => spec(
                "rt_task_group",
                &[I64, I64, I32, I32, I32, I32, I32, I32, I32, I32],
                &[I32],
                Milestone::M3,
            ),
            RuntimeImport::Within => spec(
                "rt_within",
                &[I32, I32, I32, I32, I32],
                &[I32],
                Milestone::M3,
            ),
            RuntimeImport::MachineOpen => spec("rt_machine_open", &[I32], &[], Milestone::M3),
            RuntimeImport::MachineStart => {
                spec("rt_machine_start", &[I32, I32, I32], &[I64], Milestone::M3)
            }
            RuntimeImport::MachineAsk => spec(
                "rt_machine_ask",
                &[I32, I64, I32, I32, I32, I32, I32, I32],
                &[I32],
                Milestone::M3,
            ),
            RuntimeImport::MachineClose => spec("rt_machine_close", &[I32], &[I32], Milestone::M3),
            RuntimeImport::ClockWatch => {
                spec("rt_clock_watch", &[I32, I32, I32], &[], Milestone::M3)
            }
            RuntimeImport::WithinEnd => spec("rt_within_end", &[I32, I32], &[I32], Milestone::M3),
            RuntimeImport::TaskPoll => spec("rt_task_poll", &[], &[I32], Milestone::M3),
            RuntimeImport::TimeField => spec(
                "rt_time_field",
                &[I32, I32, I32, I32],
                &[I64],
                Milestone::M3,
            ),
            RuntimeImport::Wait => spec("rt_wait", &[I32, I32], &[I32], Milestone::M3),
            RuntimeImport::WriteTime => spec("rt_write_time", &[I32, I32, I32], &[], Milestone::M2),
            RuntimeImport::DurationCompare => {
                spec("rt_duration_compare", &[I32, I32], &[I32], Milestone::M2)
            }
            RuntimeImport::MapRehash => {
                spec("rt_map_rehash", &[I64, I32, I32, I32], &[], Milestone::M2)
            }
        }
    }

    pub const fn syncs_registers(self) -> bool {
        matches!(
            self,
            RuntimeImport::Run
                | RuntimeImport::StackGrow
                | RuntimeImport::StackReset
                | RuntimeImport::FrameSlide
                | RuntimeImport::FrameRoom
                | RuntimeImport::FramePeak
                | RuntimeImport::MapperFrame
                | RuntimeImport::MapperEnter
                | RuntimeImport::MapperLeave
                | RuntimeImport::MapperRelease
                | RuntimeImport::WriteInt
                | RuntimeImport::StorageAllocate
                | RuntimeImport::StorageGrow
                | RuntimeImport::StoragePrepend
                | RuntimeImport::StorageConcat
                | RuntimeImport::ArrayReverse
                | RuntimeImport::ArrayRange
                | RuntimeImport::StringCodePoints
                | RuntimeImport::StringSplit
                | RuntimeImport::StringJoin
                | RuntimeImport::StringCase
                | RuntimeImport::StringReplace
                | RuntimeImport::StringRepeat
                | RuntimeImport::StringMatchTemplate
                | RuntimeImport::MapInsert
                | RuntimeImport::MapRemove
                | RuntimeImport::MapEntries
                | RuntimeImport::SetToArray
                | RuntimeImport::WriteFloat
                | RuntimeImport::WriteFloatLiteral
                | RuntimeImport::WriteDecimal
                | RuntimeImport::Time
                | RuntimeImport::TimeField
                | RuntimeImport::TaskGroup
                | RuntimeImport::Within
                | RuntimeImport::WithinEnd
                | RuntimeImport::MachineOpen
                | RuntimeImport::MachineStart
                | RuntimeImport::MachineAsk
                | RuntimeImport::MachineClose
                | RuntimeImport::ClockWatch
                | RuntimeImport::WriteTime
        )
    }
}

pub mod task_state {
    pub const NEW: u32 = 0;
    pub const READY: u32 = 1;
    pub const RUNNING: u32 = 2;
    pub const WAITING: u32 = 3;
    pub const DONE: u32 = 4;
}

pub mod machine {
    pub const SEND: u32 = 0;
    pub const WAIT: u32 = 1;
    pub const SNAPSHOT: u32 = 2;
    pub const DONE: u32 = 3;

    pub const SCOPE_HEAD: u32 = 0;
    pub const SCOPE_EPOCH: u32 = 4;
    pub const SCOPE_JOIN: u32 = 8;
    pub const SCOPE_LIVE: u32 = 12;
    pub const TABLE: u32 = 16;
    pub const DESCRIPTION: u32 = 20;
    pub const ARENA: u32 = 24;
    pub const EVIDENCE: u32 = 40;

    pub const SCOPE: u32 = 0;
    pub const PARAMETERS: u32 = 4;
    pub const CONTEXT: u32 = 8;
    pub const FIELDS: u32 = 12;
    pub const STATE: u32 = 16;
    pub const HEADER: u32 = 20;

    pub const INITIAL: u32 = 0;
    pub const START: u32 = 4;
    pub const COUNT: u32 = 8;
    pub const COPY_PARAMS: u32 = 12;
    pub const COPY_CONTEXT: u32 = 16;
    pub const COPY_EVENT: u32 = 20;
    pub const COPY_REJECTION: u32 = 24;
    pub const STATES: u32 = 28;

    pub const ON: u32 = 0;
    pub const COPY_FIELDS: u32 = 4;
    pub const FINAL: u32 = 8;
    pub const JOBS: u32 = 12;
    pub const JOB_COUNT: u32 = 16;
    pub const STATE_SIZE: u32 = 20;

    pub const DURATION: u32 = 0;
    pub const BEGIN: u32 = 4;
    pub const COMPLETE: u32 = 8;
    pub const COPY_RESULT: u32 = 12;
    pub const SITE: u32 = 16;
    pub const CLOCK: u32 = 20;
    pub const JOB_SIZE: u32 = 24;

    pub const WORK_MACHINE: u32 = 0;
    pub const WORK_INPUT: u32 = 4;
    pub const WORK_CLOCK: u32 = 8;
    pub const WORK_HEADER: u32 = 12;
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
    ZoneRules = 5,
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
    FirstEmpty = 6,
    FirstErrorOrder = 7,
    LateValue = 8,
    ClockNotPositive = 9,
    AfterNotPositive = 10,
    SameMoment = 11,
    AlreadyEnded = 12,
    OtherRegion = 13,
    Stalled = 14,
}

impl RuntimeRule {
    pub const ALL: [RuntimeRule; 15] = [
        RuntimeRule::Memory,
        RuntimeRule::RecursionStack,
        RuntimeRule::Overflow,
        RuntimeRule::ExitCode,
        RuntimeRule::TaskLimit,
        RuntimeRule::ExactDuration,
        RuntimeRule::FirstEmpty,
        RuntimeRule::FirstErrorOrder,
        RuntimeRule::LateValue,
        RuntimeRule::ClockNotPositive,
        RuntimeRule::AfterNotPositive,
        RuntimeRule::SameMoment,
        RuntimeRule::AlreadyEnded,
        RuntimeRule::OtherRegion,
        RuntimeRule::Stalled,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            RuntimeRule::Memory => "memory.defect.memory",
            RuntimeRule::RecursionStack => "functions.recursion.stack",
            RuntimeRule::Overflow => "memory.defect.overflow",
            RuntimeRule::ExitCode => "host.entry.exit_code",
            RuntimeRule::TaskLimit => "tasks.limit.below_one",
            RuntimeRule::FirstEmpty => "tasks.first.empty",
            RuntimeRule::FirstErrorOrder => "tasks.first.error_order",
            RuntimeRule::LateValue => "tasks.within.late_value",
            RuntimeRule::AfterNotPositive => "machines.after.not_positive",
            RuntimeRule::SameMoment => "machines.after.same_moment",
            RuntimeRule::AlreadyEnded => "machines.done.already_ended",
            RuntimeRule::OtherRegion => "machines.capability.other_region",
            RuntimeRule::Stalled => "host.run.stalled",
            RuntimeRule::ClockNotPositive => "host.clock.not_positive",
            RuntimeRule::ExactDuration => "host.clock.exact_duration",
        }
    }
}

pub mod number_status {
    pub const OK: i32 = 0;
    pub const ABSENT: i32 = 1;
    pub const DEFECT: i32 = 2;
    pub const BROKEN: i32 = 3;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum DecimalOp {
    Add = 0,
    Subtract = 1,
    Multiply = 2,
    Divide = 3,
    Round = 4,
    Floor = 5,
    Ceil = 6,
    Truncate = 7,
    ToInt = 8,
    Normalize = 9,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum FloatOp {
    Exp = 0,
    Ln = 1,
    Power = 2,
    Round = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NumberKind {
    Int = 0,
    Float = 1,
    Decimal = 2,
}

pub const FLOAT_TEXT_MAX_BYTES: u32 = 40;
pub const TIME_TEXT_MAX_BYTES: u32 = 192;
pub const DURATION_UNORDERED: i32 = 2;
pub const DECIMAL_TEXT_MAX_BYTES: u32 = 32;
pub const DECIMAL_SCALE_SHIFT: u32 = 32;
pub const DECIMAL_SCALE_MASK: u64 = 0xff;
pub const DECIMAL_SIGN_BIT: u64 = 1 << 63;
pub const DECIMAL_COEFFICIENT_HIGH_MASK: u64 = 0xffff_ffff;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NumberResult {
    pub low: i64,
    pub high: i64,
    pub status: i32,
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

#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SegmentHeader {
    pub previous: u32,
    pub size: u32,
    pub previous_sp: u32,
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
    pub mapper_sp: u32,
    pub mapper_limit: u32,
    pub mapper_base: u32,
    pub resume_code: i32,
    pub timer: u32,
    pub group: u32,
    pub within: u32,
    pub callback: u32,
    pub argument: u32,
    pub destination: u32,
    pub entry: u32,
    pub machine_wait: u32,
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
pub struct MapperFrame {
    pub previous: u32,
    pub size: u32,
    pub base: u32,
    pub routes: u32,
    pub source: u32,
    pub target: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RouteTable {
    pub count: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Route {
    pub mapper: i32,
    pub target: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameRoot {
    pub address: u32,
    pub size: u32,
}

pub const SCRATCH_SIZE: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum KeyKind {
    Callbacks = 0,
    Bitwise = 1,
    String = 2,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CollectionKind {
    pub stride: u32,
    pub key_size: u32,
    pub value_offset: u32,
    pub value_size: u32,
    pub key_kind: u32,
    pub entry_block_size: u32,
    pub entry_key_offset: u32,
    pub entry_value_offset: u32,
}

pub const TEMPLATE_TEXT: u32 = 0;
pub const TEMPLATE_CAPTURE: u32 = 1;
pub const TEMPLATE_NO_MATCH: i64 = -1;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TemplatePieceRecord {
    pub kind: u32,
    pub text_offset: i32,
    pub length: u32,
}

pub mod search {
    pub const CONTAINS: i32 = 0;
    pub const STARTS_WITH: i32 = 1;
    pub const ENDS_WITH: i32 = 2;
}

pub mod trim {
    pub const BOTH: i32 = 0;
    pub const START: i32 = 1;
    pub const END: i32 = 2;
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InstantRecord {
    pub seconds: i64,
    pub nanosecond: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DateRecord {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub reserved: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimeRecord {
    pub nanosecond: u32,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub reserved: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DateTimeRecord {
    pub date: DateRecord,
    pub time: TimeRecord,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct YearMonthRecord {
    pub year: i32,
    pub month: u8,
    pub reserved: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MonthDayRecord {
    pub month: u8,
    pub day: u8,
    pub reserved: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DurationRecord {
    pub years: i64,
    pub months: i64,
    pub weeks: i64,
    pub days: i64,
    pub hours: i64,
    pub minutes: i64,
    pub seconds: i64,
    pub milliseconds: i64,
    pub microseconds: i64,
    pub nanoseconds: i64,
}

macro_rules! time_fields {
    ($($name:ident => $text:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(i32)]
        pub enum TimeField { $($name),+ }
        impl TimeField {
            pub const ALL: &'static [Self] = &[$(Self::$name),+];
            pub fn named(name: &str) -> Option<Self> {
                match name {
                    $($text => Some(Self::$name),)+
                    _ => None,
                }
            }
        }
    };
}
time_fields! {
    Years => "years",
    Months => "months",
    Weeks => "weeks",
    Days => "days",
    Hours => "hours",
    Minutes => "minutes",
    Seconds => "seconds",
    Milliseconds => "milliseconds",
    Microseconds => "microseconds",
    Nanoseconds => "nanoseconds",
    Sign => "sign",
    Blank => "blank",
    Year => "year",
    Month => "month",
    Day => "day",
    DayOfWeek => "day_of_week",
    DayOfYear => "day_of_year",
    WeekOfYear => "week_of_year",
    YearOfWeek => "year_of_week",
    DaysInWeek => "days_in_week",
    DaysInMonth => "days_in_month",
    DaysInYear => "days_in_year",
    MonthsInYear => "months_in_year",
    InLeapYear => "in_leap_year",
    MonthCode => "month_code",
    Hour => "hour",
    Minute => "minute",
    Second => "second",
    Millisecond => "millisecond",
    Microsecond => "microsecond",
    Nanosecond => "nanosecond",
    TimeZone => "time_zone",
    Offset => "offset",
    OffsetNanoseconds => "offset_nanoseconds",
    HoursInDay => "hours_in_day",
    EpochMilliseconds => "epoch_milliseconds",
    Id => "id",
}

macro_rules! time_operations {
    ($($name:ident),+ $(,)?) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq)]
        #[repr(i32)]
        pub enum TimeOp { $($name),+ }
        impl TimeOp { pub const ALL:&'static [Self]=&[$(Self::$name),+]; }
    };
}
time_operations! {
InstantFrom,
ZonedDateTimeFrom,
DateTimeFrom,
DateFrom,
TimeFrom,
DurationFrom,
TimeZoneFrom,
YearMonthFrom,
MonthDayFrom,
DurationYears,
DurationMonths,
DurationWeeks,
DurationDays,
DurationHours,
DurationMinutes,
DurationSeconds,
DurationMilliseconds,
DurationMicroseconds,
DurationNanoseconds,
DurationAdd,
DurationSubtract,
DurationNegated,
DurationAbs,
DateAdd,
DateSubtract,
DateUntil,
DateSince,
DateToDateTime,
DateToZonedDateTime,
DateToYearMonth,
DateToMonthDay,
TimeAdd,
TimeSubtract,
TimeUntil,
TimeSince,
DateTimeAdd,
DateTimeSubtract,
DateTimeUntil,
DateTimeSince,
DateTimeToZonedDateTime,
DateTimeToDate,
DateTimeToTime,
ZonedDateTimeAdd,
ZonedDateTimeSubtract,
ZonedDateTimeUntil,
ZonedDateTimeSince,
ZonedDateTimeToInstant,
ZonedDateTimeToDate,
ZonedDateTimeToDateTime,
ZonedDateTimeToTime,
ZonedDateTimeWithTimeZone,
ZonedDateTimeStartOfDay,
InstantAdd,
InstantSubtract,
InstantUntil,
InstantSince,
InstantToZonedDateTime,
InstantFromEpochMilliseconds,
YearMonthAdd,
YearMonthSubtract,
YearMonthUntil,
YearMonthSince,
YearMonthToDate,
MonthDayToDate,
ClockInstant,
ClockZonedDateTime,
ClockDateTime,
ClockDate,
ClockTime,
}

pub mod time_kind {
    pub const INSTANT: i32 = 0;
    pub const ZONED_DATE_TIME: i32 = 1;
    pub const DATE_TIME: i32 = 2;
    pub const DATE: i32 = 3;
    pub const TIME: i32 = 4;
    pub const YEAR_MONTH: i32 = 5;
    pub const MONTH_DAY: i32 = 6;
    pub const DURATION: i32 = 7;
    pub const TIME_ZONE: i32 = 8;
}

pub const TIME_ZONE_OFFSET: u32 = 0;
pub const TIME_ZONE_NAMED: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimeZoneRecord {
    pub kind: u32,
    pub offset_seconds: i32,
    pub name: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ZonedDateTimeRecord {
    pub instant: InstantRecord,
    pub zone: TimeZoneRecord,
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
    pub const NUMBER_RESULT_LOW: u32 = offset_of!(NumberResult, low) as u32;
    pub const NUMBER_RESULT_HIGH: u32 = offset_of!(NumberResult, high) as u32;
    pub const NUMBER_RESULT_STATUS: u32 = offset_of!(NumberResult, status) as u32;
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
        assert_eq!(size_of::<MapperFrame>(), 24);
        assert_eq!(size_of::<Route>(), 8);
        assert_eq!(size_of::<RouteTable>(), 4);
        assert_eq!(size_of::<FrameRoot>(), 8);
        assert_eq!(size_of::<TaskControlBlock>(), 112);
        assert_eq!(
            [
                task_state::NEW,
                task_state::READY,
                task_state::RUNNING,
                task_state::WAITING,
                task_state::DONE
            ],
            [0, 1, 2, 3, 4],
            "[tasks.memory.separate]"
        );
        assert_eq!(size_of::<HandlerRecord>(), 8);
        assert_eq!(size_of::<ClosureHeader>(), 8);
        assert_eq!(SEGMENT_HEADER_SIZE, 16);
        assert_eq!(STORAGE_HEADER_SIZE, 8);
        assert_eq!(MAP_HEADER_SIZE, 16);
        assert_eq!(size_of::<NumberResult>(), 24);
        assert_eq!(offset::NUMBER_RESULT_STATUS, 16);
    }

    #[test]
    fn time_records_have_the_sizes_the_layouts_promise() {
        assert_eq!(size_of::<InstantRecord>(), 16);
        assert_eq!(size_of::<DateRecord>(), 8);
        assert_eq!(size_of::<TimeRecord>(), 8);
        assert_eq!(size_of::<DateTimeRecord>(), 16);
        assert_eq!(size_of::<YearMonthRecord>(), 8);
        assert_eq!(size_of::<MonthDayRecord>(), 4);
        assert_eq!(size_of::<DurationRecord>(), 80);
        assert_eq!(size_of::<TimeZoneRecord>(), 16);
        assert_eq!(size_of::<ZonedDateTimeRecord>(), 32);
    }

    #[test]
    fn collection_and_template_records_keep_their_sizes() {
        assert_eq!(size_of::<CollectionKind>(), 32);
        assert_eq!(size_of::<TemplatePieceRecord>(), 12);
    }

    #[test]
    fn every_runtime_import_has_a_distinct_name() {
        for (index, first) in RuntimeImport::ALL.iter().enumerate() {
            for second in &RuntimeImport::ALL[index + 1..] {
                assert_ne!(first.spec().name, second.spec().name);
            }
        }
    }
}
