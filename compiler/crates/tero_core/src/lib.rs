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
    RegionId
);

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub types: Vec<TypeDef>,
    pub capabilities: Vec<Capability>,
    pub functions: Vec<Function>,
    pub handlers: Vec<Handler>,
    pub machines: Vec<Machine>,
    pub constants: Vec<Constant>,
    pub entry: FunctionId,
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
    pub operations: Vec<OperationSig>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OperationSig {
    pub name: String,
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
    pub kind: FunctionKind,
    pub span: Span,
    pub params: Vec<LocalId>,
    pub captures: Vec<LocalId>,
    pub evidence: Vec<CapabilityId>,
    pub result: TypeId,
    pub fails: Vec<TypeId>,
    pub suspends: bool,
    pub locals: Vec<LocalDecl>,
    pub body: Block,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunctionKind {
    Entry,
    Declared,
    FunctionValue,
    HandlerSetup(HandlerId),
    Operation { handler: HandlerId, index: u32 },
    Cleanup(HandlerId),
    MachineInitial(MachineId),
    MachineStep(MachineId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocalDecl {
    pub name: String,
    pub ty: TypeId,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub statements: Vec<Stmt>,
    pub end: BlockEnd,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Let { local: LocalId, value: Expr },
    Do(Expr),
}

#[derive(Clone, Debug, PartialEq)]
pub enum BlockEnd {
    Yield(Box<Expr>),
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
    Local(LocalId),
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
    UnionMember {
        value: Operand,
        ty: TypeId,
        member: u32,
    },
    Array {
        ty: TypeId,
        items: Vec<Element>,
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
    pub result: TypeId,
    pub on_failure: Vec<FailRoute>,
    pub suspends: bool,
    pub tail: bool,
    pub span: Span,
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
        mapper: Operand,
        mapped: TypeId,
        exit: FailExit,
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
    pub params: Vec<TypeId>,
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
    pub fn function(&self, id: FunctionId) -> &Function {
        &self.functions[id.0 as usize]
    }

    pub fn type_def(&self, id: TypeId) -> &TypeDef {
        &self.types[id.0 as usize]
    }

    pub fn dump(&self) -> String {
        format!("{self:#?}")
    }
}
