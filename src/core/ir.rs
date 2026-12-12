use crate::check::types::Type;

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub functions: Vec<Function>,
    pub handlers: Vec<Handler>,
    pub machines: Vec<Machine>,
    pub entry: FunctionId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FunctionId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HandlerId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MachineId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalId(pub u32);

#[derive(Debug, Clone, PartialEq)]
pub struct Local {
    pub id: LocalId,
    pub name: String,
    pub value_type: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub id: FunctionId,
    pub name: String,
    pub waits: bool,
    pub evidence: Option<Local>,
    pub witnesses: Vec<Local>,
    pub parameters: Vec<Local>,
    pub body: Block,
    pub loops: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lambda {
    pub waits: bool,
    pub evidence: Option<Local>,
    pub parameters: Vec<Local>,
    pub captures: Vec<LocalId>,
    pub body: Block,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Handler {
    pub id: HandlerId,
    pub name: String,
    pub evidence: Local,
    pub marker: Option<Local>,
    pub witnesses: Vec<Local>,
    pub parameters: Vec<Local>,
    pub setup: Vec<Statement>,
    pub operations: Vec<Operation>,
    pub finally: Option<Block>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    pub name: String,
    pub parameters: Vec<Local>,
    pub body: Block,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Machine {
    pub id: MachineId,
    pub name: String,
    pub evidence: Local,
    pub witnesses: Vec<Local>,
    pub parameters: Vec<Local>,
    pub initial: Block,
    pub state: Local,
    pub event: Local,
    pub transition: Block,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub statements: Vec<Statement>,
    pub result: Atom,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Let { local: Local, value: Value },
    Run { value: Value },
    Check { condition: Atom },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Atom {
    Local(LocalId),
    Int(String),
    Float(String),
    Decimal { coefficient: String, exponent: i64 },
    String(String),
    Bool(bool),
    Unit,
    Function(FunctionId),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Atom(Atom),
    Field {
        record: Atom,
        field: String,
    },
    Record {
        fields: Vec<(String, Atom)>,
    },
    Variant {
        tag: u32,
        fields: Vec<(String, Atom)>,
    },
    Array {
        elements: Vec<Element>,
    },
    Map {
        parts: Vec<MapPart>,
    },
    Set {
        elements: Vec<Element>,
    },
    ArrayLength {
        array: Atom,
    },
    ArrayElement {
        array: Atom,
        index: u32,
    },
    ArrayRest {
        array: Atom,
        from: u32,
    },
    HasTag {
        value: Atom,
        tag: u32,
    },
    Unary {
        operator: UnaryOperator,
        operand: Atom,
    },
    Binary {
        operator: BinaryOperator,
        left: Atom,
        right: Atom,
    },
    And {
        left: Atom,
        right: Block,
    },
    Or {
        left: Atom,
        right: Block,
    },
    Interpolate {
        parts: Vec<InterpolationPart>,
    },
    Call {
        callee: Callee,
        evidence: Option<LocalId>,
        witnesses: Vec<Witness>,
        arguments: Vec<Atom>,
    },
    Perform {
        evidence: LocalId,
        key: Key,
        operation: String,
        passes_evidence: bool,
        witnesses: Vec<Witness>,
        arguments: Vec<Atom>,
    },
    Provide {
        evidence: Option<LocalId>,
        handler: HandlerApplication,
        inner_evidence: Local,
        available: Option<Vec<Key>>,
        body: Block,
    },
    Abort {
        marker: LocalId,
        value: Atom,
    },
    Match {
        arms: Vec<Block>,
    },
    Lambda(Box<Lambda>),
    Then {
        state: Atom,
        action: Atom,
    },
    Restart {
        arguments: Vec<Atom>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Callee {
    Function(FunctionId),
    Native { name: String, waits: bool },
    Value(Atom),
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandlerApplication {
    pub handler: HandlerReference,
    pub key: Key,
    pub witnesses: Vec<Witness>,
    pub arguments: Vec<Atom>,
    pub aborts: bool,
    pub has_finally: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HandlerReference {
    Declared(HandlerId),
    Native(String),
    Machine(MachineId),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    pub parts: Vec<KeyPart>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum KeyPart {
    Text(String),
    TypeName(LocalId),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Witness {
    TypeName(Key),
    Printer(Printer),
    Comparator(Comparator),
    Number(Numeric),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Printer {
    Int,
    Float,
    Decimal,
    String,
    Bool,
    Unit,
    Function(FunctionId),
    Local(LocalId),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Comparator {
    Int,
    Float,
    Decimal,
    String,
    Descending(Box<Comparator>),
    Fields(Vec<(String, Comparator)>),
    Local(LocalId),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Numeric {
    Int,
    Float,
    Decimal,
    Local(LocalId),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Element {
    Item(Atom),
    Spread(Atom),
}

#[derive(Debug, Clone, PartialEq)]
pub enum MapPart {
    Entry(Atom, Atom),
    Spread(Atom),
}

#[derive(Debug, Clone, PartialEq)]
pub enum InterpolationPart {
    Literal(String),
    Value { value: Atom, printer: Printer },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnaryOperator {
    IntNegate,
    FloatNegate,
    DecimalNegate,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinaryOperator {
    IntAdd,
    IntSubtract,
    IntMultiply,
    IntDivide,
    FloatAdd,
    FloatSubtract,
    FloatMultiply,
    FloatDivide,
    DecimalAdd,
    DecimalSubtract,
    DecimalMultiply,
    DecimalDivide,
    Compare(Comparison, Ordering),
    Equal(Equality),
    NotEqual(Equality),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Comparison {
    Primitive,
    Decimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ordering {
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Equality {
    Primitive,
    Decimal,
    Tag,
    Structural,
}
