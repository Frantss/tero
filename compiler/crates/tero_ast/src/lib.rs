pub mod visit;

use tero_base::{Decimal, FileId, Span, TimeValue};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

#[derive(Debug, Default)]
pub struct NodeIdGen {
    next: u32,
}

impl NodeIdGen {
    pub fn fresh(&mut self) -> NodeId {
        let id = NodeId(self.next);
        self.next += 1;
        id
    }
}

#[derive(Clone, Debug)]
pub struct Program {
    pub files: Vec<FileAst>,
}

#[derive(Clone, Debug)]
pub struct FileAst {
    pub file: FileId,
    pub imports: Vec<Import>,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub id: NodeId,
    pub text: String,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Binder {
    Name(Name),
    Wildcard(Span),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    pub path: String,
    pub path_span: Span,
    pub items: Vec<ImportItem>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportItem {
    pub name: Name,
    pub alias: Option<Name>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Type(TypeDecl),
    Function(FunctionDecl),
    Constant(ConstantDecl),
    Effect(EffectDecl),
    Handler(HandlerDecl),
    HandlerGroup(HandlerGroupDecl),
    Machine(MachineDecl),
    Test(TestDecl),
    Suite(SuiteDecl),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeDecl {
    pub opaque: bool,
    pub name: Name,
    pub params: Vec<Name>,
    pub body: Option<TypeBody>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeBody {
    Record(Vec<FieldDecl>),
    Sum(Vec<VariantDecl>),
    Brand(TypeExpr),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldDecl {
    pub name: Name,
    pub ty: TypeExpr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VariantDecl {
    pub name: Name,
    pub fields: Option<Vec<FieldDecl>>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeExpr {
    pub id: NodeId,
    pub kind: TypeExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeExprKind {
    Named {
        name: Name,
        args: Vec<TypeExpr>,
    },
    Function {
        params: Vec<TypeExpr>,
        result: Box<TypeExpr>,
    },
    Union(Vec<TypeExpr>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CapabilityRef {
    pub name: Name,
    pub tag: Option<Name>,
    pub span: Span,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SignatureLines {
    pub needs: Option<Vec<CapabilityRef>>,
    pub fails: Option<Vec<TypeExpr>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub binder: Binder,
    pub ty: TypeExpr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FunctionDecl {
    pub lines: SignatureLines,
    pub namespace: Option<Name>,
    pub name: Name,
    pub type_params: Vec<Name>,
    pub params: Vec<Param>,
    pub result: TypeExpr,
    pub body: Option<Block>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConstantDecl {
    pub name: Name,
    pub value: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EffectDecl {
    pub name: Name,
    pub operations: Vec<OperationDecl>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OperationDecl {
    pub fails: Option<Vec<TypeExpr>>,
    pub name: Name,
    pub type_params: Vec<Name>,
    pub params: Vec<Param>,
    pub result: TypeExpr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HandlerDecl {
    pub lines: SignatureLines,
    pub name: Name,
    pub params: Vec<Param>,
    pub capability: Name,
    pub body: Option<HandlerBody>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HandlerBody {
    pub setup: Vec<LetStmt>,
    pub operations: Vec<OperationImpl>,
    pub cleanup: Option<Block>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OperationImpl {
    pub name: Name,
    pub params: Vec<Binder>,
    pub body: Block,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HandlerGroupDecl {
    pub lines: SignatureLines,
    pub name: Name,
    pub params: Vec<Param>,
    pub installs: Vec<WithClause>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WithClause {
    pub id: NodeId,
    pub marked_try: bool,
    pub call: HandlerCall,
    pub for_capability: Option<CapabilityRef>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HandlerCall {
    Handler { name: Name, args: Vec<Expr> },
    MachineRun { machine: Name },
}

#[derive(Clone, Debug, PartialEq)]
pub struct MachineDecl {
    pub needs: Option<Vec<CapabilityRef>>,
    pub name: Name,
    pub params: Vec<Param>,
    pub context: TypeExpr,
    pub event: TypeExpr,
    pub rejection: TypeExpr,
    pub initial: Option<Block>,
    pub states: Vec<StateDecl>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateKind {
    Start,
    Plain,
    Final,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StateDecl {
    pub kind: StateKind,
    pub name: Name,
    pub fields: Vec<FieldDecl>,
    pub items: Vec<StateItem>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StateItem {
    Work(WorkItem),
    After(AfterItem),
    On(OnItem),
}

#[derive(Clone, Debug, PartialEq)]
pub struct OnItem {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub outcome: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AfterItem {
    pub duration: Expr,
    pub outcome: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorkItem {
    pub call: Expr,
    pub arms: Vec<Arm>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Transition {
    pub target: TransitionTarget,
    pub set: Option<Vec<FieldInit>>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TransitionTarget {
    State {
        name: Name,
        fields: Option<Vec<FieldInit>>,
    },
    Stay(Span),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TestDecl {
    pub integration: bool,
    pub name: String,
    pub name_span: Span,
    pub body: TestBody,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TestBody {
    pub statements: Vec<TestStmt>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TestStmt {
    Stmt(Stmt),
    Check(CheckStmt),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SuiteDecl {
    pub needs: Option<Vec<CapabilityRef>>,
    pub name: Name,
    pub params: Vec<Param>,
    pub cases: Vec<SuiteCase>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SuiteCase {
    pub name: String,
    pub name_span: Span,
    pub body: TestBody,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CheckStmt {
    pub suite: Name,
    pub args: Vec<CheckArg>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CheckArg {
    Value(Expr),
    GeneratedRange { pattern: Pattern },
    GeneratedType(TypeExpr),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub statements: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Let(LetStmt),
    With(WithClause),
    Return { value: Expr, span: Span },
    Fail { value: Expr, span: Span },
    Expr(Expr),
}

#[derive(Clone, Debug, PartialEq)]
pub struct LetStmt {
    pub pattern: Pattern,
    pub value: Body,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Expr(Box<Expr>),
    Block(Block),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub id: NodeId,
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Literal(Literal),
    Name(Name),
    Placeholder,
    Paren(Box<Expr>),
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        op_span: Span,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Pipe {
        head: Box<Expr>,
        steps: Vec<Expr>,
    },
    Call(Call),
    Field {
        base: Box<Expr>,
        field: Name,
    },
    Record {
        type_name: Name,
        type_args: Vec<TypeExpr>,
        fields: Vec<FieldInit>,
    },
    Variant {
        type_name: Name,
        type_args: Vec<TypeExpr>,
        variant: Name,
        fields: Option<Vec<FieldInit>>,
    },
    Array(Vec<ArrayItem>),
    Map(Vec<MapEntry>),
    Set(Vec<Expr>),
    Function {
        params: Vec<Binder>,
        body: Body,
    },
    Match(MatchExpr),
    With {
        clause: WithClause,
        body: Block,
    },
    Fail(Box<Expr>),
    Try {
        call: Box<Expr>,
        otherwise: Option<Box<Expr>>,
    },
    Catch {
        failures: Vec<TypeExpr>,
        call: Box<Expr>,
    },
    CatchBlock(Block),
    Transition(Transition),
    Reject(Box<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub namespace: Option<Namespace>,
    pub name: Name,
    pub type_args: Vec<TypeExpr>,
    pub args: Vec<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Namespace {
    pub name: Name,
    pub type_args: Vec<TypeExpr>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FieldInit {
    Field { name: Name, value: Option<Expr> },
    Spread { value: Expr, span: Span },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ArrayItem {
    Item(Expr),
    Spread { value: Expr, span: Span },
}

#[derive(Clone, Debug, PartialEq)]
pub struct MapEntry {
    pub key: Expr,
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MatchExpr {
    pub scrutinees: Vec<Expr>,
    pub arms: Vec<Arm>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    pub patterns: Vec<Pattern>,
    pub guard: Option<Expr>,
    pub body: Body,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Literal {
    Int { magnitude: u64 },
    Float(f64),
    Decimal(Decimal),
    String(Text),
    Bool(bool),
    Unit,
    Time(TimeValue),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub parts: Vec<TextPart>,
    pub multi_line: bool,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TextPart {
    Text(String),
    Interpolation {
        root: Name,
        fields: Vec<Name>,
        span: Span,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub parts: Vec<TemplatePart>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TemplatePart {
    Text(String),
    Placeholder(Name),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnaryOp {
    Negate,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinaryOp {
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

#[derive(Clone, Debug, PartialEq)]
pub struct ArrayRest {
    pub name: Option<Name>,
    pub position: usize,
    pub span: Span,
}

impl ArrayRest {
    pub fn split<'a>(&self, items: &'a [Pattern]) -> (&'a [Pattern], &'a [Pattern]) {
        items.split_at(self.position)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeBound {
    Int(i128),
    Decimal(Decimal),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub id: NodeId,
    pub kind: PatternKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PatternKind {
    Wildcard,
    Bind(Name),
    Literal {
        value: Literal,
        negative: bool,
    },
    Range {
        low: Option<RangeBound>,
        high: Option<RangeBound>,
    },
    Variant {
        type_name: Name,
        variant: Name,
        fields: Option<FieldPatterns>,
    },
    Record {
        type_name: Name,
        fields: FieldPatterns,
    },
    Array {
        items: Vec<Pattern>,
        rest: Option<ArrayRest>,
    },
    Template(Template),
    Type(Name),
    Or(Vec<Pattern>),
    As {
        pattern: Box<Pattern>,
        name: Name,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldPatterns {
    pub fields: Vec<FieldPattern>,
    pub rest: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldPattern {
    pub name: Name,
    pub pattern: Option<Pattern>,
}
