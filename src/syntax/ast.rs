use crate::span::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

#[derive(Debug, Clone, PartialEq)]
pub struct Identifier {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub file: String,
    pub imports: Vec<Import>,
    pub declarations: Vec<Declaration>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    pub library: String,
    pub library_span: Span,
    pub names: Vec<Identifier>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Declaration {
    Type(TypeDeclaration),
    Effect(EffectDeclaration),
    Handler(HandlerDeclaration),
    Function(FunctionDeclaration),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeDeclaration {
    pub name: Identifier,
    pub definition: TypeDefinition,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeDefinition {
    Record(Vec<FieldDeclaration>),
    Sum(Vec<VariantDeclaration>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldDeclaration {
    pub name: Identifier,
    pub field_type: TypeExpression,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariantDeclaration {
    pub name: Identifier,
    pub fields: Vec<FieldDeclaration>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeExpression {
    pub name: Identifier,
    pub arguments: Vec<TypeExpression>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectReference {
    pub name: Identifier,
    pub arguments: Vec<TypeExpression>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectDeclaration {
    pub name: Identifier,
    pub operations: Vec<OperationDeclaration>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OperationDeclaration {
    pub name: Identifier,
    pub parameters: Vec<Parameter>,
    pub return_type: TypeExpression,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub id: NodeId,
    pub name: Identifier,
    pub parameter_type: TypeExpression,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandlerDeclaration {
    pub name: Identifier,
    pub parameters: Vec<Parameter>,
    pub needs: Vec<EffectReference>,
    pub effect: EffectReference,
    pub operations: Vec<OperationHandler>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OperationHandler {
    pub name: Identifier,
    pub parameters: Vec<Binder>,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Binder {
    pub id: NodeId,
    pub name: Identifier,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDeclaration {
    pub name: Identifier,
    pub parameters: Vec<Parameter>,
    pub needs: Vec<EffectReference>,
    pub return_type: TypeExpression,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub statements: Vec<Statement>,
    pub result: Box<Expression>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Let(LetStatement),
    Provide(ProvideStatement),
    Expression(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub struct LetStatement {
    pub id: NodeId,
    pub name: Identifier,
    pub value: Expression,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProvideStatement {
    pub id: NodeId,
    pub handler: Identifier,
    pub type_arguments: Vec<TypeExpression>,
    pub arguments: Vec<Expression>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    pub id: NodeId,
    pub kind: ExpressionKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionKind {
    Integer(i64),
    Text(Vec<TextPart>),
    Boolean(bool),
    Unit,
    Name(String),
    Field {
        record: Box<Expression>,
        field: Identifier,
    },
    Call {
        callee: Callee,
        arguments: Vec<Expression>,
    },
    Construct {
        constructor: Identifier,
        fields: Vec<FieldInitializer>,
    },
    Binary {
        operator: BinaryOperator,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    Pipe {
        head: Box<Expression>,
        steps: Vec<PipeStep>,
    },
    Match {
        scrutinee: Box<Expression>,
        arms: Vec<MatchArm>,
    },
    Block(Block),
    Abort(Box<Expression>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum TextPart {
    Literal(String),
    Interpolation(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Callee {
    Function(Identifier),
    Operation {
        effect: Identifier,
        operation: Identifier,
    },
    Constructor(Identifier),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PipeStep {
    pub id: NodeId,
    pub callee: Callee,
    pub arguments: Vec<Expression>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldInitializer {
    pub name: Identifier,
    pub value: Expression,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinaryOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Equal,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub guard: Option<Expression>,
    pub body: Expression,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    pub id: NodeId,
    pub kind: PatternKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PatternKind {
    Wildcard,
    Binding(String),
    Integer(i64),
    Text(String),
    Boolean(bool),
    Unit,
    Constructor {
        constructor: Identifier,
        fields: Vec<FieldPattern>,
        rest: bool,
    },
    Positional {
        constructor: Identifier,
        argument: Box<Pattern>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldPattern {
    pub name: Identifier,
    pub pattern: Pattern,
}
