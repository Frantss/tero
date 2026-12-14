# Tero compiler contract

Status: skeleton, for M1 and M2. Branch `feat/compiler`.

## Changes since 7d3a9b2

Read this first if your branch started from `7d3a9b2`.

### Shared types

- `tero_base::StringPart::Interpolation.path` is now `Vec<PathSegment>` (text and byte span of each name). `StringLiteral` is used only by tokens.
- `tero_base::TimeValue` has all nine time types and is no longer `Copy`. New `DurationValue`. New module `tero_base::calendar`.
- `tero_base::Code` has a new variant `Unsupported(RuleId)`. New constructors `Diagnostic::syntax` (grammar fallback, never panics) and `Diagnostic::unsupported`.
- `tero_ast`: new `Text`, `TextPart`, `Template`, `TemplatePart`. `Literal::String` holds `Text`; `PatternKind::Template` holds `Template`. `Outcome` is gone: `OnItem.outcome` and `AfterItem.outcome` are `Expr`, and `ExprKind::Reject` is new. `TestDecl.name` and `SuiteCase.name` are `String` with a `name_span`.

### Rule assignments

- T2 (parser) now owns these rules that only the parser can see: [lexical.token.angle], [bindings.let.notype], [bindings.let.immutable], [types.value.immutable], [functions.parameter.required], [functions.parameter.no_patterns], [functions.lines.position], [expressions.call.no_dot_call], [modules.import.member], [modules.import.top], [capabilities.with.fails_form], [matching.template.separated], and the undecided rejections of section 8 marked "parser".
- T1 (lexer) now owns [types.literal.int.fraction] and no longer owns [lexical.token.angle].
- Keywords after a dot: section 3.4. A keyword as a namespace function name (`NonZero.from`) is accepted.
- The grammar fallback is `Diagnostic::syntax` (section 3.2). It never cites an Open rule.
- `tero_driver/tests/walking_skeleton.rs` no longer expects the lexer to be missing: it checks that `hello` breaks no rule.

The rest of this section is completed by the later commits of the amendment.

This contract is the only shared understanding between the tracks that build the first Tero compiler. Read it fully before you change code.

## 0. Rules for every track

1. The Reference in `spec/` decides. When the code and the Reference disagree, the code is wrong. Do not edit `spec/` or `examples/`. Report a Reference error in your track report.
2. Follow `AGENTS.md`: no code comments, conventional commits, linear history, never push.
3. Every diagnostic names one rule ID (section 3). There are no generic errors.
4. Do not decide an Open rule. Section 8 says what the compiler does for each Open rule that it meets. Follow Draft rules.
5. The core crates use no file system, no threads, no clock and no external crates. They build for the host and for `wasm32-unknown-unknown`.
6. The shared types in this contract are frozen. To change one, make a separate commit `feat(contract): ...` that changes only that type and this file, and list it in your report. The integrator applies these commits first.
7. Before you finish: `cargo build`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` and `cargo build --target wasm32-unknown-unknown -p tero_driver` pass. Use `CARGO_BUILD_JOBS=4`. Run `cargo clean` when you finish.

The code blocks in this contract are copied from the skeleton without their `impl` blocks and functions. The source is authoritative.

## 1. Crate layout

The workspace is `compiler/`. Every crate is in `compiler/crates/`.

| Crate | Single responsibility | May depend on |
|---|---|---|
| `tero_rules` | The table of all 991 rule IDs, their status, kind and section, with one constant per rule. | nothing |
| `tero_base` | Spans, the virtual project, the source map, diagnostics, literal values. | rules |
| `tero_library` | The prelude and standard modules as embedded Tero source, and the intrinsic table. | nothing |
| `tero_lexer` | Tokens and the lexer. | base, rules |
| `tero_ast` | The syntax tree types. No logic. | base |
| `tero_parser` | Tokens to syntax tree, and the layout rules that need tokens. | base, rules, lexer, ast |
| `tero_project` | Build files, the module graph, imports, visibility, `uses`, layers, cycles. | base, rules, ast, library |
| `tero_resolve` | Definitions, scopes, name resolution, shadowing and unused names. | base, rules, ast, library, project |
| `tero_types` | Type representation and the typed side tables. No logic beyond interning. | base, ast, resolve |
| `tero_check` | All static checks after resolution, as ordered passes. | base, rules, ast, library, project, resolve, types |
| `tero_core` | The Core IR types and their printer and validator. | base, rules, library |
| `tero_lower` | Checked program to Core IR: specialisation, decision trees, evidence, failure routes, tail calls, suspension. | base, rules, ast, library, project, resolve, types, core |
| `tero_driver` | The public API: virtual project in, diagnostics and Core IR out. | all crates above |
| `tero_conformance` | Host-only. Harvests the Reference examples and runs them. Uses `std::fs`. | base, rules, driver |

Other folders:

- `compiler/conformance/`: the data of the conformance suite (section 7).
- `compiler/programs/<name>/`: complete virtual projects used as end-to-end tests. `programs/hello` is the M1 program.

## 2. Pipeline

```
VirtualProject ─▶ SourceMap ─▶ lex ─▶ parse ─▶ build_graph ─▶ resolve ─▶ check ─▶ lower ─▶ core::Program
                  (+ library)   per file  per file   ProjectGraph   Resolved   TypedProgram
```

The driver runs the phases in this order (`tero_driver::compile`):

1. `sources_for(project)` makes the `SourceMap`. File 0 is always `project.tero`. When the project has no `project.tero`, file 0 has empty text and `Origin::Missing`, and the project track reports [modules.project.file] at its start. User files follow in path order, then the library files of `tero_library::FILES` with `FileKind::Library`.
2. `tero_lexer::lex` for each file that is not missing. The mode comes from the file kind.
3. `tero_parser::parse` for each file. One `NodeIdGen` serves all files, so every `NodeId` is unique in the program. `Program.files` has the files in source-map order.
4. `tero_project::build_graph`.
5. `tero_resolve::resolve`.
6. `tero_check::check`.
7. `tero_lower::lower`.

The driver stops after the first phase that adds a diagnostic. Inside `check`, all passes run. A pass that meets a node with type `Ty::Error`, or with no entry in a side table, skips that node and reports nothing about it. One mistake gives one diagnostic.

`Stop::AfterCheck` is what the conformance suite and the playground's "check" use. `Stop::AfterLower` gives Core IR.

### 2.1 Sources and diagnostics

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Span {
    pub file: FileId,
    pub start: u32,
    pub end: u32,
}
```

```rust
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VirtualProject {
    pub files: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileKind {
    Project,
    Module,
    Source,
    Test,
    Library,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Origin {
    User,
    Library,
    Missing,
}

#[derive(Clone, Debug)]
pub struct SourceFile {
    pub id: FileId,
    pub path: String,
    pub text: String,
    pub kind: FileKind,
    pub origin: Origin,
    line_starts: Vec<u32>,
}

pub const PROJECT_FILE: FileId = FileId(0);

#[derive(Clone, Debug, Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}
```

`FileKind::of_user_path` gives `Project` for `project.tero`, `Module` for any `mod.tero`, `Test` for `*_test.tero`, and `Source` otherwise. Paths are relative to the project root and use `/`.

### 2.2 Literal values

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Decimal {
    pub negative: bool,
    pub coefficient: u128,
    pub scale: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CalendarDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TimeOfDay {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub nanosecond: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DurationValue {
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

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TimeValue {
    Instant {
        epoch_nanoseconds: i128,
    },
    ZonedDateTime {
        epoch_nanoseconds: i128,
        offset_seconds: i32,
        zone: String,
    },
    DateTime(CalendarDate, TimeOfDay),
    Date(CalendarDate),
    Time(TimeOfDay),
    YearMonth {
        year: i32,
        month: u8,
    },
    MonthDay {
        month: u8,
        day: u8,
    },
    Duration(DurationValue),
    TimeZone(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathSegment {
    pub text: String,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StringPart {
    Text(String),
    Interpolation {
        path: Vec<PathSegment>,
        start: u32,
        end: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringLiteral {
    pub parts: Vec<StringPart>,
    pub multi_line: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Float(f64),
    Decimal(Decimal),
    String(String),
    Unit,
    Time(TimeValue),
    Record(Vec<Value>),
    Variant { index: u32, fields: Vec<Value> },
    Array(Vec<Value>),
    Map(Vec<(Value, Value)>),
    Set(Vec<Value>),
}
```

- `Decimal` is `coefficient × 10^-scale`, with the sign apart, so `2.50d` keeps scale 2 ([types.decimal.precision]).
- `StringPart::Interpolation.start` and `end` are byte offsets in the file of `{` and one past `}`. Each `PathSegment` has the byte span of one name of the path, so the parser can make a `Name` for each.
- `TimeValue` has one variant for each of the nine time types ([prelude.time.types]). `Instant` and `ZonedDateTime` hold nanoseconds since the epoch. A time literal gives only `Date`, `Time`, `DateTime` or `Instant` ([lexical.time.form]); the other variants exist for constants such as `Duration.seconds(5i)` and `TimeZone.from("Europe/Madrid")` ([bindings.constant.compile_time]).
- `tero_base::calendar` gives `is_leap_year` and `days_in_month` for [lexical.time.checked]. It is frozen; T8 owns it.
- `Value` is the compile-time value of a constant ([bindings.constant.compile_time]). Records and variants list fields in declaration order.

### 2.3 Tokens

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LexMode {
    Source,
    Test,
    Build,
    Library,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    pub space_before: bool,
    pub line: u32,
    pub end_line: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    SnakeName(String),
    PascalName(String),
    Underscore,
    Keyword(Keyword),
    Punct(Punct),
    Int { magnitude: u64 },
    Float { value: f64 },
    Decimal(Decimal),
    String(StringLiteral),
    Time(TimeValue),
    Eof,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Keyword {
    And,
    As,
    Brand,
    Catch,
    Cleanup,
    Effect,
    Fail,
    Fails,
    False,
    Fn,
    From,
    Handler,
    Import,
    Let,
    Machine,
    Match,
    Needs,
    Not,
    Opaque,
    Or,
    Return,
    True,
    Try,
    Type,
    When,
    With,
    Else,
    For,
    Project,
    Module,
    Test,
    Integration,
    Suite,
    Check,
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Punct {
    Plus,
    Minus,
    Star,
    Slash,
    EqEq,
    NotEq,
    Less,
    LessEq,
    Greater,
    GreaterEq,
    Eq,
    FatArrow,
    Arrow,
    PipeArrow,
    Percent,
    Bar,
    Dot,
    DotDot,
    DotDotEq,
    Ellipsis,
    Comma,
    Semicolon,
    Colon,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    HashBrace,
    HashBracket,
}
```

What the lexer guarantees:

- Comments are dropped. A comment counts as whitespace.
- `space_before` is true when whitespace, a line break or a comment comes directly before the token. The parser uses it for [lexical.token.angle] (a `<` with `space_before == false` after a name or `catch` opens type arguments) and for [lexical.number.negative] (a `-` directly before a number in a pattern).
- `line` is the 0-based line of the first byte. `end_line` is the line of the last byte. A multi-line string has `end_line > line`. The parser uses the lines of the brackets for [lexical.comma.multi_line], [lexical.comma.one_line] and [lexical.comma.breaking].
- A keyword is `TokenKind::Keyword` only when `Keyword::reserved_in(mode)` is true. Otherwise the word is a `SnakeName`. The machine words of [names.keyword.contextual] are always `SnakeName`: the parser treats them as keywords inside a `machine` block.
- `Int` holds the magnitude. The sign is the parser's job. The lexer reports a magnitude above 2^63 with [lexical.number.range]. The parser reports 2^63 when it is not the literal of a negative pattern.
- `String` is already split into text and interpolations, with escapes applied and the indentation of a backtick string removed. A string token is the same whether it is later an expression or a template pattern: the parser makes `ast::Text` or `ast::Template` from it.
- A keyword after `.` is still `TokenKind::Keyword`. The parser decides (section 3.4).
- `1.5i` is one malformed number token: the lexer reports [types.literal.int.fraction].
- `Time` is checked against the calendar ([lexical.time.checked]).
- The last token is always `Eof`.

### 2.4 Syntax tree

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

#[derive(Debug, Default)]
pub struct NodeIdGen {
    next: u32,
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
        low: Option<i128>,
        high: Option<i128>,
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
        rest: Option<Name>,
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
```

Conventions:

- Every `Name`, `Expr`, `Pattern`, `TypeExpr` and `WithClause` has a `NodeId`. Side tables use these IDs as keys.
- `fn main` is an ordinary `FunctionDecl`. The checker applies [host.entry.main] and [host.entry.signature].
- Build files parse as `FileAst` with the full source grammar plus the words `project` and `module` as function names. The project track checks [modules.build.form], [modules.build.literal] and [modules.build.other] on that tree.
- `body: None` on a type, function or handler occurs only in library files (section 4). In a user file the parser requires the body.
- `ExprKind::Paren` stays in the tree, because [expressions.logic.no_mixing] and [matching.match.scrutinee_literal] depend on parentheses.
- `ExprKind::Try.call` holds a `Call` or a `Catch`. `ExprKind::Catch.call` holds a `Call`.
- `PatternKind::Literal.negative` is the `-` of [lexical.number.negative]. `Range` bounds are already signed.
- A string expression is `Literal::String(Text)`. Each interpolation is `TextPart::Interpolation { root, fields }`: `root` is a `Name` that the resolver resolves, and each of `fields` is a `Name` that the checker resolves to a field. A string pattern without placeholders is `PatternKind::Literal` with a `Text` of text parts only. A string pattern with placeholders is `PatternKind::Template`; each `TemplatePart::Placeholder` is a binder `Name`.
- A machine outcome is an `Expr`: `ExprKind::Transition`, `ExprKind::Reject` or `ExprKind::Match` whose arm values are transitions or rejections ([machines.target.type], [machines.outcome.match]). The parser accepts `reject` and transitions as expressions only on the right of `on`, `after` and work arms and in the arms of a `match` there; the checker enforces [machines.reject.events_only].
- Test and suite case names are plain `String`s with their span.

### 2.5 Module graph

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModuleId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerIndex(pub u32);

#[derive(Clone, Debug, Default)]
pub struct ProjectGraph {
    pub name: String,
    pub layers: Vec<String>,
    pub packages: Vec<Package>,
    pub modules: Vec<ModuleInfo>,
    pub imports: Vec<ResolvedImport>,
    pub file_modules: Vec<(FileId, ModuleId)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub version: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleKind {
    Project,
    Standard(StdModule),
}

#[derive(Clone, Debug)]
pub struct ModuleInfo {
    pub id: ModuleId,
    pub path: String,
    pub kind: ModuleKind,
    pub source_files: Vec<FileId>,
    pub test_files: Vec<FileId>,
    pub module_file: Option<FileId>,
    pub parent: Option<ModuleId>,
    pub children: Vec<ModuleId>,
    pub layer: Option<LayerIndex>,
    pub uses: Vec<UseEntry>,
    pub exports: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UseEntry {
    pub text: String,
    pub span: Span,
    pub target: UseTarget,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UseTarget {
    Module(ModuleId),
    Package(String),
    Standard(StdModule),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedImport {
    pub file: FileId,
    pub import_index: u32,
    pub module: ModuleId,
}
```

- The prelude and each standard module are modules with `ModuleKind::Standard`. Their paths are `#prelude`, `@tero/build`, `@tero/host`, `@tero/json` and `@tero/test`. A user can't write `#prelude`: `#` can't appear in a module path.
- `file_modules` maps every source, test and library file to its module. Build files map to no module ([modules.build.apart]).
- `imports` has one entry for each import declaration that names an existing, visible, listed module. `import_index` is the index in `FileAst.imports`.
- `layer` is `None` for standard modules ([modules.layer.packages]).

### 2.6 Resolved names

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DefId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemRef {
    pub file_index: u32,
    pub item_index: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DefKind {
    Type,
    Variant { parent: DefId, index: u32 },
    Function,
    Constant,
    Effect,
    Operation { effect: DefId, index: u32 },
    Handler,
    HandlerGroup,
    Machine,
    State { machine: DefId, index: u32 },
    Test,
    Suite,
}

#[derive(Clone, Debug)]
pub struct Def {
    pub id: DefId,
    pub kind: DefKind,
    pub name: String,
    pub namespace: Option<DefId>,
    pub module: ModuleId,
    pub file: FileId,
    pub item: ItemRef,
    pub span: Span,
    pub intrinsic: Option<Intrinsic>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LocalKind {
    Parameter,
    Let,
    PatternBinding,
    FunctionValueParameter,
    OperationParameter,
    HandlerSetup,
    StateField,
}

#[derive(Clone, Debug)]
pub struct LocalInfo {
    pub id: LocalId,
    pub name: String,
    pub kind: LocalKind,
    pub owner: DefId,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Res {
    Def(DefId),
    Local(LocalId),
    TypeParam { owner: DefId, index: u32 },
    Field { owner: DefId, index: u32 },
    MachineOp(MachineOp),
    Context,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MachineOp {
    Start,
    Send,
    Wait,
    Snapshot,
    Done,
    Run,
}

#[derive(Clone, Debug, Default)]
pub struct Resolved {
    pub defs: Vec<Def>,
    pub locals: Vec<LocalInfo>,
    pub names: HashMap<NodeId, Res>,
    pub members: HashMap<(DefId, String), DefId>,
    pub binders: HashMap<NodeId, LocalId>,
    pub main: Option<DefId>,
}
```

Keys of the side tables:

- `names`: the `Name.id` of every name that refers to something. That is the name of `ExprKind::Name`, the callee name and namespace of a `Call`, the type and variant names of record and variant values and patterns, the name of a `TypeExprKind::Named`, `TypePattern` names, capability and tag names, handler call names, transition targets and import items. Field names are not resolved here: the checker resolves them with types.
- `binders`: the `Name.id` of every binding site (parameters, `let` and pattern names, `as` names, array rests, function value and operation parameters, handler setup names) to its `LocalId`.
- `members`: `(namespace type, function name)` to the function, for `fn Type.name` declarations ([functions.namespace.owner_module]), and `(effect, operation name)` to the operation.
- `main`: the function named `main` in a user module, when there is exactly one.

Library declarations get `DefId`s like user declarations. `Def.intrinsic` is set for bodiless library declarations.

### 2.7 Typed program

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TyId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VarId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Named { def: DefId, args: Vec<TyId> },
    Function { params: Vec<TyId>, result: TyId },
    Param { owner: DefId, index: u32 },
    Var(VarId),
    Union(Vec<TyId>),
    Error,
}

#[derive(Clone, Debug, Default)]
pub struct TypeTable {
    types: Vec<Ty>,
    index: HashMap<Ty, TyId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Builtins {
    pub bool: DefId,
    pub int: DefId,
    pub float: DefId,
    pub decimal: DefId,
    pub string: DefId,
    pub unit: DefId,
    pub never: DefId,
    pub array: DefId,
    pub map: DefId,
    pub set: DefId,
    pub non_zero: DefId,
    pub option: DefId,
    pub result: DefId,
    pub ordering: DefId,
    pub exit_code: DefId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CapRef {
    pub capability: DefId,
    pub tag: Option<DefId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnSig {
    pub type_params: u32,
    pub params: Vec<TyId>,
    pub result: TyId,
    pub needs: BTreeSet<CapRef>,
    pub fails: Vec<TyId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldInfo {
    pub name: String,
    pub ty: TyId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariantInfo {
    pub def: DefId,
    pub name: String,
    pub fields: Option<Vec<FieldInfo>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeDefKind {
    Record(Vec<FieldInfo>),
    Sum(Vec<VariantInfo>),
    Brand(TyId),
    Intrinsic,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeDefInfo {
    pub params: u32,
    pub opaque: bool,
    pub kind: TypeDefKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CallTarget {
    Function(DefId),
    Operation {
        operation: DefId,
        capability: CapRef,
    },
    Value(LocalId),
    Machine {
        machine: DefId,
        op: MachineOp,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallInfo {
    pub target: CallTarget,
    pub type_args: Vec<TyId>,
    pub fails: Vec<TyId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WithSource {
    Handler(DefId),
    HandlerGroup(DefId),
    MachineRun(DefId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WithInfo {
    pub source: WithSource,
    pub provides: Vec<CapRef>,
    pub setup_fails: Vec<TyId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatchInfo {
    pub handled: Vec<TyId>,
    pub rest: Vec<TyId>,
    pub result: TyId,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BodyFacts {
    pub uses: BTreeSet<CapRef>,
    pub fails: BTreeSet<TyId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Instance {
    pub def: DefId,
    pub type_args: Vec<TyId>,
}

#[derive(Clone, Debug, Default)]
pub struct TypedProgram {
    pub types: TypeTable,
    pub builtins: Option<Builtins>,
    pub type_defs: HashMap<DefId, TypeDefInfo>,
    pub signatures: HashMap<DefId, FnSig>,
    pub expr_types: HashMap<NodeId, TyId>,
    pub pattern_types: HashMap<NodeId, TyId>,
    pub local_types: HashMap<LocalId, TyId>,
    pub calls: HashMap<NodeId, CallInfo>,
    pub withs: HashMap<NodeId, WithInfo>,
    pub catches: HashMap<NodeId, CatchInfo>,
    pub bodies: HashMap<DefId, BodyFacts>,
    pub function_values: HashMap<NodeId, BodyFacts>,
    pub constants: HashMap<DefId, Value>,
    pub instances: Vec<Instance>,
}
```

- Primitive types are `Ty::Named` with the `DefId` of their prelude declaration. `Builtins` holds these IDs, found by name in `#prelude` after resolution.
- `Ty::Var` appears only during inference of one body. No `Ty::Var` remains in `TypedProgram` after `infer`.
- `Ty::Union` appears only as the error type of `Result` and in `catch<...>` ([failures.union.where]).
- `expr_types` has every `Expr.id`. `pattern_types` has every `Pattern.id`. The `%` placeholder has the type of the value that the pipe passes.
- `calls` has the `Expr.id` of every `ExprKind::Call`, including pipe steps. `CallInfo.fails` is the failure set of that call after type arguments are applied.
- `withs` has every `WithClause.id`. `catches` has the `Expr.id` of every `Catch` and `CatchBlock`.
- `bodies` has the `DefId` of every function, handler, handler group and machine. `function_values` has the `Expr.id` of every `ExprKind::Function`: the capabilities of a function value are charged to the body that writes it ([expressions.function.effects]), and also kept here for lowering.
- `signatures`: functions, operations and handlers. For a handler, `params` are the handler parameters and `result` is `Unit`.
- `instances`: every generic declaration with the type arguments it is used with, reachable from `main` (filled by `whole_program`).

## 3. Diagnostics

### 3.1 The rule table

`tero_rules` holds the table. It is a checked-in generated file, `crates/tero_rules/src/generated.rs`, made by `tero_rules::render_table` from two annexes:

- Annex D.2 gives each ID, its status and its section.
- Annex B gives the kind, compile error or defect. A rule that Annex B doesn't list has `Kind::Duty`.

The test `generated_table_matches_the_reference` renders the table again from `spec/reference` and fails when the file is stale. `TERO_REGENERATE=1 cargo test -p tero_rules` writes it. The test `chapter_headers_match_the_index` checks that the rule headers in the chapters agree with D.2.

Why a checked-in file and not a build script: the core crates stay free of build-time file access, a Reference change shows up as a reviewable diff, and the test catches drift. Each rule is a constant whose path is its ID: `tero_rules::lexical::number::SUFFIX`. A segment that is a Rust keyword is a raw identifier: `tero_rules::failures::r#try::MARKED`. Code cites rules only through these constants, so a cited ID that doesn't exist doesn't compile. The test `every_cited_rule_exists` (in `tero_conformance`) also scans every `.md`, `.txt` and `.tero` file under `compiler/` and every string literal in `.rs` files for bracketed IDs, and fails on an unknown one.

### 3.2 Making a diagnostic

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pass {
    Lex,
    Parse,
    Project,
    Resolve,
    Collect,
    Infer,
    Matching,
    Capabilities,
    Failures,
    Constants,
    Entry,
    WholeProgram,
    Machines,
    Lower,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Code {
    Rule(RuleId),
    Undecided(RuleId),
    Unsupported(RuleId),
    NotImplemented(Pass),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub span: Span,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: Code,
    pub span: Span,
    pub message: String,
    pub labels: Vec<Label>,
}

#[derive(Clone, Debug, Default)]
pub struct Diagnostics {
    list: Vec<Diagnostic>,
}
```

- `Diagnostic::rule(rule, span, message)` reports a broken rule. It asserts that the rule is Approved, Provisional or Draft.
- `Diagnostic::undecided(rule, span, construct)` rejects a construct whose rule is Open (section 8). It asserts that the rule is Open.
- `Diagnostic::syntax(form, span, message)` reports text that doesn't fit the grammar. `form` is the `*.form` rule of the construct being parsed, if one exists. When `form` is `None`, or names a rule that doesn't bind (Open), it cites [notation.grammar]. It never panics. Use `Diagnostic::undecided` instead when the text is well formed and only its rule is Open.
- `Diagnostic::unsupported(rule, span, what)` says the compiler can't yet do what an Approved or Provisional rule requires, such as specialising expanding polymorphic recursion ([modules.program.specialise]). It is not a language rule and appears in the questions of section 11.
- `Diagnostic::not_implemented(pass, span)` exists only while a pass is missing. No `NotImplemented` may remain in a pass that a milestone needs.
- The span is the smallest part of the source that breaks the rule. Use labels for the other parts, for example the first declaration of a duplicate name.
- The message is one plain sentence that says what is wrong in this program, with names from the program. It doesn't repeat the rule ID: the renderer adds it.
- A grammar mismatch uses `Diagnostic::syntax` with the `*.form` rule of the construct being parsed (for example [functions.declaration.form] or [capabilities.handler.form]). See gap 2.

### 3.4 Keywords after a dot

[names.keyword.after_dot] asks whether a keyword can be a **field or operation** name. The prelude itself declares namespace functions named by keywords: `NonZero.from` ([prelude.nonzero.signature]), the time `from` functions ([prelude.time.from], [prelude.time_zone.from]) and `Option.or`. So:

- A keyword is accepted as the name of a namespace function, in a declaration `fn Type.from(...)` and in a call `Type.from(...)`. The parser makes a `Name` with the keyword's text.
- A keyword as a record or variant field name, in a declaration or after `.` on a value, is rejected by the parser with `Diagnostic::undecided` and [names.keyword.after_dot].
- A keyword as the name of an effect operation is rejected with the same rule: by the parser in the `effect` declaration, and by the resolver when a call `Cap.kw(...)` resolves to an operation.

### 3.3 Run-time defects

The Core IR marks each place that can stop the program with a `DefectSite { rule, span }` (section 6). The backend reports the rule ID and the source position. What else it prints, and the exit status, are Open ([memory.defect.report]).

## 4. Prelude and standard modules

The library is Tero source embedded in `tero_library` (`src/tero/<module>/<section>.tero`), listed in `tero_library::FILES`. It goes through the same lexer, parser, resolver and checker as user code.

Library files may use one extra form, a bodiless declaration that ends with `;`:

```tero
type Array<T>;
fn Int.abs(value: Int) -> Int;
handler native_console() -> Console;
```

Each bodiless declaration has exactly one entry in `tero_library::INTRINSICS`, keyed by its module and its qualified name. The test `every_bodiless_declaration_has_one_intrinsic` checks both directions.

```rust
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
```

Rules for library files:

- Copy each signature from the signature column of the Reference table, unchanged. Use one file for each Reference section (`prelude/int.tero` for 17.3).
- A function that Tero can express is written in Tero with a body, such as `Option.map`. It is then checked like user code.
- A function that Tero can't express is bodiless and gets an `IntrinsicFunction`: anything generic over `==` or ordering, text and number formatting and parsing, Decimal and time arithmetic, the JSON codec ([json.codec.shape]).
- Host handlers (`native_*`) are bodiless and get `Intrinsic::NativeHandler`.
- These rules don't apply to library files: [names.unused.binding], [names.unused.parameter], [prelude.name_clash], [host.entry.real_handlers], [modules.layer.downward].

Why this and not Rust tables: the signatures stay in Tero syntax, so a reviewer can compare them with the Reference line by line; library and user code share one checker; and the intrinsic table, which the backend needs anyway, is the only place where Rust gives meaning to a name.

Prelude names are in scope in every user file without an import ([prelude.no_import]). Standard modules are imported by path ([modules.path.standard]) and must be in `uses` ([modules.uses.list]).

## 5. Type checking

`tero_check::check` runs these passes in this order. Each pass is one module with one owner (section 9).

```rust
mod capabilities;
mod collect;
mod constants;
mod entry;
mod failures;
mod infer;
mod machines;
mod matching;
mod whole_program;

use tero_ast::Program;
use tero_base::{Diagnostic, Diagnostics, Pass, SourceMap, Span};
use tero_project::ProjectGraph;
use tero_resolve::Resolved;
use tero_types::TypedProgram;

pub use failures::catch_result;

pub struct CheckInput<'a> {
    pub sources: &'a SourceMap,
    pub program: &'a Program,
    pub graph: &'a ProjectGraph,
    pub resolved: &'a Resolved,
}

impl CheckInput<'_> {
    pub fn anchor(&self) -> Span {
        Span::start_of(self.sources.project_file().id)
    }

    fn not_implemented(&self, pass: Pass, diagnostics: &mut Diagnostics) {
        diagnostics.push(Diagnostic::not_implemented(pass, self.anchor()));
    }
}

pub fn check(input: &CheckInput, diagnostics: &mut Diagnostics) -> TypedProgram {
    let mut typed = TypedProgram::default();
    collect::collect(input, &mut typed, diagnostics);
    infer::infer(input, &mut typed, diagnostics);
    matching::check(input, &typed, diagnostics);
    capabilities::check(input, &mut typed, diagnostics);
    failures::check(input, &typed, diagnostics);
    constants::evaluate(input, &mut typed, diagnostics);
    entry::check(input, &typed, diagnostics);
    whole_program::check(input, &mut typed, diagnostics);
    machines::check(input, &typed, diagnostics);
    typed
}
```

| Pass | File | Reads | Writes |
|---|---|---|---|
| collect | `collect.rs` | tree, `Resolved` | `builtins`, `type_defs`, `signatures` |
| infer | `infer.rs` (+ `infer/`) | all of the above | `expr_types`, `pattern_types`, `local_types`, `calls`, `withs`, `catches`, constant types |
| matching | `matching.rs` (+ `matching/`) | types | diagnostics only |
| capabilities | `capabilities.rs` | types, calls, withs | `bodies.uses`, `function_values` |
| failures | `failures.rs` | types, calls, catches | `bodies.fails` |
| constants | `constants.rs` | types | `constants` |
| entry | `entry.rs` | all | diagnostics only |
| whole_program | `whole_program.rs` | all | `instances` |
| machines | `machines.rs` | all | diagnostics only (M3) |

### 5.1 collect

- Lower every `TypeDecl` to `TypeDefInfo`, every signature to `FnSig`. Type parameters become `Ty::Param { owner, index }`.
- Checks: [types.decl.recursive], [types.decl.form], [types.generic.params] where it applies, `needs` lines refer to capabilities, `fails` lines hold sum types ([failures.type.only_sum]) and no unions ([failures.fails.no_union]).

### 5.2 infer

One body at a time: function bodies, handler setups and operations, constant values, machine bodies. Inside one body:

- Unification with a union-find over `VarId`, local to `infer`. No generalisation: a `let` never makes a generic value.
- Bidirectional checking: `check(expr, expected)` and `infer(expr)`. The expected type flows into function values, empty collections ([types.collection.empty.literal]), variant values of generic types such as `Option.None` ([types.variant.generic]) and literals for `NonZero<T>` ([types.nonzero.literal]).
- Calls: instantiate the callee's `FnSig` with fresh variables, or with explicit type arguments. Check the arguments that are not function values first, left to right, then the function values. Then a parameter type of a function value is known in `Array.map(xs, (x) => x.id)` ([expressions.function.inferred]).
- Operators make deferred constraints, solved at the end of the body: `+` and `-` on one number type or a brand of one ([expressions.arithmetic.brand], [expressions.arithmetic.brand_inner]); `*` and unary `-` on numbers ([expressions.arithmetic.brand_limits]); `/` as `T` by `NonZero<T>` ([expressions.arithmetic.divisor]); no `+` on `String` ([expressions.arithmetic.strings]); `==` on a type with no function value at any depth ([expressions.comparison.function_fields]); ordering on the listed types or brands of them ([expressions.comparison.ordering]). A constraint on a type parameter is checked later, per instance ([types.generic.equality]).
- `Never` fits every expected type ([failures.fail.never], [matching.arm.type]). Nothing else converts ([types.conversion.none], [types.subtype.none]).
- `try` and `catch` take their failure set from `CallInfo.fails`. The type of a `catch` comes from `failures::catch_result`, which the failures track owns.
- At the end of a body every variable must have one type. Otherwise report [types.infer.unresolved] at the first expression whose type is unknown, or the Open rule of section 8 for a function value.

### 5.3 matching

- Usefulness over a pattern matrix (Maranget). Constructors: `true`/`false`, the variants of a sum, the members of a failure union (type patterns), one constructor for a record or brand, i64 intervals for Int ([matching.coverage.int], [matching.coverage.int_bounds]), array lengths "exactly n" and "n or more" ([matching.coverage.arrays]), and literal strings and templates over an infinite domain.
- A guarded row never counts toward coverage ([matching.guard.no_coverage]).
- A row that adds no value is [matching.arm.unreachable]. A missing value is [matching.coverage.complete], with the missing value in the message.
- Extra rules: [matching.coverage.no_wildcard_variants], [matching.coverage.sole_name], [matching.coverage.position], [matching.coverage.ignored_fields], [matching.or.same_names], [matching.record.all_fields], [matching.let.definition].
- The same matrix code builds the decision trees in `tero_lower/src/decision.rs`. Both files belong to the matching track.

### 5.4 capabilities and failures

- A capability is a `CapRef`: an effect, a machine or `Tasks`, with an optional tag. Each tag is a different capability ([capabilities.tag.listed]).
- The used set of a body is the union of: operation calls, the `needs` of called functions, the `needs` of handlers it puts in place ([capabilities.with.handler_needs]), and the used sets of the function values it writes ([expressions.function.effects]). Inside a `with` region, subtract what the `with` provides ([capabilities.with.provides]).
- Exactness: a used capability missing from `needs` is [capabilities.needs.complete]. A listed capability that is not used is [capabilities.needs.used].
- Failures work the same way: the set of a body is the failures of its `try` calls (after `else` mapping) and its `fail` statements, minus what `catch` handles. Missing is [failures.fails.complete], extra is [failures.fails.used].
- Marks: [failures.try.marked], [failures.try.one_call], [failures.try.one_per_statement], [failures.try.pipe], [failures.catch.rest].
- Escape: a function value that is stored or returned uses no capability ([capabilities.lambda.escape], [capabilities.lambda.escape_check]).

## 6. Core IR

The Core IR is the output of the front end. A wasm backend and a later C backend both read it. It holds nothing that is specific to a target.

```rust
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
```

Meaning:

- **Whole program, no generics.** Every generic declaration is specialised once for each instance. Brands and `NonZero<T>` are their inner type. There are no type parameters and no unused functions ([modules.program.whole]).
- **Values and scopes.** Values are immutable. `Stmt::Let` creates a value. A local's scope ends at the end of the `Block` that declares it. `Operand::Local` reads (borrows) a local. Moves and copies are the backend's choice under chapter 15.
- **Blocks.** A block runs its statements, then its `end`. `Yield` gives the block's value. The body's `Yield` is the function's result.
- **Tail calls.** `Call.tail` is true when the call is the `Yield` expression of a block that is itself in tail position of the function ([functions.tail.position]). It is false when a `With` of the same function encloses the call ([functions.tail.handlers] is Open) and for closure calls ([functions.tail.function_values] is Open). The backend must make every `tail` call a tail call ([functions.tail.guaranteed]).
- **Capabilities and handlers.** `Function.evidence` lists the capabilities that a function receives from its caller. `EvidenceRef::Param(i)` is the i-th of them. `EvidenceRef::Installed(region)` is the handler of an enclosing `With` of the same function. A `Call` to a function passes `evidence` in the callee's order. An operation call names its handler with `Callee::Operation.handler` ([capabilities.with.region], [capabilities.with.same_capability]). A `Closure` captures evidence where it is written ([expressions.function.effects]). A `With` passes the evidence that the handler's own `needs` take at the `with` site ([capabilities.with.handler_needs]).
- **Handlers.** A `With` runs the handler's `setup` function with `args` and `evidence`. The setup gives the environment record. The operation functions take the environment as their first parameter. At the end of the region, for any reason, the backend runs `cleanup` once ([capabilities.cleanup.runs]), innermost region first ([capabilities.cleanup.order]), and not when the setup failed ([capabilities.cleanup.setup_failed]).
- **Suspension.** `Call.suspends` is true when the call may wait. An operation call may wait when any handler of that capability in the program may wait (host operations that wait, `Tasks`, machine operations). A function call may wait when the callee's `suspends` is true. A closure call may wait when any closure of a matching function type in the program may wait. `Function.suspends` is true when any call in it may wait. `true` is always safe; `false` is a promise.
- **Failures.** Each `Call` lists one `FailRoute` for each failure type the callee can fail with. `FailAction::Exit(FailExit::Function)` ends the function with that failure. `FailExit::Catch(region)` ends the enclosing `Catch` with `Result.Err`. `FailAction::Map` calls the `else` function value, then fails with its result ([failures.try.else]). A failure that leaves `With` regions runs their cleanups. `BlockEnd::Fail` is `fail value;`.
- **Cancellation** is not in the IR. It is a run-time unwind at a suspending call that runs cleanups, and `Catch` never stops it ([tasks.cancel.stop], [tasks.cancel.cleanup]).
- **Defects.** `Expr::Prim.defect` names the rule of the check that the operation makes, such as [memory.defect.overflow]. An intrinsic's defects are listed in the intrinsic table. Reaching `BlockEnd::Unreachable` is a compiler bug.
- **Equality and order.** `PrimOp::Equal(ty)` is structural equality for `ty`. Decimal compares by value ([types.equality.decimal]).
- **Matching.** `Switch` tests one operand. Patterns become `Switch`, `If` (guards, ranges, templates through intrinsics) and `Let` of `Field`, `VariantField` and `UnionMember`.
- **Text.** `Interpolate` writes each value in the form of [lexical.interpolation.text].
- **Machines** (M3) are a sketch. `Machine.outcome` is a sum type that lowering makes, with one variant to stay, one to enter each state and one to reject. The machines track may change this part.

The lowering track also writes `tero_core::validate(&Program) -> Result<(), String>` (every ID in range, every local defined before use, `Yield` types match) and a stable text printer used by snapshot tests.

## 7. Tests

### 7.1 Conformance suite

The harvester reads every chapter file `spec/reference/NN-*.md` and takes each fenced ```tero block ([notation.examples]).

- **Key.** `<chapter stem>#<n>`, where n counts the `tero` blocks of the chapter from 1, such as `06-types#12`. A hash (FNV-1a, 8 hex digits) of the code detects a changed example.
- **Expectation.** The first line `// Valid` or `// Invalid: [id]`. Another first line makes the block unmarked: it is not a test. An Invalid ID not in the table is a Reference error and the example fails.
- **Context.** An unmarked block within three lines after a line that says "assume these declarations" holds the chapter's context declarations.
- **Placement.** A line `// In <path>:` starts a new file. `<path>` is a file (`billing/mod.tero`), a folder (`billing/invoices`) or `module <folder>`. A folder gets `<folder>/example.tero`. Code before any `// In` line goes to `app/example.tero`, or `app/example_test.tero` for tests.
- **Shape.** From the lines at column 0: tests, declarations (every line starts a declaration or closes one), machine items, or statements.
- **Project.** The base project in `conformance/project/` (layers `App`, `Adapters`, `Domain`; modules `app`, `mail`, `billing`), then the example's files over it. Then fixture declarations go into `<folder of the first file>/fixtures.tero`: every declaration of the chapter context and of `conformance/fixtures.tero` that the example mentions, and what those mention, except names the example declares itself. Build-file examples get no fixtures. When the example has no `fn main(`, `app/entry.tero` adds `fn main() -> ExitCode { return ExitCode.Success; }`.
- **Overrides.** `conformance/overrides.txt` has one line for each example that needs help: `<key> <hash> skip <reason>` or `<key> <hash> wrap <wrapper>`. A wrapper is `conformance/wrappers/<wrapper>.tero` with `{{example}}` where the example code goes. Statement and machine-item examples without an override are skipped. The test `overrides_match_current_examples` fails on an override whose key or hash no longer matches.
- **Pass.** Valid: the program compiles through `Stop::AfterCheck` with no diagnostic. Invalid: there is at least one diagnostic and every diagnostic is `Code::Rule(expected)`.
- **Ratchet.** `conformance/passing/<chapter>.txt` lists the keys that pass. `passing_examples_keep_passing` fails when a listed key fails or no longer exists, and prints newly passing keys. Add your keys in the same commit as the code that makes them pass.
- **Report.** `cargo run -p tero_conformance -- --failures` prints the table per chapter and the reason for every failure and skip.

Current harvest (skeleton): 214 Valid, 212 Invalid, 19 unmarked; 0 pass, 400 fail, 26 skipped.

### 7.2 Other layers

1. Unit tests inside each crate, for logic that is hard to reach through whole programs.
2. `programs/<name>/`: complete virtual projects. The test in `tero_driver/tests` compiles them. From M1 on, each has an `expected.core` snapshot made by the Core printer.
3. `tero_rules` tests: the table is current and agrees with the chapters.
4. `tero_library` test: bodiless declarations and intrinsics match.
5. `every_cited_rule_exists`.
6. The wasm build of `tero_driver`.

## 8. Open and Draft rules

**Draft rules: the compiler follows all 125.** They are:

- **lexical** (9): `lexical.space.indentation`, `lexical.name.single_letter`, `lexical.name.wildcard`, `lexical.number.no_space`, `lexical.string.escape_closed`, `lexical.string.brace`, `lexical.time.fraction`, `lexical.time.forms_only`, `lexical.time.at_digit`
- **modules** (21): `modules.module.order`, `modules.module.unique`, `modules.module.gap`, `modules.import.member`, `modules.path.plain`, `modules.path.project_reserved`, `modules.path.tero_reserved`, `modules.path.folder_case`, `modules.path.unknown`, `modules.path.package_root`, `modules.visible.chain`, `modules.visible.ancestor`, `modules.visible.package`, `modules.visible.declarations`, `modules.build.imports`, `modules.build.apart`, `modules.project.layer_variants`, `modules.project.package_unique`, `modules.uses.covers`, `modules.uses.own`, `modules.layer.packages`
- **names** (14): `names.case.state`, `names.case.type_parameter`, `names.case.layer`, `names.case.package`, `names.space.by_case`, `names.space.pascal_top`, `names.space.snake_top`, `names.space.member_unique`, `names.scope.module_order`, `names.scope.parameter`, `names.scope.block`, `names.scope.arm`, `names.shadow.function_value`, `names.keyword.reserved`
- **types** (13): `types.subtype.none`, `types.infer.unresolved`, `types.literal.int.fraction`, `types.record.complete`, `types.record.field.duplicate`, `types.record.spread.type`, `types.sum.variant.notype`, `types.variant.build`, `types.opaque.spread`, `types.opaque.pattern`, `types.generic.args.complete`, `types.collection.items`, `types.equality.time`
- **expressions** (11): `expressions.arithmetic.result_type`, `expressions.arithmetic.negate_overflow`, `expressions.arithmetic.brand_limits`, `expressions.arithmetic.brand_inner`, `expressions.comparison.result`, `expressions.comparison.same_type`, `expressions.comparison.variants`, `expressions.comparison.function_fields`, `expressions.logic.bool`, `expressions.pipe.placeholder_outside`, `expressions.interpolation.other_types`
- **bindings** (2): `bindings.block.fail.type`, `bindings.block.type`
- **matching** (9): `matching.arm.type`, `matching.arm.order`, `matching.record.all_fields`, `matching.or.same_names`, `matching.guard.bool`, `matching.coverage.by_values`, `matching.coverage.int_bounds`, `matching.coverage.arrays`, `matching.let.definition`
- **functions** (2): `functions.body.return_type`, `functions.tail.position`
- **capabilities** (9): `capabilities.effect.signature`, `capabilities.handler.complete`, `capabilities.handler.operation_arity`, `capabilities.handler.operation_body`, `capabilities.cleanup.unit`, `capabilities.with.statement_cleanup`, `capabilities.with.setup`, `capabilities.with.handler_needs`, `capabilities.lambda.receiver`
- **failures** (1): `failures.catch.error_type`
- **machines** (17): `machines.decl.rejection_type`, `machines.decl.needs_exact`, `machines.decl.no_fails`, `machines.initial.context_required`, `machines.context.not_in_initial`, `machines.state.start_one`, `machines.state.unique`, `machines.on.no_shadow`, `machines.target.fields`, `machines.set.fields`, `machines.reject.no_set`, `machines.reject.type`, `machines.reject.events_only`, `machines.capability.run_forms`, `machines.capability.run_needs`, `machines.capability.region_end`, `machines.wait_event.never`
- **tasks** (3): `tasks.within.limit_field`, `tasks.within.stop_point`, `tasks.cancel.no_form`
- **memory** (1): `memory.eval.statements`
- **host** (1): `host.clock.exact_duration`
- **prelude** (12): `prelude.time_zone.offset`, `prelude.time_zone.id`, `prelude.duration.more`, `prelude.date.more_fields`, `prelude.date.more`, `prelude.time_of_day.operations`, `prelude.date_time.more`, `prelude.zoned.more`, `prelude.instant.more`, `prelude.year_month.operations`, `prelude.month_day.operations`, `prelude.time.later`

Two Drafts touch Open rules: [lexical.string.escape_closed] makes a numeric escape an error, so [lexical.string.unicode_escape] never applies; [modules.uses.covers] and [modules.uses.own] are followed as written.

**Open rules.** The compiler doesn't decide them. The principle:

- Where the question is "is this form allowed, or what does it mean", the compiler rejects the form with `Diagnostic::undecided` (R).
- Where the question is only "is this also a compile error", the compiler reports nothing, because no binding rule forbids it (N).
- Where the question is about run-time behaviour and no compile-time form shows it, the compiler can't reject. It takes the conservative choice in the table and the owner must decide (O).
- Rules the front end doesn't meet before M3 are marked "later" and rejected at the first use (R).

| Rule | Action | What the compiler does |
|---|---|---|
| [lexical.source.line_end] | R | A carriage return outside a string is rejected. |
| [lexical.space.tab] | R | A tab outside strings and comments is rejected. |
| [lexical.name.letters] | R | A non-ASCII letter in a name is rejected. |
| [lexical.name.acronym] | R | A PascalCase name with a one-letter word followed by another word (`HTTPClient`) is rejected. A one-letter name (`T`) is fine. |
| [lexical.number.fraction_grouping] | R | `_` in a fraction is rejected. |
| [lexical.number.leading_zero] | R | A multi-digit integer part that starts with `0` is rejected. |
| [lexical.number.bases] | R | `0x`, `0o`, `0b` prefixes are rejected. |
| [lexical.number.exponent] | R | An exponent is rejected. |
| [lexical.string.close_brace] | R | A `}` that closes no interpolation is rejected. |
| [lexical.string.unicode_escape] | — | Covered by the Draft [lexical.string.escape_closed]. |
| [lexical.multi_line.blank_lines] | R | Rejected when counting blank or whitespace-only lines would change the common indentation. |
| [lexical.multi_line.escapes] | R | A backslash or a backtick inside a backtick string is rejected. |
| [lexical.multi_line.mixed_indent] | R | Indentation that mixes tabs and spaces is rejected. |
| [lexical.interpolation.spacing] | R | Whitespace inside interpolation braces is rejected. |
| [lexical.token.hash] | R | `#` followed by whitespace is rejected. |
| [modules.import.repeat] | R | A second import of one module in a file, or one name imported twice, is rejected. |
| [modules.import.unused] | N | No diagnostic. |
| [modules.path.relative] | R | A path that starts with `.` is rejected. |
| [modules.project.version_form] | R | Not reached: see [modules.project.source]. |
| [modules.project.source] | R | A non-empty `packages` list is rejected at its first item. |
| [modules.project.name_use] | N | The name is read and not used. |
| [modules.project.transitive] | R | Not reached: see [modules.project.source]. |
| [names.case.project] | N | The project name is not checked. |
| [names.unused.top_level] | N | No diagnostic. |
| [names.keyword.after_dot] | R | A keyword as a field name or an operation name is rejected (parser, resolver). A keyword as a namespace function name is accepted, as the prelude declares them (section 3.4). |
| [names.keyword.contextual_field] | R | A machine word after `.` inside a machine is rejected. |
| [types.record.spread.form] | R | More than one spread, or a spread that is not first, is rejected. One spread first is accepted, as every Valid example writes it. A useless spread gets no diagnostic. See gap 15. |
| [types.sum.variant.empty] | R | A variant with empty braces is rejected. |
| [types.variant.spread] | R | A spread in a variant value is rejected. |
| [types.brand.inner] | R | A brand of a type other than a primitive type is rejected. |
| [types.opaque.sum] | R | `opaque` on a sum type is rejected. |
| [types.generic.explicit] | R | Explicit type arguments are rejected where inference finds the same types without them, and on record values. |
| [types.array.spread.count] | R | More than one spread in an array value is rejected. |
| [types.map.duplicate] | R/O | Literal-equal keys or items in one map or set value are rejected. At run time the backend keeps the last entry; the owner must decide. |
| [types.nonzero.args] | R | `NonZero<T>` with `T` other than `Int`, `Float` or `Decimal` is rejected. |
| [expressions.arithmetic.nonzero] | R | Arithmetic on a `NonZero` operand is rejected. |
| [expressions.comparison.collections] | R | `==` and `!=` on a type that holds an `Array`, `Map` or `Set` are rejected. See gap 28. |
| [expressions.field.sum] | R | A field read on a sum type is rejected. |
| [expressions.function.inference_fails] | R | A function value whose parameter types nothing determines is rejected with this rule. |
| [bindings.block.empty] | R | A block with no statements is rejected. |
| [matching.match.scrutinee_literal] | R | A record or variant value with braces, not in parentheses, as the matched value is rejected. |
| [matching.literal.float] | R | A Float or Decimal literal pattern is rejected. |
| [matching.range.types] | — | The grammar allows Int bounds only. |
| [matching.range.empty] | R | `a..=b` with `a > b` is rejected. |
| [matching.variant.braces] | R | A variant that has fields, matched without braces, is rejected. |
| [matching.record.field_order] | N | No diagnostic. |
| [matching.brand.pattern] | R | A record pattern on a brand type is rejected. |
| [matching.array.rest_position] | R | `...` not last, or without a name, is rejected. |
| [matching.template.alone] | R | A template pattern that is only one placeholder is rejected. |
| [matching.several.or_rows] | — | The grammar has no row-level `\|`. |
| [functions.lines.order_in_line] | N | No diagnostic for order or repeats. |
| [functions.tail.handlers] | O | Not marked `tail` (section 6). |
| [functions.tail.function_values] | O | Not marked `tail` (section 6). |
| [capabilities.effect.generic] | R | Type parameters on `effect` are rejected. |
| [capabilities.tag.mixed] | R | A body that needs a capability both with and without a tag is rejected. |
| [capabilities.handler.setup_statements] | R | A setup statement other than `let` is rejected. |
| [capabilities.handler.machine_in_setup] | R | A machine operation in handler setup is rejected. |
| [capabilities.handler.parameter_names] | N | Names may differ. |
| [capabilities.cleanup.defect] | — | Not reached: no server in the playground. |
| [capabilities.with.placement] | R | `with` in a match arm block, a function value body or handler setup is rejected. |
| [capabilities.with.unused] | N | No diagnostic. |
| [failures.fail.unreachable] | N | No diagnostic. |
| [failures.try.extra] | N | No diagnostic. |
| [failures.catch.unknown] | N | No diagnostic; the type is left out of the result. |
| [failures.catch.nothing] | R | `catch` on a call that can't fail is rejected, because its error type is undefined. |
| [failures.union.fail] | R | `fail` of a union-typed value is rejected. |
| [failures.generic.union] | R | Filling a failure type parameter with a union or `Never` is rejected. |
| [failures.generic.report] | O | Reported at the use. |
| [failures.defect.list] | O | Only the listed defects exist. |
| [machines.decl.generic] | R | Later. |
| [machines.initial.unit] | R | Later. |
| [machines.state.unreachable] | N | Later. |
| [machines.state.item_order] | N | Later. |
| [machines.work.count] | R | Later: a second `work` in a state. |
| [machines.work.machines] | R | Later. |
| [machines.after.same_moment] | R | Later: a state with two `after` items. |
| [machines.after.not_positive] | R/O | Later: a literal duration that is not positive is rejected; the owner decides the run-time case. |
| [machines.capability.fake_form] | R | Later. |
| [machines.capability.other_region] | O | Later; owner. |
| [machines.done.type] | R | Later. |
| [machines.done.already_ended] | O | Later; owner. |
| [machines.address.equality] | R | Later. |
| [tasks.capability.handler_form] | R | Later. |
| [tasks.first.error_order] | O | Later; owner. |
| [tasks.first.empty] | O | Later; owner. |
| [tasks.within.late_value] | O | Later; owner. |
| [tasks.limit.type] | — | The `Tasks` declaration in 14 gives `limit: Int`; the compiler follows it. See gap 13. |
| [memory.scope.extent] | O | Backend: every `Block` is a scope. |
| [memory.scope.captured] | O | Backend. |
| [memory.copy.cost] | O | Backend. |
| [memory.machine.free] | O | Later. |
| [memory.defect.proven] | N | No diagnostic; the defect happens at run time. |
| [memory.defect.report] | O | The playground shows the rule ID and position. Owner. |
| [memory.defect.explicit] | — | No such form exists. |
| [host.clock.not_positive] | O | Later; owner. |
| [host.wasm] | R/O | `with native_console()` is accepted (the owner's M1 decision). Every other `native_*` handler is rejected with this rule until the owner lists what the playground provides. |
| [host.defect.response] | — | Not reached. |
| [host.boundary.validation] | — | Not reached. |
| [host.cancel.signal] | — | Not reached. |
| [host.net.fake] | R | Later. |

## 9. Tracks

Each track works in its own worktree and branch from `feat/compiler`. A track edits only the files it owns. "Done" means the listed conformance examples pass after integration with the other tracks of the same milestone, and the keys are in `conformance/passing/`.

| Track | Owns (files) | Rules (prefixes) | In → Out | M1 |
|---|---|---|---|---|
| T1 Lexer | `tero_lexer/src/*` except `token.rs` | `lexical.*` except `lexical.comma`, `lexical.end`, `lexical.token.angle`, `lexical.interpolation.printable`, `.not_printable`, `.text`; plus [types.literal.int.fraction] | `SourceFile` → `Vec<Token>` | yes: names, keywords, punctuation, Int, plain strings |
| T2 Parser | `tero_parser/src/*` | `lexical.comma`, `lexical.end`, `lexical.token.angle`, `expressions.precedence`, `expressions.logic.no_mixing`, `expressions.pipe` (form), `expressions.function.form`, `bindings.block.only`, `names.keyword`, `modules.import.top`, `modules.import.member`, `bindings.let.notype`, `bindings.let.immutable`, `types.value.immutable`, `functions.parameter.required`, `functions.parameter.no_patterns`, `functions.lines.position`, `expressions.call.no_dot_call`, `capabilities.with.fails_form`, `matching.template.separated`; `*.form` rules only as grammar fallback | tokens → `FileAst` | yes: imports, `type`, `fn`, `effect`, bodiless forms, `with`, calls, record, variant and array values, `return` |
| T3 Project | `tero_project/src/*` | `modules.*` except `modules.module.unique`, `modules.import.rename`, `modules.import.type_namespace`, `modules.import.top`, `modules.import.member` | `Program` → `ProjectGraph` | yes: build literals, `uses`, import targets |
| T4 Resolve | `tero_resolve/src/*` | `names.*` except `names.keyword`, `expressions.call.qualified`, `.function_value`, `functions.namespace`, `prelude.no_import`, `prelude.name_clash`, `modules.module.unique`, `modules.import.rename`, `modules.import.type_namespace` | → `Resolved` | yes: imports, prelude, members, locals |
| T5 Types | `tero_check/src/{collect,infer,whole_program}.rs` and `infer/` | `types.*`, `expressions.*` not owned above, `bindings.*` except `bindings.block.only`, `bindings.let.notype`, `bindings.let.immutable` and `bindings.constant`, `functions.*` except `functions.namespace` and `functions.tail`, `lexical.interpolation.printable`, `.not_printable` | → `TypedProgram` | yes: calls, literals, variants, records |
| T6 Matching | `tero_check/src/matching.rs`, `matching/`, `tero_lower/src/decision.rs` | `matching.*` | typed tree → diagnostics, decision trees | no |
| T7 Effects | `tero_check/src/{capabilities,failures,entry}.rs` | `capabilities.*`, `failures.*`, `host.entry`, `types.function.effects`, `expressions.function.effects` | → `bodies`, `function_values` | yes: `with` of a host handler, `main` rules, empty `needs` |
| T8 Values | `tero_check/src/constants.rs`, `tero_base/src/{decimal,calendar,text}.rs` (new) | `bindings.constant`, `types.decimal`, `lexical.interpolation.text`, compile-time library calls | → `constants`, value helpers for T1, T10 | no |
| T9 Library | `tero_library/**` | `prelude.*` Core tier, `library.*`, `host.console`, `prelude.build` | embedded files, intrinsic table | yes: what exists now |
| T10 Lowering | `tero_lower/src/*` except `decision.rs` and `machines.rs`, `tero_core/src/*` beyond the types | `functions.tail`, `memory.*` duties, `modules.program` | → `core::Program` | yes: `hello` end to end |
| T11 Harness | `tero_driver/**`, `tero_conformance/**`, `conformance/**` except `passing/` keys of other tracks, `programs/**` | `notation.examples` | fixtures, wrappers, overrides, snapshots | yes: `hello` snapshot |
| T12 Machines (M3) | `tero_check/src/machines.rs`, `tero_lower/src/machines.rs` | `machines.*` | | no |
| T13 Tasks and Clock (M3) | new files in `tero_check` and `tero_lower` | `tasks.*`, `host.clock` | | no |

Frozen shared files, changed only by `feat(contract)` commits: `tero_base/src/{span,source,diagnostic,value}.rs`, `tero_lexer/src/token.rs`, `tero_ast/src/lib.rs`, `tero_project`, `tero_resolve` and `tero_types` type definitions, `tero_core` type definitions, `tero_check/src/lib.rs`, `tero_library/src/intrinsic.rs` enums (T9 may add variants and entries).

**M1 done:** `programs/hello` compiles with no diagnostic. Its Core IR has an entry function with one `With` of the `Host(Console)` handler whose body calls operation `print` with a string literal and yields `ExitCode.Success`. The snapshot test `programs/hello/expected.core` passes. M1 needs T1, T2, T3, T4, T5, T7, T9, T10 and T11, each only as thin as `hello` needs.

**M2 done:** every Valid and Invalid example of chapters 3 to 12 passes, or has an override whose reason names a Reference error, an Open rule or a missing wrapper that T11 owes. The Core tier of chapter 17 is declared and lowers.

Done for a track in M2: every Invalid example whose rule is in the track's prefixes passes.

## 10. Gaps

Places where the Reference left me guessing, with the choice made.

1. **Rule counts.** `spec/README.md`, the heading of D.2 and Annex C say 101 Open and 236 Provisional. The rows of D.2 and the chapter headers give 100 Open and 237 Provisional; Annex C has 225 rows. One rule changed status without the counts. The tests follow the rows.
2. **No rule for a grammar mismatch.** No rule says that text that doesn't match the grammar is a compile error. The parser cites the `*.form` rule of the construct, else [notation.grammar], which is a notation rule and not in Annex B. The owner should add a rule such as "a program must match the grammar of Annex A".
3. **Not-implemented diagnostic.** `Code::NotImplemented` has no rule. It is temporary and disappears per milestone.
4. **Wasm host.** [host.target] allows WebAssembly. [host.wasm] is Open. Following the owner's M1 plan, `native_console` is accepted and the other `native_*` handlers are rejected with [host.wasm] until the owner lists them.
5. **Intrinsics.** The Reference has no way to mark a library function as built in. The compiler adds bodiless declarations to library files only.
6. **Prelude path.** The prelude has no module path. The compiler uses `#prelude` internally.
7. **`Clock` without import.** Examples in 16.1 and 17.16 use `Clock` without importing it, but [host.capability.module] puts it in `"@tero/host"`. These examples will fail; they are Reference errors.
8. **Examples are fragments.** Most examples need declarations they don't show. The harvest adds chapter context, fixtures, a base project and a `main` (section 7). A Valid example is valid only in that project.
9. **`main` in a fixture project.** [host.entry.count] needs one `main`, so the harvest adds one. Its effect on examples that test `main` is avoided by the `fn main(` test.
10. **`fn main() -> Int`.** `MainDecl` in Annex A can't parse it, but the chapter's example expects [host.entry.main]. The parser treats `main` as a `FunctionDecl`.
11. **Most negative Int.** `-9_223_372_036_854_775_808i` in an expression is unary minus on an out-of-range literal, so [lexical.number.range] rejects it. In a pattern it is valid ([lexical.number.negative]). Programs use `Int.min_value()`, which is Common tier.
12. **Annex A vs Open rules.** `IntBound` already makes range patterns Int-only ([matching.range.types] is Open) and `"-" NumberLiteral` allows Float and Decimal literal patterns ([matching.literal.float] is Open). The compiler follows the Open rules (rejects Float and Decimal patterns).
13. **Tasks limit.** [tasks.limit.type] is Open, but the `Tasks` declaration in chapter 14 gives `limit: Int`. The compiler follows the declaration.
14. **Escapes.** [lexical.string.unicode_escape] is Open while the Draft [lexical.string.escape_closed] already rejects other escapes. The compiler follows the Draft.
15. **Record spreads.** [types.record.spread.form] is Open, but the Valid examples need one spread, written first: `Invoice { ...invoice, amount }`. The compiler accepts exactly that form and rejects the others.
16. **Tail calls inside `with` and of function values.** Open, and they can't be rejected without rejecting almost every `main`. The IR doesn't mark them as tail calls. The owner must decide, because with no loops the stack depth matters.
17. **Run-time Open rules** can't be rejected at compile time: [memory.defect.report], [types.map.duplicate] for computed keys, the machine and task timing rules. The table in section 8 gives the conservative choice; each needs the owner.
18. **`catch` on a call that can't fail.** Its type needs an error type, so the compiler can't say "no diagnostic" for [failures.catch.nothing]; it rejects.
19. **Annex C rows cut short.** An unescaped `|` cuts the question text of [types.sum.variant.empty] and [matching.several.or_rows].
20. **Missing project file.** The source map keeps file 0 for `project.tero` even when it is missing, so the diagnostic for [modules.project.file] has a span.
21. **Contextual keywords.** The lexer can't know it is inside a `machine`, so the machine words are names in the token stream and the parser reserves them ([names.keyword.contextual_inside]).
22. **`// In` lines.** Examples write `// In app/mod.tero:`, `// In billing/invoices:` and `// In module billing/reminders:`. Notation 2.5 doesn't define them. The harvest reads all three.
23. **Duties.** Annex B lists only rules a program can break. Every other rule has `Kind::Duty` in the table.
24. **No rule for an unsupported host capability.** The compiler uses [host.wasm] with `Code::Undecided`.
25. **Function types carry no capabilities** ([types.function.effects]), so suspension of closure calls is decided over the whole program and is conservative.
26. **Machine IR.** Chapter 13 gives behaviour, not representation. The Core IR shape for machines is a sketch for M3.
27. **Library tables mix tiers.** M2 implements the Core tier only, as [prelude.library.tiers] allows ("Core first").
28. **`==` on collections** is Open ([expressions.comparison.collections]). Map keys and set items of collection types, `Array.contains` on nested arrays and the `Expect` checks all need it. Rejecting it blocks many programs. This is the most urgent owner decision for M2.
