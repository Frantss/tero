#[cfg(any(test, feature = "test-support"))]
pub mod work {
    use std::cell::Cell;

    thread_local! {
        pub(crate) static ANALYSIS: Cell<usize> = const {Cell::new(0)};
        pub(crate) static VALIDATION: Cell<usize> = const {Cell::new(0)};
    }

    pub fn take() -> [usize; 2] {
        [ANALYSIS.replace(0), VALIDATION.replace(0)]
    }
}

macro_rules! work {
    ($pass:ident, $count:expr) => {
        #[cfg(any(test, feature = "test-support"))]
        crate::work::$pass.set(crate::work::$pass.get() + $count);
    };
}

mod analysis;
mod print;
mod validate;

#[cfg(test)]
mod analysis_tests;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod validate_tests;

pub use analysis::{
    assign_tail_groups, finalize_ownership, is_scalar_type, mode_fits, recompute_last_use, rederive,
};
pub use print::print_program;
pub use validate::validate;

#[cfg(feature = "test-support")]
pub fn assert_ownership_predicates_agree(program: &Program) {
    let properties = analysis::Properties::new(&program.types);
    let scalars: Vec<_> = (0..program.types.len())
        .map(|i| validate::scalar(program, TypeId(i as u32)))
        .collect();
    for (index, definition) in program.types.iter().enumerate() {
        let id = TypeId(index as u32);
        assert_eq!(
            analysis::is_scalar_type(&program.types, id),
            validate::scalar(program, id),
            "scalar: {definition:?}"
        );
        assert_eq!(
            properties.flat(id),
            validate::flat(program, id, &scalars),
            "flat: {definition:?}"
        );
    }
}

use tero_base::{Decimal, Span, TimeValue, Value};
use tero_library::{HostCapability, IntrinsicFunction};
use tero_rules::RuleId;

macro_rules! ids {
    ($($name:ident),*) => {
        $(
            #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
            pub struct $name(pub u32);
        )*
    };
}

ids!(
    TypeId,
    CapabilityId,
    FunctionId,
    HandlerId,
    MachineId,
    ConstantId,
    LocalId,
    RegionId,
    SuiteId
);

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub types: Vec<TypeDef>,
    /// `(brand, inner)`: a brand has its own type, laid out like its inner type, so a report can name it.
    pub brands: Vec<(TypeId, TypeId)>,
    pub capabilities: Vec<Capability>,
    pub functions: Vec<Function>,
    pub handlers: Vec<Handler>,
    pub machines: Vec<Machine>,
    pub constants: Vec<Constant>,
    pub entry: FunctionId,
    pub tests: Vec<TestEntry>,
    pub suites: Vec<SuiteDef>,
    pub undecided: Vec<UndecidedUse>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TestEntry {
    pub name: String,
    pub integration: bool,
    pub function: FunctionId,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SuiteDef {
    pub name: String,
    pub params: Vec<TypeId>,
    pub needs: Vec<CapabilityId>,
    pub cases: Vec<SuiteCase>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SuiteCase {
    pub name: String,
    pub function: FunctionId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UndecidedUse {
    pub rule: RuleId,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeDef {
    pub name: String,
    pub kind: TypeKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeKind {
    Bool,
    Int,
    Float,
    Decimal,
    String,
    Unit,
    Never,
    Time(TimeKind),
    Record { fields: Vec<FieldDef> },
    Sum { variants: Vec<VariantDef> },
    Union { members: Vec<TypeId> },
    Array(TypeId),
    Map(TypeId, TypeId),
    Set(TypeId),
    Function { params: Vec<TypeId>, result: TypeId },
    Address(MachineId),
}

pub fn time_kind_fields(kind: TimeKind) -> &'static [tero_library::TimeField] {
    use tero_library::IntrinsicType;
    tero_library::time_fields(match kind {
        TimeKind::Instant => IntrinsicType::Instant,
        TimeKind::ZonedDateTime => IntrinsicType::ZonedDateTime,
        TimeKind::DateTime => IntrinsicType::DateTime,
        TimeKind::Date => IntrinsicType::Date,
        TimeKind::Time => IntrinsicType::Time,
        TimeKind::YearMonth => IntrinsicType::YearMonth,
        TimeKind::MonthDay => IntrinsicType::MonthDay,
        TimeKind::Duration => IntrinsicType::Duration,
        TimeKind::TimeZone => IntrinsicType::TimeZone,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeKind {
    Instant,
    ZonedDateTime,
    DateTime,
    Date,
    Time,
    YearMonth,
    MonthDay,
    Duration,
    TimeZone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldDef {
    pub name: String,
    pub ty: TypeId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VariantDef {
    pub name: String,
    pub fields: Vec<FieldDef>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Capability {
    pub name: String,
    pub tag: Option<String>,
    pub host: Option<HostCapability>,
    pub operations: Vec<OperationSig>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OperationSig {
    pub name: String,
    pub declaration_index: u32,
    pub type_args: Vec<TypeId>,
    pub implicit_evidence: Vec<CapabilityId>,
    pub params: Vec<TypeId>,
    pub result: TypeId,
    pub fails: Vec<TypeId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Handler {
    pub name: String,
    pub capability: CapabilityId,
    pub kind: HandlerKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HandlerKind {
    Defined {
        setup: FunctionId,
        environment: TypeId,
        operations: Vec<FunctionId>,
        cleanup: Option<FunctionId>,
    },
    Host(HostCapability),
    MachineRun(MachineId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub name: String,
    pub instance: InstanceKey,
    pub kind: FunctionKind,
    pub span: Span,
    pub params: Vec<LocalId>,
    pub captures: Vec<LocalId>,
    pub evidence: Vec<CapabilityId>,
    pub result: TypeId,
    pub fails: Vec<TypeId>,
    pub suspends: bool,
    pub tail_group: Option<u32>,
    pub locals: Vec<LocalDecl>,
    pub body: Block,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InstanceKey {
    pub source: String,
    pub definition: Option<u32>,
    pub type_args: Vec<TypeId>,
    pub callback_suspends: Vec<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunctionKind {
    Entry,
    Declared,
    FunctionValue,
    Test,
    SuiteCase,
    HandlerSetup(HandlerId),
    Operation {
        handler: HandlerId,
        slot: u32,
    },
    Cleanup(HandlerId),
    MachineInitial(MachineId),
    MachineOnEvent {
        machine: MachineId,
        state: u32,
    },
    MachineTimerDuration {
        machine: MachineId,
        state: u32,
        timer: u32,
    },
    MachineTimerOutcome {
        machine: MachineId,
        state: u32,
        timer: u32,
    },
    MachineWorkStart {
        machine: MachineId,
        state: u32,
    },
    MachineWorkOutcome {
        machine: MachineId,
        state: u32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocalDecl {
    pub name: String,
    pub ty: TypeId,
    pub ownership: Ownership,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ownership {
    Scalar,
    Borrowed,
    Owned,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub scope: ScopeKind,
    pub statements: Vec<Stmt>,
    pub end: BlockEnd,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeKind {
    Source,
    Synthetic,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Let {
        local: LocalId,
        value: Expr,
        span: Span,
    },
    Do {
        value: Expr,
        span: Span,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum BlockEnd {
    Yield(Box<Expr>),
    TailCall(Box<TailCall>),
    Fail {
        value: Operand,
        failure: TypeId,
        exit: FailExit,
        span: Span,
    },
    Unreachable(Span),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Operand {
    Local { local: LocalId, last_use: bool },
    Literal(Literal),
    Constant(ConstantId),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Literal {
    Bool(bool),
    Int(i64),
    Float(f64),
    Decimal(Decimal),
    String(String),
    Unit,
    Time(TimeValue),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Operand(Operand),
    Prim {
        op: PrimOp,
        args: Vec<Operand>,
        defect: Option<DefectSite>,
    },
    Record {
        ty: TypeId,
        fields: Vec<Operand>,
    },
    Variant {
        ty: TypeId,
        variant: u32,
        fields: Vec<Operand>,
    },
    InjectUnion {
        ty: TypeId,
        member: u32,
        value: Operand,
    },
    Field {
        value: Operand,
        ty: TypeId,
        field: u32,
    },
    VariantField {
        value: Operand,
        ty: TypeId,
        variant: u32,
        field: u32,
    },
    TimeField {
        value: Operand,
        ty: TypeId,
        field: u32,
    },
    UnionMember {
        value: Operand,
        ty: TypeId,
        member: u32,
    },
    ArrayItem {
        value: Operand,
        ty: TypeId,
        index: ArrayIndex,
    },
    ArraySlice {
        value: Operand,
        ty: TypeId,
        skip_front: u32,
        skip_back: u32,
    },
    MatchTemplate {
        value: Operand,
        pieces: Vec<TemplatePiece>,
        result: TypeId,
    },
    Array {
        ty: TypeId,
        items: Vec<Element>,
    },
    Grow {
        op: GrowOp,
        ty: TypeId,
        base: Operand,
        args: Vec<Operand>,
        consumes: bool,
    },
    RecordUpdate {
        ty: TypeId,
        base: Operand,
        fields: Vec<(u32, Operand)>,
        consumes: bool,
    },
    Map {
        ty: TypeId,
        entries: Vec<(Operand, Operand)>,
    },
    Set {
        ty: TypeId,
        items: Vec<Operand>,
    },
    Interpolate {
        parts: Vec<TextPart>,
    },
    Closure {
        function: FunctionId,
        captures: Vec<Operand>,
        evidence: Vec<EvidenceRef>,
    },
    Call(Call),
    Switch(Switch),
    If {
        condition: Operand,
        then: Block,
        otherwise: Block,
        result: TypeId,
    },
    Block(Block),
    With(With),
    Catch(Catch),
    Check {
        suite: SuiteId,
        args: Vec<Operand>,
        evidence: Vec<EvidenceRef>,
        span: Span,
    },
    Undecided {
        rule: RuleId,
        span: Span,
        operation: Box<Expr>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrowOp {
    Append,
    Prepend,
    Concat,
    MapInsert,
    SetInsert,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrayIndex {
    FromFront(u32),
    FromBack(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TemplatePiece {
    Text(String),
    Capture,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Element {
    Item(Operand),
    Spread(Operand),
}

#[derive(Clone, Debug, PartialEq)]
pub enum TextPart {
    Text(String),
    Value { value: Operand, ty: TypeId },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimOp {
    IntAdd,
    IntSubtract,
    IntMultiply,
    IntDivide,
    IntNegate,
    FloatAdd,
    FloatSubtract,
    FloatMultiply,
    FloatDivide,
    FloatNegate,
    DecimalAdd,
    DecimalSubtract,
    DecimalMultiply,
    DecimalDivide,
    DecimalNegate,
    Not,
    Equal(TypeId),
    NotEqual(TypeId),
    Less(TypeId),
    LessEqual(TypeId),
    Greater(TypeId),
    GreaterEqual(TypeId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefectSite {
    pub rule: RuleId,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub callee: Callee,
    pub args: Vec<Operand>,
    pub evidence: Vec<EvidenceRef>,
    pub type_args: Vec<TypeId>,
    pub result: TypeId,
    pub on_failure: Vec<FailRoute>,
    pub suspends: bool,
    pub defects: Vec<RuleId>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TailCall {
    pub call: Call,
    pub arg_modes: Vec<ArgMode>,
    pub frontiers: Vec<Frontier>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Frontier {
    #[default]
    Whole,
    Clean,
    Appended(LocalId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgMode {
    Scalar,
    Borrowed,
    OwnedPassThrough,
    Fresh,
    Reuses(LocalId),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Callee {
    Function(FunctionId),
    Intrinsic(IntrinsicFunction),
    Closure(Operand),
    Operation {
        capability: CapabilityId,
        operation: u32,
        handler: EvidenceRef,
    },
    Machine {
        machine: MachineId,
        operation: MachineOperation,
        handler: EvidenceRef,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MachineOperation {
    Start,
    Send,
    Wait,
    Snapshot,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvidenceRef {
    Param(u32),
    Installed(RegionId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FailRoute {
    pub failure: TypeId,
    pub action: FailAction,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FailAction {
    Exit(FailExit),
    Map {
        mapper: FunctionId,
        captures: Vec<Operand>,
        evidence: Vec<EvidenceRef>,
        mapped: TypeId,
        exit: FailExit,
        suspends: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailExit {
    Function,
    Catch(RegionId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Switch {
    pub on: Operand,
    pub on_type: TypeId,
    pub cases: Vec<Case>,
    pub default: Option<Block>,
    pub result: TypeId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub test: CaseTest,
    pub body: Block,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CaseTest {
    Bool(bool),
    Variant(u32),
    UnionMember(u32),
    IntRange { low: i64, high: i64 },
    String(String),
    ArrayLength { length: u32, or_more: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct With {
    pub region: RegionId,
    pub handler: HandlerId,
    pub args: Vec<Operand>,
    pub evidence: Vec<EvidenceRef>,
    pub setup_failure: Vec<FailRoute>,
    pub suspends: bool,
    pub body: Block,
    pub result: TypeId,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Catch {
    pub region: RegionId,
    pub body: Block,
    pub handled: Vec<TypeId>,
    pub error: TypeId,
    pub result: TypeId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Constant {
    pub name: String,
    pub ty: TypeId,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub name: String,
    pub capability: CapabilityId,
    pub parameters: TypeId,
    pub context: TypeId,
    pub event: TypeId,
    pub rejection: TypeId,
    pub outcome: TypeId,
    pub evidence: Vec<CapabilityId>,
    pub initial: Option<FunctionId>,
    pub start: u32,
    pub states: Vec<MachineState>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MachineState {
    pub name: String,
    pub fields: TypeId,
    pub is_final: bool,
    pub on_event: Option<FunctionId>,
    pub timers: Vec<Timer>,
    pub work: Option<Work>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Timer {
    pub duration: FunctionId,
    pub outcome: FunctionId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Work {
    pub start: FunctionId,
    pub outcome: FunctionId,
}

impl Program {
    pub fn finalize(&mut self) {
        fill_defects(self);
        finalize_ownership(&mut self.functions, &self.types, &self.constants);
    }

    pub fn function(&self, id: FunctionId) -> &Function {
        &self.functions[id.0 as usize]
    }

    pub fn type_def(&self, id: TypeId) -> &TypeDef {
        &self.types[id.0 as usize]
    }

    pub fn handler(&self, id: HandlerId) -> &Handler {
        &self.handlers[id.0 as usize]
    }

    pub fn dump(&self) -> String {
        print_program(self)
    }
}

pub const UNIVERSAL_DEFECTS: [RuleId; 2] = [
    tero_rules::memory::defect::MEMORY,
    tero_rules::functions::recursion::STACK,
];

pub fn host_operation_waits(capability: HostCapability, operation: &str) -> bool {
    match capability {
        HostCapability::Console => operation == "read_line",
        HostCapability::Clock => operation == "wait",
        HostCapability::Tasks | HostCapability::Fs | HostCapability::Http | HostCapability::Net => {
            true
        }
        HostCapability::Args | HostCapability::Env | HostCapability::Random => false,
    }
}

fn fill_defects(program: &mut Program) {
    let capabilities = program.capabilities.clone();
    for function in program.functions.iter_mut() {
        struct Fill<'c> {
            capabilities: &'c [Capability],
        }
        impl Fill<'_> {
            fn call(&self, call: &mut Call) {
                match &call.callee {
                    Callee::Operation { capability, .. } => {
                        call.defects = self.capabilities[capability.0 as usize]
                            .host
                            .map(|host| tero_library::host_defects(host).to_vec())
                            .unwrap_or_default();
                    }
                    Callee::Intrinsic(function) => {
                        call.defects = tero_library::INTRINSICS
                            .iter()
                            .find(|entry| {
                                entry.intrinsic == tero_library::Intrinsic::Function(*function)
                            })
                            .map(|entry| entry.defects.to_vec())
                            .unwrap_or_default();
                    }
                    _ => call.defects.clear(),
                }
            }
        }
        let fill = Fill {
            capabilities: &capabilities,
        };
        analysis::for_each_call(&mut function.body, &mut |call| fill.call(call));
    }
}

#[cfg(test)]
mod host_table_tests {
    use super::*;

    #[test]
    fn only_waiting_host_operations_suspend() {
        assert!(host_operation_waits(HostCapability::Clock, "wait"));
        assert!(!host_operation_waits(HostCapability::Clock, "instant"));
        assert!(!host_operation_waits(HostCapability::Console, "print"));
        assert!(host_operation_waits(HostCapability::Console, "read_line"));
        assert!(host_operation_waits(HostCapability::Tasks, "within"));
        assert!(!host_operation_waits(HostCapability::Random, "int"));
    }
}
