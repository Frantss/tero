use crate::check::types::Type;
use crate::syntax::ast::BinaryOperator;

#[derive(Debug, Clone, PartialEq)]
pub struct Module {
    pub functions: Vec<Function>,
    pub handlers: Vec<Handler>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EvidenceId(pub u32);

#[derive(Debug, Clone, PartialEq)]
pub struct Local {
    pub id: LocalId,
    pub name: String,
    pub value_type: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub name: String,
    pub evidence: EvidenceId,
    pub parameters: Vec<Local>,
    pub return_type: Type,
    pub body: Block,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Handler {
    pub name: String,
    pub evidence: EvidenceId,
    pub parameters: Vec<Local>,
    pub operations: Vec<HandlerOperation>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandlerOperation {
    pub name: String,
    pub parameters: Vec<Local>,
    pub body: Block,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub statements: Vec<Statement>,
    pub result: Atom,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Let { local: Local, value: Value },
    Check { condition: Atom },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Atom {
    Local(LocalId),
    Integer(i64),
    Text(String),
    Boolean(bool),
    Unit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Atom(Atom),
    Field {
        record: Atom,
        field: String,
    },
    Construct {
        tag: Option<String>,
        fields: Vec<(String, Atom)>,
    },
    HasTag {
        value: Atom,
        tag: String,
    },
    Binary {
        operator: BinaryOperator,
        left: Atom,
        right: Atom,
    },
    Interpolate {
        parts: Vec<InterpolationPart>,
    },
    Call {
        function: String,
        evidence: EvidenceId,
        arguments: Vec<Atom>,
    },
    Perform {
        evidence: EvidenceId,
        effect: String,
        operation: String,
        arguments: Vec<Atom>,
    },
    Provide {
        evidence: EvidenceId,
        effect: String,
        handler: HandlerReference,
        arguments: Vec<Atom>,
        inner_evidence: EvidenceId,
        body: Block,
    },
    Abort {
        value: Atom,
    },
    Match {
        arms: Vec<Block>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum HandlerReference {
    Declared(String),
    Builtin(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum InterpolationPart {
    Literal(String),
    Integer(Atom),
    Text(Atom),
    Boolean(Atom),
}
