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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IntrinsicFunction {
    IntAbs,
    IntToString,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostCapability {
    Console,
    Clock,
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
}

const fn entry(module: StdModule, key: &'static str, intrinsic: Intrinsic) -> IntrinsicEntry {
    IntrinsicEntry {
        module,
        key,
        intrinsic,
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
    entry(Prelude, "Int.abs", Function(Fun::IntAbs)),
    entry(Prelude, "Int.to_string", Function(Fun::IntToString)),
    entry(HostModule, "native_console", NativeHandler(Host::Console)),
];

pub fn intrinsic(module: StdModule, key: &str) -> Option<Intrinsic> {
    INTRINSICS
        .iter()
        .find(|entry| entry.module == module && entry.key == key)
        .map(|entry| entry.intrinsic)
}
