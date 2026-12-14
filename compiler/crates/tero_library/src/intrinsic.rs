use tero_rules::RuleId;

use crate::StdModule;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Intrinsic {
    Type(IntrinsicType),
    Function(IntrinsicFunction),
    NativeHandler(HostCapability),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IntrinsicType {
    Bool,
    Int,
    Float,
    Decimal,
    String,
    Unit,
    Never,
    Array,
    Map,
    Set,
    NonZero,
    Instant,
    ZonedDateTime,
    DateTime,
    Date,
    Time,
    YearMonth,
    MonthDay,
    Duration,
    TimeZone,
    Machine,
    Address,
    Snapshot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IntrinsicFunction {
    IntAbs,
    IntToString,
    MatchTemplate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostCapability {
    Console,
    Clock,
    Tasks,
    Args,
    Env,
    Fs,
    Http,
    Net,
    Random,
}

pub struct IntrinsicEntry {
    pub module: StdModule,
    pub key: &'static str,
    pub intrinsic: Intrinsic,
    pub defects: &'static [RuleId],
}

const fn entry(module: StdModule, key: &'static str, intrinsic: Intrinsic) -> IntrinsicEntry {
    IntrinsicEntry {
        module,
        key,
        intrinsic,
        defects: &[],
    }
}

const fn checked(
    module: StdModule,
    key: &'static str,
    intrinsic: Intrinsic,
    defects: &'static [RuleId],
) -> IntrinsicEntry {
    IntrinsicEntry {
        module,
        key,
        intrinsic,
        defects,
    }
}

use HostCapability as Host;
use Intrinsic::{Function, NativeHandler, Type};
use IntrinsicFunction as Fun;
use IntrinsicType as Ty;
use StdModule::{Host as HostModule, Prelude};

pub static INTRINSICS: &[IntrinsicEntry] = &[
    entry(Prelude, "Bool", Type(Ty::Bool)),
    entry(Prelude, "Int", Type(Ty::Int)),
    entry(Prelude, "Float", Type(Ty::Float)),
    entry(Prelude, "Decimal", Type(Ty::Decimal)),
    entry(Prelude, "String", Type(Ty::String)),
    entry(Prelude, "Unit", Type(Ty::Unit)),
    entry(Prelude, "Never", Type(Ty::Never)),
    entry(Prelude, "Array", Type(Ty::Array)),
    entry(Prelude, "Map", Type(Ty::Map)),
    entry(Prelude, "Set", Type(Ty::Set)),
    entry(Prelude, "NonZero", Type(Ty::NonZero)),
    entry(Prelude, "Instant", Type(Ty::Instant)),
    entry(Prelude, "ZonedDateTime", Type(Ty::ZonedDateTime)),
    entry(Prelude, "DateTime", Type(Ty::DateTime)),
    entry(Prelude, "Date", Type(Ty::Date)),
    entry(Prelude, "Time", Type(Ty::Time)),
    entry(Prelude, "YearMonth", Type(Ty::YearMonth)),
    entry(Prelude, "MonthDay", Type(Ty::MonthDay)),
    entry(Prelude, "Duration", Type(Ty::Duration)),
    entry(Prelude, "TimeZone", Type(Ty::TimeZone)),
    entry(Prelude, "Machine", Type(Ty::Machine)),
    entry(Prelude, "Address", Type(Ty::Address)),
    entry(Prelude, "Snapshot", Type(Ty::Snapshot)),
    checked(
        Prelude,
        "Int.abs",
        Function(Fun::IntAbs),
        &[tero_rules::prelude::int::DEFECTS],
    ),
    entry(Prelude, "Int.to_string", Function(Fun::IntToString)),
    entry(HostModule, "native_console", NativeHandler(Host::Console)),
    entry(HostModule, "native_tasks", NativeHandler(Host::Tasks)),
];

pub fn intrinsic_entry(module: StdModule, key: &str) -> Option<&'static IntrinsicEntry> {
    INTRINSICS
        .iter()
        .find(|entry| entry.module == module && entry.key == key)
}

pub fn intrinsic(module: StdModule, key: &str) -> Option<Intrinsic> {
    intrinsic_entry(module, key).map(|entry| entry.intrinsic)
}

pub fn host_defects(capability: HostCapability) -> &'static [RuleId] {
    match capability {
        HostCapability::Console => &[tero_rules::host::console::NO_FAIL],
        HostCapability::Tasks => &[tero_rules::tasks::limit::BELOW_ONE],
        _ => &[],
    }
}
