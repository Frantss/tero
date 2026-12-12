use crate::source::FileId;
use crate::span::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

#[derive(Debug, Clone, PartialEq)]
pub struct Identifier {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct File {
    pub id: FileId,
    pub items: Vec<Item>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Import(Import),
    Layer(LayerDeclaration),
    Layers(LayersDeclaration),
    Export(ExportDeclaration),
    Type(TypeDeclaration),
    TypeAlias(TypeAliasDeclaration),
    Effect(EffectDeclaration),
    Function(FunctionDeclaration),
    Handler(HandlerDeclaration),
    HandlerGroup(HandlerGroupDeclaration),
    Machine(MachineDeclaration),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    pub path: String,
    pub path_span: Span,
    pub names: Vec<ImportName>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportName {
    pub name: Identifier,
    pub alias: Option<Identifier>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayerDeclaration {
    pub name: Identifier,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayersDeclaration {
    pub names: Vec<Identifier>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExportDeclaration {
    pub names: Vec<QualifiedName>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QualifiedName {
    pub namespace: Option<Identifier>,
    pub name: Identifier,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeParameter {
    pub id: NodeId,
    pub name: Identifier,
    pub constraint: Option<ConstraintExpression>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConstraintExpression {
    Named(Identifier),
    Shape(Vec<FieldDeclaration>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeDeclaration {
    pub id: NodeId,
    pub name: Identifier,
    pub type_parameters: Vec<TypeParameter>,
    pub definition: TypeDefinition,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeDefinition {
    Record(Vec<FieldDeclaration>),
    Sum(Vec<VariantDeclaration>),
    Brand(TypeExpression),
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldDeclaration {
    pub name: Identifier,
    pub field_type: TypeExpression,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariantDeclaration {
    pub id: NodeId,
    pub name: Identifier,
    pub payload: VariantPayload,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VariantPayload {
    None,
    Positional(TypeExpression),
    Fields(Vec<FieldDeclaration>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeAliasDeclaration {
    pub id: NodeId,
    pub name: Identifier,
    pub target: AliasTarget,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AliasTarget {
    Effects(Vec<EffectReference>),
    Function(FunctionTypeExpression),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeExpression {
    pub kind: TypeExpressionKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeExpressionKind {
    Named {
        name: Identifier,
        arguments: Vec<TypeArgumentExpression>,
    },
    Function(FunctionTypeExpression),
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeArgumentExpression {
    Type(TypeExpression),
    Effects(Vec<EffectReference>, Span),
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionTypeExpression {
    pub parameters: Vec<TypeExpression>,
    pub needs: Option<Needs>,
    pub result: Box<TypeExpression>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectReference {
    pub name: Identifier,
    pub arguments: Vec<TypeArgumentExpression>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Needs {
    pub effects: Vec<EffectReference>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectDeclaration {
    pub id: NodeId,
    pub name: Identifier,
    pub type_parameters: Vec<TypeParameter>,
    pub operations: Vec<OperationDeclaration>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OperationDeclaration {
    pub id: NodeId,
    pub name: Identifier,
    pub type_parameters: Vec<TypeParameter>,
    pub parameters: Vec<Parameter>,
    pub needs: Option<Needs>,
    pub result: TypeExpression,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub id: NodeId,
    pub pattern: Pattern,
    pub parameter_type: TypeExpression,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDeclaration {
    pub id: NodeId,
    pub name: QualifiedName,
    pub type_parameters: Vec<TypeParameter>,
    pub parameters: Vec<Parameter>,
    pub needs: Option<Needs>,
    pub result: TypeExpression,
    pub body: Option<Block>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandlerDeclaration {
    pub id: NodeId,
    pub name: Identifier,
    pub type_parameters: Vec<TypeParameter>,
    pub parameters: Vec<Parameter>,
    pub needs: Option<Needs>,
    pub effect: EffectReference,
    pub body: Option<HandlerBody>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandlerBody {
    pub setup: Vec<LetStatement>,
    pub operations: Vec<OperationImplementation>,
    pub finally: Option<FinallyBlock>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OperationImplementation {
    pub id: NodeId,
    pub name: Identifier,
    pub parameters: Vec<Pattern>,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FinallyBlock {
    pub id: NodeId,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandlerGroupDeclaration {
    pub id: NodeId,
    pub name: Identifier,
    pub parameters: Vec<Parameter>,
    pub handlers: Vec<HandlerApplication>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandlerApplication {
    pub id: NodeId,
    pub handler: Identifier,
    pub type_arguments: Vec<TypeArgumentExpression>,
    pub arguments: Vec<Expression>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MachineDeclaration {
    pub id: NodeId,
    pub name: Identifier,
    pub type_parameters: Vec<TypeParameter>,
    pub parameters: Vec<Parameter>,
    pub needs: Option<Needs>,
    pub machine: EffectReference,
    pub initial: MachineOperation,
    pub transition: MachineOperation,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MachineOperation {
    pub id: NodeId,
    pub name: Identifier,
    pub parameters: Vec<Pattern>,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub id: NodeId,
    pub statements: Vec<Statement>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Let(Box<LetStatement>),
    With(WithStatement),
    Return(ReturnStatement),
    Expression(ExpressionStatement),
}

#[derive(Debug, Clone, PartialEq)]
pub struct LetStatement {
    pub id: NodeId,
    pub pattern: Pattern,
    pub annotation: Option<TypeExpression>,
    pub value: Expression,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WithStatement {
    pub id: NodeId,
    pub handler: HandlerApplication,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReturnStatement {
    pub id: NodeId,
    pub value: Expression,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExpressionStatement {
    pub id: NodeId,
    pub expression: Expression,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    Expression(Box<Expression>),
    Block(Block),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    pub id: NodeId,
    pub kind: ExpressionKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionKind {
    Integer(String),
    Float(String),
    Decimal(String),
    String(Vec<StringPart>),
    Boolean(bool),
    Unit,
    Name(Identifier),
    Constructor(Identifier),
    Qualified {
        namespace: Identifier,
        name: Identifier,
    },
    Field {
        record: Box<Expression>,
        field: Identifier,
    },
    Call {
        callee: Callee,
        arguments: Vec<Expression>,
    },
    Record {
        name: Option<Identifier>,
        fields: Vec<FieldInitializer>,
    },
    Array(Vec<Element>),
    Map(Vec<MapElement>),
    Set(Vec<Element>),
    Unary {
        operator: UnaryOperator,
        operand: Box<Expression>,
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
    Lambda(Lambda),
    Match {
        scrutinees: Vec<Expression>,
        arms: Vec<MatchArm>,
    },
    With {
        handlers: Vec<HandlerApplication>,
        body: Block,
    },
    Abort(Box<Expression>),
    Then {
        state: Box<Expression>,
        action: Box<Expression>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum StringPart {
    Literal(String),
    Interpolation(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Callee {
    Name(Identifier),
    Constructor(Identifier),
    Qualified {
        namespace: Identifier,
        type_arguments: Vec<TypeArgumentExpression>,
        name: Identifier,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PipeStep {
    pub id: NodeId,
    pub callee: Callee,
    pub arguments: Vec<Expression>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FieldInitializer {
    Field { name: Identifier, value: Expression },
    Spread(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Element {
    Item(Expression),
    Spread(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub enum MapElement {
    Entry { key: Expression, value: Expression },
    Spread(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lambda {
    pub parameters: Vec<Pattern>,
    pub body: Body,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnaryOperator {
    Negate,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinaryOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    pub id: NodeId,
    pub patterns: Vec<Pattern>,
    pub guard: Option<Expression>,
    pub body: Body,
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
    Binding(Identifier),
    Integer(String),
    Decimal(String),
    String(String),
    Boolean(bool),
    Unit,
    Constructor {
        name: Identifier,
        payload: PatternPayload,
    },
    AnonymousRecord {
        fields: Vec<FieldPattern>,
        rest: bool,
    },
    Array {
        items: Vec<Pattern>,
        rest: Option<ArrayRest>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum PatternPayload {
    None,
    Positional(Box<Pattern>),
    Fields {
        fields: Vec<FieldPattern>,
        rest: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldPattern {
    pub name: Identifier,
    pub pattern: Pattern,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ArrayRest {
    Ignore,
    Bind(Box<Pattern>),
}
