# Tero compiler contract

Status: skeleton for M1 and M2, amended after review 1. Branch `feat/compiler`.

This contract is the only shared understanding between the tracks that build the first Tero compiler. Read it fully before you change code.

## Changes since 7d3a9b2

Read this first if your branch started from `7d3a9b2`. The amendment answers review 1 (`contract-review-1.md`); section 11 gives the verdict on each finding.

### Shared types

- `tero_base`: `StringPart::Interpolation.path` is `Vec<PathSegment>` (text and span of each name). `TimeValue` has all nine time types and is no longer `Copy`; new `DurationValue`. New `BuildMode`. `SourceMap::from_project` takes a `BuildMode`; in `BuildMode::Program` test files stay in the map with the new `Origin::Excluded` and are not lexed. `Code::Unsupported` is new. New constructors `Diagnostic::syntax` and `Diagnostic::unsupported`. `Pass` has `Tests` and `Tasks`. New modules `calendar` (frozen), `decimal` and `text` (empty, owned by T8).
- `tero_rules`: `Kind::Duty` is now `Kind::Uncatalogued`.
- `tero_ast`: new `Text`, `TextPart`, `Template`, `TemplatePart`; `Literal::String(Text)`; `PatternKind::Template(Template)`. `Outcome` is gone: `OnItem.outcome` and `AfterItem.outcome` are `Expr`; new `ExprKind::Reject`. `TestDecl.name` and `SuiteCase.name` are `String` with `name_span`. New module `tero_ast::visit`.
- `tero_resolve`: `Res::Field` is gone; the checker resolves fields into `TypedProgram.fields`. The binders of all alternatives of an or-pattern map to one `LocalId`.
- `tero_types`: `Ty::Var` and `VarId` are gone (inference keeps its own variables). New `Ty::FinalSnapshot`. Unions are made only by `TypeTable::union` (canonical order, no duplicates). `Builtins` has the time, machine and task types. `CallInfo.implicit_needs` is new. `CatchInfo.error`, `CatchError`, `FieldRef`, `ObligationKind`, `Obligation`, `ParamObligation`, `Use` and the decision plan types (`DecisionPlan`, `Decision`, `Place`, `Projection`, `Constructor`, `Test`, `TemplatePiece`, `Binding`) are new. `TypedProgram` gains `constant_types`, `fields`, `operation_impls`, `matches`, `obligations`, `param_obligations` and `uses`; `instances` is renamed `reachable`.
- `tero_check`: every pass takes `&mut TypedProgram`. `CheckInput.mode` is new. New passes `tests` and `tasks`; `whole_program` runs last. `matching`, `constants`, `tests`, `tasks` and `machines` report `NotImplemented` only when the user program has their constructs. `catch_result` has a new, implemented signature.
- `tero_library`: depends on `tero_rules`. `IntrinsicEntry.defects`, `host_defects`, `intrinsic_entry`. `HostCapability::Tasks`. New intrinsic types for time, `Machine`, `Address`, `Snapshot`; new `IntrinsicFunction::MatchTemplate`. New library files: `prelude/failures.tero`, `prelude/time.tero`, `prelude/machines.tero` (with `effect Tasks`), `host/tasks.tero`.
- `tero_driver`: `compile(project, mode, stop)` and `sources_for(project, mode)`.
- `tero_lower`: `LowerInput.mode`; new frozen `FunctionBuilder`, `BlockBuilder`, `TypeMap`; pre-registered modules `decision`, `machines`, `tasks`.

### Core IR changes

For the backend contract (`track/backend-contract`):

1. `Program` gains `tests: Vec<TestEntry>`, `suites: Vec<SuiteDef>` and `undecided: Vec<UndecidedUse>`; new `SuiteId`.
2. `Function` gains `instance: InstanceKey` (source, type arguments, one suspension bit per function-typed parameter) and `tail_group: Option<u32>`.
3. `FunctionKind`: `Test`, `SuiteCase`; `Operation { handler, slot }`; `MachineStep` is replaced by `MachineOnEvent`, `MachineTimerDuration`, `MachineTimerOutcome`, `MachineWorkStart`, `MachineWorkOutcome`.
4. `LocalDecl.ownership: Ownership` (`Scalar`, `Borrowed`, `Owned`).
5. `Block.scope: ScopeKind` (`Source` or `Synthetic`). `Stmt::Let` has a `span`.
6. `BlockEnd::TailCall(TailCall)` with `arg_modes: Vec<ArgMode>` (`Scalar`, `Borrowed`, `OwnedPassThrough`, `Fresh`, `Reuses(local)`). `Call.tail` is removed: a tail call is the node, not a flag.
7. `Operand::Local { local, last_use }`.
8. New expressions: `ArrayItem`, `ArraySlice` (array patterns), `MatchTemplate`, `Grow { op: GrowOp, consumes }` (append, prepend, concat, map and set insert), `RecordUpdate { consumes }`, `Check` (suite checks in test builds). New `ArrayIndex`, `TemplatePiece`, `GrowOp`.
9. `Call.defects: Vec<RuleId>`; `UNIVERSAL_DEFECTS`.
10. `FailAction::Map.suspends`; `With.suspends`.
11. `Capability.host: Option<HostCapability>`; `OperationSig.declaration_index`, `type_args`, `implicit_evidence`.
12. `tero_core::validate` exists (ranges only so far; T10 extends it).

### Core IR changes after the backend contract

Answers to `BACKEND.md` §12.2 (R1 to R10):

13. `Stmt::Do` is `Do { value, span }` (R10). `BlockBuilder::run` takes a span.
14. `FailAction::Map` holds `mapper: FunctionId`, `captures` and `evidence` instead of an operand (R2).
15. New `Expr::Undecided { rule, span, operation }` (R8).
16. `Machine.params: Vec<TypeId>` is `Machine.parameters: TypeId`, a record (R7).
17. New `tero_core::host_operation_waits` (R5).
18. `Function.tail_group` is now defined as connected components with edge direction ignored, so a `TailCall` never leaves its group (§12.1 point 2).

No shared type that T3, T4, T9 or T11 consume changed.

After M4 plain tests:

19. `Call.type_args: Vec<TypeId>` holds the instantiated type arguments of a call to an intrinsic, in declaration order, and is empty for every other callee. A backend that needs the type an intrinsic works on, such as `Expect.equal<T>` for a brand over `Int`, reads it here and does not guess it from the operands, which a literal or a brand construction erases. `tero_core::validate` checks that the types exist and that no other callee has any.
20. A function in `CALL_SITE_TEXT_ARGUMENTS` has one parameter more than its declaration, and each call to it passes one more argument, a string literal with the text of the argument it quotes. `tero_core::validate` sees an ordinary function with an ordinary call.

### Rule assignments

- `rule-owners.txt` now gives every one of the 414 Annex B rules exactly one track and milestone, and a test checks it. It overrides the prefixes of section 9 where they differ.
- T2 (parser) owns the rules only the parser can see: [lexical.token.angle], [bindings.let.notype], [bindings.let.immutable], [types.value.immutable], [functions.parameter.required], [functions.parameter.no_patterns], [functions.lines.position], [expressions.call.no_dot_call], [modules.import.member], [modules.import.top], [capabilities.with.fails_form], [matching.template.separated], [bindings.block.only], [expressions.logic.no_mixing], [expressions.function.form], the comma, terminator, precedence, pipe-form and keyword rules, and the parser rejections of section 8.
- T1 (lexer) owns [types.literal.int.fraction] and no longer owns [lexical.token.angle].
- Keywords after a dot: section 3.4. A keyword as a namespace function name (`NonZero.from`) is accepted; as a field or operation name it is undecided.
- The grammar fallback is `Diagnostic::syntax` (3.2). It never cites an Open rule.
- New track T14 (tests, after M3). Defects moved to T10 (lowering) except intrinsic and host defects (T9).
- Passing lists are per track: `conformance/passing/<track>.txt`.
- `tero_driver/tests/walking_skeleton.rs` checks that `hello` breaks no rule; it doesn't expect any pass to be missing.

### Roots

- `tero_base::Roots` is `Entry` (the default) or `Every`. `CheckInput.roots` and `LowerInput.roots` carry it; `tero_driver::compile_rooted` takes it, and `compile` is `compile_rooted` with `Roots::Entry`.
- `Roots::Entry` is a normal build: `main` (and every test in a test build) is the only root, and what it doesn't reach is dropped ([modules.program.drop_unused]).
- `Roots::Every` is for the conformance harness and tests. It makes every user function, handler, handler group and constant a root; section 7.1 says how generic functions are instantiated. A normal build never uses it.

## 0. Rules for every track

1. The Reference in `spec/` decides. When the code and the Reference disagree, the code is wrong. Do not edit `spec/` or `examples/`. Report a Reference error in your track report.
2. Follow `AGENTS.md`: no code comments, conventional commits, linear history, never push.
3. Every diagnostic names one rule ID (section 3). There are no generic errors.
4. Do not decide an Open rule. Section 8 says what the compiler does for each Open rule. Follow Draft rules. Section 12 lists what waits for the language owner.
5. The core crates use no file system, no threads, no clock and no external crates. They build for the host and for `wasm32-unknown-unknown`.
6. Edit only the files your track owns (section 9.3). The shared types and the frozen interfaces in this contract change only by a separate commit `feat(contract): ...` that changes the type and this file and nothing else, listed in your report. The integrator applies these commits first.
7. Before you finish: `cargo build`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` and `cargo build --target wasm32-unknown-unknown -p tero_driver` pass. Use `CARGO_BUILD_JOBS=4`. Run `cargo clean` when you finish.

The code blocks in this contract are copied from the skeleton without their `impl` blocks and functions. The source is authoritative.

## 1. Crate layout

The workspace is `compiler/`. Every crate is in `compiler/crates/`.

| Crate | Single responsibility | May depend on |
|---|---|---|
| `tero_rules` | The table of all 991 rule IDs, their status, kind and section, with one constant per rule. | nothing |
| `tero_base` | Spans, the virtual project, build modes, the source map, diagnostics, literal values, calendar, decimal and text helpers. | rules |
| `tero_library` | The prelude and standard modules as embedded Tero source, the intrinsic table and the defect catalogue. | rules |
| `tero_lexer` | Tokens and the lexer. | base, rules |
| `tero_ast` | The syntax tree types and a read-only visitor. | base |
| `tero_parser` | Tokens to syntax tree, and every rule only the parser can see. | base, rules, lexer, ast |
| `tero_project` | Build files, the module graph, imports, visibility, `uses`, layers, cycles, packages. | base, rules, ast, library |
| `tero_resolve` | Definitions, scopes, name resolution, shadowing and unused names. | base, rules, ast, library, project |
| `tero_types` | Type representation, the typed side tables and the decision plan. No logic beyond interning. | base, rules, ast, resolve |
| `tero_check` | All static checks after resolution, as ordered passes. | base, rules, ast, library, project, resolve, types |
| `tero_core` | The Core IR types, the defect constants, the printer and the validator. | base, rules, library |
| `tero_lower` | Checked program to Core IR. | base, rules, ast, library, project, resolve, types, core |
| `tero_driver` | The public API: virtual project and build mode in, diagnostics and Core IR out. | all crates above |
| `tero_conformance` | Host-only. Harvests the Reference examples and runs them. Uses `std::fs`. | base, rules, driver |

Other files:

- `compiler/rule-owners.txt`: one line `<rule> <track> <milestone>` for each Annex B rule.
- `compiler/conformance/`: the data of the conformance suite (section 7).
- `compiler/programs/<name>/`: complete virtual projects used as end-to-end tests. `programs/hello` is the M1 program.

## 2. Pipeline

```
VirtualProject + BuildMode ─▶ SourceMap ─▶ lex ─▶ parse ─▶ build_graph ─▶ resolve ─▶ check ─▶ lower ─▶ core::Program
                               (+ library)   per file  per file   ProjectGraph   Resolved   TypedProgram
```

`tero_driver::compile(project, mode, stop)` runs:

1. `sources_for(project, mode)`. File 0 is always `project.tero`; when it is absent, file 0 is empty with `Origin::Missing` and the project track reports [modules.project.file] at its start. User files follow in path order. In `BuildMode::Program`, test files are present with `Origin::Excluded` ([host.test.form]: normal builds leave them out); the project track can still see that a test-only module exists. Then the library files of `tero_library::FILES`.
2. `tero_lexer::lex` for each file that is neither missing nor excluded.
3. `tero_parser::parse` for each lexed file. One `NodeIdGen` serves all files.
4. `tero_project::build_graph`, 5. `tero_resolve::resolve`, 6. `tero_check::check`, 7. `tero_lower::lower`.

The driver stops after the first phase that adds a diagnostic. Inside `check`, all passes run; a pass that meets `Ty::Error` or a missing side-table entry skips that node and reports nothing about it.

`BuildMode::Tests { integration }` includes test files, makes `test`, `suite` and `check` available, and roots lowering at every test as well as `main` ([host.test.run]).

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
pub enum BuildMode {
    Program,
    Tests { integration: bool },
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
    Excluded,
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

- `Decimal` is `coefficient × 10^-scale`, sign apart, so `2.50d` keeps scale 2. The scale runs from 0 to 28 and a literal with more places is a compile error ([types.decimal.precision]).
- `StringPart::Interpolation.start`/`end` are the byte offsets of `{` and one past `}`; each `PathSegment` has the span of one name.
- `TimeValue` has one variant per time type ([prelude.time.types]). Literals give only `Date`, `Time`, `DateTime` and `Instant` ([lexical.time.form]); the rest serve constants such as `Duration.seconds(5i)` ([bindings.constant.compile_time]).
- `Value` is a compile-time value. Records and variants list fields in declaration order; maps and sets keep insertion order.
- `tero_base::calendar` (frozen) gives `is_leap_year` and `days_in_month` for [lexical.time.checked].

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

The lexer guarantees:

- Comments are dropped and count as whitespace. `space_before` is true when whitespace, a line break or a comment comes directly before the token.
- `line` and `end_line` are the 0-based lines of the first and last byte.
- A keyword is `TokenKind::Keyword` only when `Keyword::reserved_in(mode)`; otherwise it is a `SnakeName`. Machine words are always `SnakeName`; the parser reserves them inside a `machine` ([names.keyword.contextual_inside]). A keyword after `.` is still a keyword token; the parser decides (3.4).
- `Int` holds the magnitude; the lexer reports a magnitude above 2^63 ([lexical.number.range]) and the parser reports 2^63 unless it is a negative pattern literal. `1.5i` is reported by the lexer with [types.literal.int.fraction].
- A string token is split into text and interpolations, escapes applied, backtick indentation removed. The parser turns it into `ast::Text` or `ast::Template`.
- `Time` is checked against the calendar ([lexical.time.checked]). The last token is `Eof`.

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
pub struct ArrayRest {
    pub name: Option<Name>,
    pub position: usize,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeBound {
    Int(i128),
    Decimal(Decimal),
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
```

Conventions:

- Every `Name`, `Expr`, `Pattern`, `TypeExpr` and `WithClause` has a `NodeId`, unique in the program.
- `fn main` is an ordinary `FunctionDecl` ([host.entry.main] is a checker rule). Build files parse with the full grammar plus `project` and `module` as function names; the project track checks [modules.build.form], [modules.build.literal] and [modules.build.other].
- `body: None` occurs only in library files (section 4).
- `ExprKind::Paren` stays in the tree ([expressions.logic.no_mixing], [matching.match.scrutinee_literal]).
- A string expression is `Literal::String(Text)`. An interpolation is `TextPart::Interpolation { root, fields }`: the resolver resolves `root`, the checker resolves each of `fields` into `TypedProgram.fields`. A string pattern with placeholders is `PatternKind::Template`; each `TemplatePart::Placeholder` is a binder. A string pattern without placeholders is `PatternKind::Literal`.
- A machine outcome is an `Expr`: `Transition`, `Reject`, or a `Match` whose arms give those ([machines.target.type], [machines.outcome.match]). The checker enforces placement and [machines.reject.events_only].
- `tero_ast::visit` walks every item, statement, expression and pattern in source order.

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

- The prelude and each standard module are modules with `ModuleKind::Standard`: `#prelude`, `@tero/build`, `@tero/host`, `@tero/json`, `@tero/test`. `#` can't appear in a user path.
- `file_modules` maps every source, test and library file to its module; build files map to none ([modules.build.apart]). `imports` has one entry per import that names an existing, visible, listed module. `layer` is `None` for standard modules ([modules.layer.packages]).
- A module whose files are all test files is test-only ([host.test.form]); importing it from a source file is reported with [host.test.form].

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

- `names`: the `Name.id` of every name that refers to a definition or a local, including interpolation roots, callee names, type and variant names, capability and tag names, handler names, transition targets and import items. Field names are left to the checker.
- `binders`: the `Name.id` of every binding site, including template placeholders, to its `LocalId`. All alternatives of one or-pattern map the same name to one `LocalId`.
- `members`: `(namespace, name)` for `fn Type.name` and `(effect, operation)`.
- A keyword-named call `Cap.kw(...)` that resolves to an operation is rejected here with [names.keyword.after_dot] (3.4).

### 2.7 Typed program

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TyId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Named { def: DefId, args: Vec<TyId> },
    Function { params: Vec<TyId>, result: TyId },
    Param { owner: DefId, index: u32 },
    Union(Vec<TyId>),
    FinalSnapshot { machine: DefId },
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnionError {
    Duplicate(TyId),
    NotASumType(TyId),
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
    pub instant: DefId,
    pub zoned_date_time: DefId,
    pub date_time: DefId,
    pub date: DefId,
    pub time: DefId,
    pub year_month: DefId,
    pub month_day: DefId,
    pub duration: DefId,
    pub time_zone: DefId,
    pub machine: DefId,
    pub address: DefId,
    pub snapshot: DefId,
    pub tasks: DefId,
    pub timed_out: DefId,
    pub machine_ended: DefId,
    pub temporal_failure: DefId,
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
pub struct FieldRef {
    pub owner: DefId,
    pub index: u32,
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
    pub implicit_needs: Vec<CapRef>,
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
    pub error: TyId,
    pub result: TyId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatchError {
    NothingToCatch,
    NotFailedWith(Vec<TyId>),
    Union(UnionError),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BodyFacts {
    pub uses: BTreeSet<CapRef>,
    pub fails: BTreeSet<TyId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ObligationKind {
    NoFunctionInside,
    SumType,
    NoForeignOpaque,
    Generatable,
    NonZeroArgument,
    BuiltinOrdering,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Obligation {
    pub kind: ObligationKind,
    pub ty: TyId,
    pub rule: RuleId,
    pub owner: DefId,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamObligation {
    pub kind: ObligationKind,
    pub param: u32,
    pub rule: RuleId,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Instance {
    pub def: DefId,
    pub type_args: Vec<TyId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub instance: Instance,
    pub caller: DefId,
    pub site: NodeId,
    pub span: Span,
}

#[derive(Clone, Debug, Default)]
pub struct TypedProgram {
    pub types: TypeTable,
    pub builtins: Option<Builtins>,
    pub type_defs: HashMap<DefId, TypeDefInfo>,
    pub signatures: HashMap<DefId, FnSig>,
    pub constant_types: HashMap<DefId, TyId>,
    pub expr_types: HashMap<NodeId, TyId>,
    pub pattern_types: HashMap<NodeId, TyId>,
    pub local_types: HashMap<LocalId, TyId>,
    pub fields: HashMap<NodeId, FieldRef>,
    pub calls: HashMap<NodeId, CallInfo>,
    pub withs: HashMap<NodeId, WithInfo>,
    pub catches: HashMap<NodeId, CatchInfo>,
    pub operation_impls: HashMap<NodeId, DefId>,
    pub matches: HashMap<NodeId, DecisionPlan>,
    pub bodies: HashMap<DefId, BodyFacts>,
    pub function_values: HashMap<NodeId, BodyFacts>,
    pub constants: HashMap<DefId, Value>,
    pub obligations: Vec<Obligation>,
    pub param_obligations: HashMap<DefId, Vec<ParamObligation>>,
    pub uses: Vec<Use>,
    pub reachable: Vec<Instance>,
}
```

```rust
#[derive(Clone, Debug, PartialEq)]
pub struct DecisionPlan {
    pub scrutinees: Vec<TyId>,
    pub arms: u32,
    pub templates: Vec<Vec<TemplatePiece>>,
    pub tree: Decision,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Decision {
    Unreachable,
    Arm {
        arm: u32,
        bindings: Vec<Binding>,
        guarded: bool,
        otherwise: Option<Box<Decision>>,
    },
    Switch {
        place: Place,
        cases: Vec<(Constructor, Decision)>,
        default: Option<Box<Decision>>,
    },
    Test {
        place: Place,
        test: Test,
        then: Box<Decision>,
        otherwise: Box<Decision>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    pub local: LocalId,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub scrutinee: u32,
    pub path: Vec<Projection>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Projection {
    Field(u32),
    VariantField { variant: u32, field: u32 },
    UnionMember(u32),
    BrandValue,
    ArrayItem(u32),
    ArrayItemFromEnd(u32),
    ArrayRest { skip_front: u32, skip_back: u32 },
    TemplateCapture { template: u32, capture: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Constructor {
    Bool(bool),
    Variant(u32),
    UnionMember(u32),
    ArrayLength { length: u32, or_more: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Test {
    Equal(Value),
    IntRange { low: i64, high: i64 },
    DecimalRange { low: Decimal, high: Decimal },
    Template(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TemplatePiece {
    Text(String),
    Capture,
}
```

- Primitive and prelude types are `Ty::Named` with the `DefId` of their prelude declaration; `Builtins` holds these IDs.
- `TypeTable` holds no inference variables. `infer` keeps its own variables and writes only final types.
- A union is made only by `TypeTable::union`: members sorted by `union_key`, a duplicate rejected ([failures.union.identity]), a single member returned as itself. Core keeps this member order for `InjectUnion`, `UnionMember` and switches.
- Keys: `expr_types` every `Expr.id`; `pattern_types` every `Pattern.id`; `fields` the `Name.id` of every field name (field reads, interpolation fields, field inits, field patterns, `set` clauses, transition fields); `calls` every `ExprKind::Call`; `withs` every `WithClause.id`; `catches` every `Catch`, `CatchBlock` and `Try` over a `Catch`; `operation_impls` the `OperationImpl.name.id`; `matches` the `Expr.id` of a `match`, the `Pattern.id` of a refutable-checked `let` and of an `on` line, and the `Expr.id` of a work call; `function_values` every `ExprKind::Function`; `bodies`, `signatures`, `constant_types`, `constants` and `param_obligations` by `DefId`.
- `CallInfo.implicit_needs` lists capabilities a call needs beyond its signature: `Clock` for `Tasks.within` ([tasks.within.clock]).
- `uses` is every instantiation written anywhere in source, reachable or not. `reachable` is the set of instances lowering emits.

## 3. Diagnostics

### 3.1 The rule table

`tero_rules` holds a checked-in generated file, `crates/tero_rules/src/generated.rs`, made by `tero_rules::render_table` from Annex D.2 (ID, status, section) and Annex B (kind). A rule not in Annex B has `Kind::Uncatalogued`; that doesn't mean it can't be broken (question 10). `generated_table_matches_the_reference` fails when the file is stale (`TERO_REGENERATE=1 cargo test -p tero_rules` writes it); `chapter_headers_match_the_index` checks the chapters against D.2.

A checked-in file keeps the core crates free of build-time file access and shows a Reference change as a reviewable diff. Each rule is a constant whose path is its ID (`tero_rules::lexical::number::SUFFIX`, `tero_rules::failures::r#try::MARKED`), so code that cites a missing ID doesn't compile. `every_cited_rule_exists` also scans `.md`, `.txt`, `.tero` files and `.rs` string literals under `compiler/`.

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
    Tests,
    Tasks,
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

- `Diagnostic::rule(rule, span, message)`: a broken rule. Asserts that the rule is Approved, Provisional or Draft.
- `Diagnostic::undecided(rule, span, construct)`: a well-formed construct whose rule is Open (section 8). Asserts that the rule is Open.
- `Diagnostic::syntax(form, span, message)`: text that doesn't fit the grammar. `form` is the `*.form` rule of the construct being parsed, if any; when it is `None` or doesn't bind, the diagnostic cites [notation.grammar]. It never panics (gap 2).
- `Diagnostic::unsupported(rule, span, what)`: the compiler can't yet do what a binding rule requires. Not a language rule; every use is listed in section 12.
- `Diagnostic::not_implemented(pass, span)`: only while a pass is missing, and only when the program uses what the pass checks.
- The span is the smallest part of the source that breaks the rule; labels mark the other parts. The message is one plain sentence about this program, without the rule ID.

### 3.3 Run-time defects

Every place that can stop the program names its rule in the Core IR:

- `Expr::Prim.defect` for primitive checks such as [memory.defect.overflow].
- `Call.defects` for a call to an intrinsic (`IntrinsicEntry.defects`, such as [prelude.int.defects] for `Int.abs`) or to an operation of a host capability (`tero_library::host_defects`, such as [host.console.no_fail]).
- `tero_core::UNIVERSAL_DEFECTS` ([memory.defect.memory], [functions.recursion.stack]) can happen at any `Stmt::Let` or `Call`; the backend reports the span of the nearest one.
- [host.entry.exit_code] is reported at the span of the entry function.

`tero_core::validate` checks that every intrinsic call carries its catalogue defects. For `Never.unreachable`, report [memory.defect.explicit], the exact String argument and `Call.span`. What else a backend prints, and the exit status, are Open ([memory.defect.report]).

### 3.4 Keywords after a dot

[names.keyword.after_dot] (decided, Provisional) says a keyword can't be a **field or operation** name. The prelude itself declares namespace functions named by keywords: `NonZero.from` ([prelude.nonzero.signature]), the time `from` functions ([prelude.time.from], [prelude.time_zone.from]) and `Option.or`. So:

- A keyword is accepted as a namespace function name, in `fn Type.from(...)` and in `Type.from(...)`.
- A keyword as a field name, in a declaration or after `.` on a value, is a compile error under [names.keyword.after_dot] (Provisional), reported by the parser.
- A keyword as an operation name is a compile error under the same rule: by the parser in an `effect` declaration, and by the resolver when `Cap.kw(...)` resolves to an operation.

### 3.5 Which rule when several apply

- A phase reports only what it owns; the driver stops at the first phase with diagnostics, so a later phase never reports on text an earlier phase rejected. The parser reports [matching.template.separated], so the resolver never sees the unused placeholder of 09#18.
- A value that only a guarded arm covers is [matching.guard.no_coverage]; any other missing value is [matching.coverage.complete].
- A refutable `let` pattern is [bindings.let.pattern]. The Reference also cites [matching.let.definition] for the same fault (09#30); `conformance/equivalent.txt` accepts either (question 16).
- A failure missing from `fails` is [failures.fails.complete] at the call or `fail`; one listed but unused is [failures.fails.used] at the `fails` line. The same shape holds for `needs`.

## 4. Prelude and standard modules

The library is Tero source embedded in `tero_library` (`src/tero/<module>/<section>.tero`), listed in `tero_library::FILES`. It goes through the same lexer, parser, resolver and checker as user code.

Library files may use one extra form, a bodiless declaration ending with `;`: `type Array<T>;`, `fn Int.abs(value: Int) -> Int;`, `handler native_console() -> Console;`. Each has exactly one entry in `tero_library::INTRINSICS`, keyed by module and qualified name; the test `every_bodiless_declaration_has_one_intrinsic` uses a declaration-aware scanner, so `type Primary = {};` is not bodiless.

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
```

- Copy each signature from the Reference table unchanged, one file per Reference section.
- A function that Tero can express is written in Tero with a body and checked like user code. A function that can't is bodiless with an `IntrinsicFunction` and its `defects`.
- Host handlers (`native_*`) are bodiless with `Intrinsic::NativeHandler`. `Tasks` is the prelude effect of [tasks.signature.exact]; `native_tasks` is its host handler.
- These rules don't apply inside library files: [names.unused.binding], [names.unused.parameter], [prelude.name_clash], [host.entry.real_handlers], [modules.layer.downward].
- Prelude names are in scope everywhere ([prelude.no_import]); standard modules are imported by path ([modules.path.standard]) and listed in `uses` ([modules.uses.list]).
- **Internal functions.** A library function that the Reference does not list, such as the accumulator loop of `Array.map`, is a free function named in `tero_library::INTERNAL_FUNCTIONS` (module and name). The resolver keeps such a function out of the module's top-level names: only library source files can resolve it, so a user program, a user import and a qualified call get the diagnostic of an unknown name, a user may declare the same name, and [prelude.name_clash] doesn't see it. Its body is checked like any library body, and the test `tests/reference.rs` requires every unlisted library function to be in the table and no Reference text to name one. The names of internal functions appear in Core and in library source positions only; a defect inside one is reported with its rule and the library source position, as a defect inside a public library function is.
- **Call-site text.** A library function listed in `tero_library::CALL_SITE_TEXT_ARGUMENTS` (module, qualified name, argument position) takes one more `String` parameter in Core than it declares, after the declared ones. A call to it passes the source text of the argument at that position, exactly as written between the first and last character of the argument, as a `Literal::String`; the body reads the value with the internal intrinsic `expect_call_source()`, which lowers to that parameter. `Expect.every` and `Expect.some` use it for the predicate that [host.test.expect_failure] requires in `expected`. They are written in Tero because their callback may suspend; `expect_literal<T>(value: T) -> String` is the internal intrinsic that writes an item as Tero literal text ([host.test.report]), and `Call.type_args` holds `T`.

The signatures stay in Tero syntax, so a reviewer compares them with the Reference line by line; library and user code share one checker; the intrinsic table is the only place where Rust gives meaning to a name.

## 5. Type checking

```rust
mod capabilities;
mod collect;
mod constants;
mod entry;
mod failures;
mod infer;
mod machines;
mod matching;
mod tasks;
mod tests;
mod whole_program;

use tero_ast::visit::{Visit, walk_file};
use tero_ast::{Expr, ExprKind, Item, PatternKind, Program, Stmt};
use tero_base::{BuildMode, Diagnostic, Diagnostics, FileId, Origin, Pass, SourceMap, Span};
use tero_project::ProjectGraph;
use tero_resolve::Resolved;
use tero_types::TypedProgram;

pub use failures::catch_result;

pub struct CheckInput<'a> {
    pub sources: &'a SourceMap,
    pub program: &'a Program,
    pub graph: &'a ProjectGraph,
    pub resolved: &'a Resolved,
    pub mode: BuildMode,
}

impl CheckInput<'_> {
    pub fn anchor(&self) -> Span {
        Span::start_of(self.sources.project_file().id)
    }

    pub fn is_user_file(&self, file: FileId) -> bool {
        self.sources.get(file).origin == Origin::User
    }

    fn not_implemented(&self, pass: Pass, diagnostics: &mut Diagnostics) {
        diagnostics.push(Diagnostic::not_implemented(pass, self.anchor()));
    }

    fn user_program_has(&self, mut wanted: impl FnMut(Construct) -> bool) -> bool {
        let mut finder = ConstructFinder {
            wanted: &mut wanted,
            found: false,
        };
        for file in self
            .program
            .files
            .iter()
            .filter(|file| self.is_user_file(file.file))
        {
            walk_file(&mut finder, file);
        }
        finder.found
    }
}

#[derive(Clone, Copy, Debug)]
enum Construct<'a> {
    Item(&'a Item),
    Expr(&'a Expr),
    RefutableLet,
}

struct ConstructFinder<'w, W: FnMut(Construct) -> bool> {
    wanted: &'w mut W,
    found: bool,
}

impl<W: FnMut(Construct) -> bool> Visit for ConstructFinder<'_, W> {
    fn item(&mut self, item: &Item) {
        self.found |= (self.wanted)(Construct::Item(item));
    }

    fn stmt(&mut self, stmt: &Stmt) {
        if let Stmt::Let(binding) = stmt
            && !matches!(
                binding.pattern.kind,
                PatternKind::Bind(_) | PatternKind::Wildcard
            )
        {
            self.found |= (self.wanted)(Construct::RefutableLet);
        }
    }

    fn expr(&mut self, expr: &Expr) {
        self.found |= (self.wanted)(Construct::Expr(expr));
    }
}

fn is_match(construct: Construct) -> bool {
    matches!(construct, Construct::RefutableLet)
        || matches!(
            construct,
            Construct::Expr(Expr {
                kind: ExprKind::Match(_),
                ..
            })
        )
}

pub fn check(input: &CheckInput, diagnostics: &mut Diagnostics) -> TypedProgram {
    let mut typed = TypedProgram::default();
    collect::collect(input, &mut typed, diagnostics);
    infer::infer(input, &mut typed, diagnostics);
    matching::check(input, &mut typed, diagnostics);
    capabilities::check(input, &mut typed, diagnostics);
    failures::check(input, &mut typed, diagnostics);
    constants::evaluate(input, &mut typed, diagnostics);
    entry::check(input, &mut typed, diagnostics);
    tests::check(input, &mut typed, diagnostics);
    tasks::check(input, &mut typed, diagnostics);
    machines::check(input, &mut typed, diagnostics);
    whole_program::check(input, &mut typed, diagnostics);
    typed
}
```

### 5.1 Passes and who writes what

| Pass | Track | Creates or fills | Silent when absent |
|---|---|---|---|
| `collect` | T5 | `builtins`, `type_defs`, `signatures`, one empty `BodyFacts` per body, `param_obligations` from declarations | no |
| `infer` | T5 | `constant_types`, `expr_types`, `pattern_types`, `local_types`, `fields`, `calls`, `withs`, `catches`, `operation_impls`, `uses`, concrete `obligations` | no |
| `matching` | T6 | `matches` | yes: no `match` and no refutable-checked `let` |
| `capabilities` | T7 | `bodies[*].uses`, `function_values` | no |
| `failures` | T7 | `bodies[*].fails` | no |
| `constants` | T8 | `constants` | yes: no constant |
| `entry` | T7 | nothing | no |
| `tests` | T14 | nothing | yes: no test or suite |
| `tasks` | T13 | nothing | yes: no `Tasks.` call |
| `machines` | T12 | nothing | yes: no machine |
| `whole_program` | T5 | `reachable`; checks `obligations` and `param_obligations` at every `Use` | no |

A pass writes only its own fields and never removes another pass's entries.

### 5.2 infer

- One body at a time: function bodies, handler setups and operations, constant values, machine bodies, test bodies. Every body is checked, reachable from `main` or not ([types.static.checked]).
- Unification with its own variables, no generalisation. Bidirectional: the expected type flows into function values, empty collections ([types.collection.empty.literal]), generic variants ([types.variant.generic]) and `NonZero` literals ([types.nonzero.literal]).
- Calls: instantiate the callee's signature (or explicit type arguments); check arguments that aren't function values first, left to right, then the function values ([expressions.function.inferred]). Record a `Use` for every generic callee.
- Operators: `+ - * /` and unary `-` on `Int`, `Float`, `Decimal` or a brand of one ([expressions.arithmetic.operators], [expressions.arithmetic.brand], [expressions.arithmetic.brand_limits]); `/` takes `NonZero<T>` on the right ([expressions.arithmetic.divisor]); no `+` on `String`. Ordering on the types of [expressions.comparison.ordering]. On a type parameter, arithmetic and ordering are rejected at the definition with those rules ([types.generic.noclass]; question 5). `==` and `!=` on a type parameter add a `ParamObligation` of kind `NoFunctionInside` ([types.generic.equality]).
- `Never` fits every expected type; nothing else converts.
- `try` and `catch` use `CallInfo.fails`. `try` requires a failure to pass on ([failures.try.extra]). The type of a `catch` comes from `catch_result`: `NothingToCatch` gives [failures.catch.nothing], except that machine work requires `catch` and gives `Result<T, Never>` ([machines.work.cant_fail]). `NotFailedWith` gives [failures.catch.unknown]; `Union` errors give [failures.union.identity].
- A constant's value is checked in constant mode: only literals, constructors, constants, pure prelude calls, operators and interpolation ([bindings.constant.value]); a field read is still refused; a pure prelude call that can fail needs no mark there ([bindings.constant.compile_time]).
- At the end of a body every variable has one type, else [types.infer.unresolved] (or [expressions.function.inference_fails] for a function value's parameters, checked where the function value ends).

### 5.3 matching

- Exact usefulness over the values of the types ([matching.coverage.by_values]). Constructors: `true`/`false`; `Unit` (one value); the variants of a sum; one constructor for a record or brand; union members; Int as i64 intervals ([matching.coverage.int], [matching.coverage.int_bounds]); Decimal as intervals over the representable values, whose gap is one unit in the last place at the magnitude of the bound ([matching.coverage.decimal]); array lengths "exactly n" and "n or more" ([matching.coverage.arrays]). Items after a `...` are read from the back, so a position is an `ArrayItem(i)` from the front or an `ArrayItemFromEnd(j)` from the back, and the two can name one item. To keep every column one place, a match whose patterns end an array pattern with items after `...` splits each such pattern by length: one row for each exact length below `N` (the most items before a `...` or in an exact pattern, plus the most items after one), reading the later items from the front, and one row for "`N` or more", reading them from the back. At `N` items or more the two ends never meet.
- Strings: a literal is one string and a template is the language `t0 * t1 * … tn` (`*` any text, [matching.template.empty]). A row is useful when its language isn't covered by the union of earlier rows; inclusion of such languages is decidable and must be computed, so `"inv_7"` after `"inv_{number}"` is [matching.arm.unreachable]. Time literals and `String` without a catch-all are infinite domains compared by equality.
- Uninhabited cases are no cases: `Never`, `Result.Err` of `Result<T, Never>` ([machines.work.cant_fail]), and non-final states for a `done` snapshot ([matching.coverage.final_states]). Recursive types are expanded only as deep as the patterns go.
- Guarded rows never cover ([matching.guard.no_coverage]). Extra rules: [matching.coverage.no_wildcard_variants], [matching.coverage.sole_name], [matching.coverage.position], [matching.coverage.ignored_fields], [matching.or.same_names], [matching.record.all_fields], [matching.let.definition].
- The pass writes a `DecisionPlan` for every match, refutable-checked `let`, `on` line and work call. `Place` is a path from a scrutinee; `Projection::ArrayRest` gives `...rest`; `TemplateCapture` reads a capture of `templates[template]`; `Decision::Arm.guarded` continues at `otherwise` when the guard is false; `Unreachable` appears only for uninhabited values. Bindings are bound in pattern order before the guard. `tero_lower::decision` (T10) turns a plan into Core: `FnLower::match_expr` for a `match` and `FnLower::apply_irrefutable` for a destructuring `let`, which follows every leaf of the plan (an or-pattern binds one name from different places in different leaves).

### 5.4 capabilities and failures

- A capability is a `CapRef`: an effect, a machine or `Tasks`, with an optional tag ([capabilities.tag.listed]).
- Used set of a body: operation calls, the `needs` of called functions, `CallInfo.implicit_needs`, the `needs` of handlers it puts in place ([capabilities.with.handler_needs]), and the used sets of the function values it writes ([expressions.function.effects]); inside a `with` region, minus what the `with` provides ([capabilities.with.provides]). Missing is [capabilities.needs.complete]; extra is [capabilities.needs.used].
- Failure set, computed per statement and per boundary: a `try` call adds the call's failures, or the `else` function's result type when there is `else` ([failures.try.else]); `fail e` adds the type of `e`; `with try h()` adds the setup failures (`WithInfo.setup_fails`, and a group's `fails` line, [capabilities.with.fails], [capabilities.group.try]). A `catch` call or `catch` block is a boundary: inside it nothing passes out except the rest of a partial `catch<...>` marked `try` ([failures.catch.rest]). A function value adds nothing ([failures.lambda.no_fail]). The body's set is the union outside boundaries. Missing is [failures.fails.complete]; extra is [failures.fails.used].
- Marks: [failures.try.marked], [failures.try.one_call], [failures.try.one_per_statement], [failures.try.pipe], [failures.catch.rest].
- Escape: storing or returning a function-typed parameter is [capabilities.lambda.escape_check]; a function value written where it is stored or returned must use no capabilities ([capabilities.lambda.escape]) and, meanwhile, must not capture a function-typed parameter (question 6).

### 5.5 Obligations

Only these checks are deferred from a generic definition to its uses:

| Kind | Rule | Made by |
|---|---|---|
| `NoFunctionInside` | [types.generic.equality], [types.map.key], [prelude.array.equality] | `==`/`!=` on a type parameter, map keys, set items, library functions that compare |
| `SumType` | [failures.generic.fill] | `fails E` ([failures.generic.param]) |
| `NoForeignOpaque` | [json.codec.opaque] | `Json.to_value`, `Json.decode` |
| `Generatable` | [host.test.generation] | `any T` |
| `BuiltinOrdering` | [host.test.expect_ordered] | `Expect.at_most` and `Expect.at_least`, recognised by their intrinsic, for the type argument `T`; the obligation moves to the caller only when the argument is itself a type parameter |
| `NonZeroArgument` | [types.nonzero.args] | `NonZero.from` and any call whose signature takes a `NonZero` of a type parameter, when the argument is itself a type parameter |

`whole_program` substitutes each `Use` into the callee's `param_obligations`. When the argument is itself a type parameter of the caller, the obligation moves to the caller's `param_obligations`; this repeats to a fixed point. A concrete breach is reported at the `Use` span, reachable or not (12#24).

### 5.6 constants

Evaluates each constant to a `Value` with the intrinsics' compile-time implementations (T8 provides Decimal and time arithmetic in `tero_base::decimal` and `text`). A failure during evaluation, or a cycle, is [bindings.constant.compile_time].

`Int.sum` checks each addition from left to right, as at run time. The first overflow gives [bindings.constant.compile_time] at the call and cites [prelude.int.defects]. The same rule applies to each multiplication in `Int.product` (Common, M4).

### 5.7 Specialisation and reachability

`whole_program` computes `reachable` from `main` (and from every test in a test build). When an instance needs an instance whose type arguments strictly contain its own (`grow<T>` calling `grow<Array<T>>`), the compiler reports `Diagnostic::unsupported` with [modules.program.specialise] at the call (question 4).

### 5.8 Every declaration is checked

Reachability only selects code for lowering ([modules.program.drop_unused]). Every body and every use is checked first. A compiler that skips unreachable code fails conformance examples such as 12#24.

## 6. Core IR

The Core IR is what the front end gives a backend. A wasm backend (`BACKEND.md`) and a later C backend both read it. It holds nothing specific to a target: no sizes, offsets, layouts or instructions. This section describes `tero_core` as it is; `BACKEND.md` §12.1 has been checked against it point by point.

```rust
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

pub const UNIVERSAL_DEFECTS: [RuleId; 2] = [
    tero_rules::memory::defect::MEMORY,
    tero_rules::functions::recursion::STACK,
];

#[cfg(test)]
```

### 6.1 Program, types and names

- Whole program, no generics. Every generic declaration is specialised once per `InstanceKey` (6.7). `NonZero<T>` is its inner type. A brand has a Core type of its own, with the kind and layout of its inner type, and `Program.brands` lists each brand with its inner type, so a report can write `Code { value: 7i }` ([host.test.report]); the validator treats a brand and its inner type as one type, and the lowering converts nothing. No unused function remains ([modules.program.drop_unused]).
- `TypeDef.name` is the name a program writes in a literal, without type arguments and without a module path: `Option`, `Invoice`, `ExitCode`. `VariantDef.name` is the variant's own name (`Some`) and `FieldDef.name` the field's. A backend prints a value in literal syntax from these names ([host.test.report], [host.entry.signature]). Names are not unique: two types of different modules may share one; use `TypeId` for identity. Types with no declaration have their prelude names (`Array`, `Map`, `Set`, `Int` …).
- `Program.entry` is `main`. `Program.tests` and `Program.suites` are empty in `BuildMode::Program`.
- `tero_core::validate` checks the invariants of this section; lowering calls it on every program it produces.

### 6.2 Values, locals and ownership

- Values are immutable. `Stmt::Let` creates one; every local, parameters included, has a `LocalDecl` with an `ownership`.
- `Ownership::Scalar`: the value has no storage outside the local (`Bool`, `Int`, `Float`, `Decimal`, `Unit`, and the time types except `ZonedDateTime` and `TimeZone`). `Borrowed`: no permission to move the value. This includes results of unknown provenance and views as well as values below the group mark. `Owned`: the value was created in this activation, or it is a parameter that every `TailCall` of the function's tail group passes as `OwnedPassThrough`, `Fresh` or `Reuses` (6.4). A backend gives such a function an external entry that copies a borrowed argument once and an internal entry for the group's tail calls.
- `Operand::Local.last_use` may be true only if no path reads that local again. An `Owned` last use also proves that no other live value can reach its activation-owned storage ([memory.value.semantics], [memory.reuse.in_place]). Only then may the backend move or overwrite it. Retaining reads include storing in an aggregate, projecting a view, passing to a call, installing a handler and capturing in a closure or failure mapper. An ordinary call can return any argument or anything reachable from it, including in a closure. One call keeps nothing: its callee is a function or an intrinsic (not a function value, an operation or a machine operation), its result is scalar, it takes no evidence and has no failure route, and no argument that is a local has a type that holds a function value or a machine address (at any depth). It can't return an argument, and nothing it does can store one where a later read could reach it, because storing needs a handler, and a handler comes only from evidence or from a function value. Such a call only reads: the argument stays a candidate for a last use and for a consuming grow later. Every other call retains, as above.
- A local belongs to the nearest enclosing block with `ScopeKind::Source`, which is a block of the source program (a block, a body, an arm, a function value, a `with` region, handler setup). A `Synthetic` block is a lowering artefact with no lifetime meaning. The Reference lets a value live until the activation, task or machine step that holds it ends ([memory.scope.extent], Provisional); a block, an arm and a `with` region don't end it. A value may be freed at any `Source` block end after its last use, never before ([memory.reuse.in_place]).
- `Grow` (`Append` for `[...acc, item]` and `Array.append`, `Prepend` for `[item, ...acc]`, `Concat` for `[...first, ...second]`, `MapInsert`, `SetInsert`) and `RecordUpdate` (`Record { ...base, field }`) may reuse their base. `consumes` is true exactly when `base` is a last-use read of an `Owned` local; otherwise every backend must allocate result storage disjoint from the base. This applies to every grow and record update: only `consumes: true` permits writing or extending the base, including its spare capacity. Immutable children may still be shared. Other spreads stay `Array` with `Element::Spread`. `Concat` also joins two `String`s: the result holds the bytes of both, so it shares no storage with the argument, and with `consumes: false` none with the base; with `consumes: true` the base's storage may be extended in place, as for an array.
- **Transfer.** An operand of `Record`, `Variant`, `Set`, `Map`, an `Array` item, a `Grow` argument, a `RecordUpdate` field or a closure capture that is a last-use read of an `Owned` local moves that value into the container. The container is `Owned` when every other operand has no storage of this activation, and a grow of such a base with `consumes: true` is `Reuses` at a tail call. The last use proves that nothing else can reach what moved ([memory.reuse.in_place]); the validator derives it on its own.
- **Consuming interpolation.** An `Interpolate` whose first part is a `Value` that is a last-use read of an `Owned` `String` local, followed by at least one more part, is emitted as `Grow { op: Concat, base: <that local>, args: [rest], consumes: true }`. `rest` is the literal, or the `String` operand, when one part follows; otherwise it is a local that holds an `Interpolate` of the other parts. Any other `Interpolate` is unchanged: a literal first part, a first part that is borrowed, not a last use, or not a `String`. The result is `Fresh`, and at a tail call `Reuses(base)`. It is an ordinary consuming grow: `consumes` is true exactly when the base is a last-use read of an `Owned` local, and the validator derives that on its own.

The validator joins only paths that reach the continuation. The sets of locals possibly read for the last time or possibly shared each join by union. A caught failure contributes its facts at the failure edge, before the failing arm ends.
For storage, a diverging arm is bottom; outside joined with outside stays outside, and two private results give private storage with no reusable base. Other joins give unknown (top), which cannot justify a move. Evidence depths join by maximum.

### 6.3 Blocks and statements

- A block runs its statements, then its `end`. `Yield` gives the block's value; the function body's `Yield` is the function's result. `Fail` is `fail value;`. `Unreachable` is never reached; reaching it is a compiler bug.
- Operands are locals, literals or constants, so every expression that builds a value is the value of a `Stmt::Let`, of a `Stmt::Do`, or of a block end.
- Spans: `Stmt::Let.span` and `Stmt::Do.span` are the source statement; `Call.span` the call; `Block.span` the block. The defect site of an allocation ([memory.defect.memory]) is the span of the statement whose value it builds, or the span of the block whose `Yield` builds it.

### 6.4 Calls and tail calls

- `Call` is an ordinary call: the caller's frame stays.
- `BlockEnd::TailCall` is the only form of a guaranteed tail call ([functions.tail.guaranteed]). It stands exactly where [functions.tail.position] puts a call: unmarked, `try` ([functions.tail.marked]) and `try … else` ([functions.tail.else]); never `catch`. It ends every scope of the frame. This includes calls through function values and calls in their bodies ([functions.tail.function_values]). A call inside a `With` of the same function stays an ordinary `Call` ([functions.tail.handlers]).
- By default an indirect tail call (`Callee::Closure`) has empty `arg_modes` and `frontiers`. The closure and its arguments are read-only roots. Before releasing the frame, the backend moves their activation-local parts to the group base. If an indirect tail call has the same result type and arity as a function value, lowering treats the origin of its parameters and captures as unknown unless it proves that only the ordinary entry can run. For this proof the function value must have at least one construction, every construction must bind a local directly, and every use of each such local must be as the callee of an ordinary `Call`. A tail call through the local, passing it as an argument, capturing it, returning it, aliasing it or using the function as a failure mapper rules out this proof. The validator checks all construction sites and uses independently. With no matching indirect tail call or with this proof, inputs are borrowed from below the mark even when the body makes a tail call. This does not narrow the result-based tail groups.
- **Indirect transfer.** A nonempty mode list on an indirect tail call proves one `OwnedPassThrough` argument. All others are `Scalar`. There must be exactly one function value with that result and arity, with a construction outside the ordinary-only proof above, no captures, evidence, failures or mapper use, and a result other than `Never`. It takes one flat `Owned` parameter and otherwise scalars. Every indirect tail site of that result and arity must have the same parameter types and transfer the same position, at the last use of an already owned parameter of that type. The target, calls and callers must be synchronous. The validator checks the whole class and proves each transfer from the caller's storage and use facts. An ordinary invocation still enters through the copying entry (obligation 2). An incomplete proof keeps the entire class on the read-only path.
- For a named tail call, `TailCall.arg_modes[i]` describes `call.args[i]`: `Scalar` (no storage), `Borrowed` (a value that belongs to a caller of this activation, passed on unchanged), `OwnedPassThrough` (an `Owned` parameter passed on unchanged), `Fresh` (built in this activation and not derived from an owned argument, except an owned value moved into it at its last use, 6.2), `Reuses(l)` (built by a `Grow` or `RecordUpdate` with `consumes: true` whose base is `l`; `l` is dead after it). `Fresh` and `Reuses` are only for values this activation created; `Borrowed` only for values it didn't.
- **A parameter passed on unchanged** is never wrapped in `$copy` because of its own ownership. A parameter that is not `Owned` is `Borrowed` when the callee's parameter is not `Owned` either; when the callee's parameter is `Owned`, a `$copy` stays, since the callee may overwrite it. An `Owned` parameter is `OwnedPassThrough` even when an earlier read kept it from being a last use (a call through it as a function value, or any retaining read), provided it occurs exactly once among the operands of the tail call (arguments and mapper captures) and every other operand is proven `Scalar`, `Borrowed`, `Fresh`, `Reuses` or the `OwnedPassThrough` of another parameter. Nothing else that is kept can reach its storage: a value built from a retained read has unknown origin and is copied first, other parameters are independent by obligation 2, and the earlier readers are dead when the frame ends. Its `last_use` stays false; a backend decides by `arg_modes`, never by `last_use`.
- `TailCall.frontiers` is empty or has one entry per argument; empty means `Whole` for all. An **iteration** starts at the entry of the function's body and at each of its tail transfers; a part is old when it existed when the iteration started. `Whole` claims nothing. `Clean`: no old part that the argument reaches reaches a part created during the iteration. `Appended(l)`: the mode is `Reuses`, and the argument is the storage of the array `l`, whose value reached only old parts, extended by consuming `Append` or `Concat` of values that are `Clean` or old; items below the length of `l` are those of `l`, items from it on are `Clean`. Only a consuming update writes into an old part, so the analysis and, separately, the validator derive these from the body: a consuming `Append` or `Concat` of an array whose items hold addresses extends `l`; any other consuming update stays clean only when what it writes holds no address; projections keep `Clean` and old, and become unknown from an extended array; any other expression is clean when none of its operands, called closures or installed evidence is extended or unknown; an operation call through an installed handler is clean only when every setup argument and every handler that its `With` took was clean or old; a `$copy` result is `Clean`; a `catch` result is unknown. A backend may use `Clean` and `Appended` to compact only what the iteration created (BACKEND 4.10, tier 2.3).
- Named tail arguments retained above the mark must have disjoint activation-owned storage, also disjoint from pending mapper captures. A `Borrowed` argument needs proof that all its storage is below the mark or static. For an unproven argument, lowering inserts a call to the reserved instance `$copy<T>`. When the block of the tail call defines that argument by a constructor or a consuming `Grow` or `RecordUpdate`, and copying exactly one operand of unknown origin (also inside a constructor of that block that the definition takes at its last use) proves it, the copy wraps that operand instead, so the container stays `Fresh` or `Reuses`. Copying one operand keeps sharing: two copies of parts that share would duplicate them. `Fresh` for a non-consuming grow or record update depends on every backend keeping its result storage disjoint from the base (6.2).
- `Function.tail_group` numbers the connected components of the graph whose edges are `TailCall`s, edge direction ignored; `None` for a function with no `TailCall` in or out. For each result type, conservatively connect all indirect tail callers to one another and to all function values with that result. This gives every possible target the same internal status convention. A `TailCall` always targets a member of its own group; a call into a group from outside is an ordinary `Call`.
- For a tail call, plain `Exit(Function)` routes require identical ordered failure lists. Otherwise each callee failure has a `Map` route: an explicit `else` or a capture-free identity mapper to pass the value on unchanged ([failures.try.passes_on], [functions.tail.marked]). The backend must translate the mapped type to its index in the **caller** before applying older mappers. Select a route by the incoming status. An infallible callee has no routes; the group's internal return convention must still represent success for a fallible caller.
- A `TailCall` may carry `FailAction::Map` routes, and the front end never turns a tail call into an ordinary call because of them. Each tail mapper capture must be scalar, proven wholly outside this activation, or a dedicated last-use result of `$copy<T>`. Lowering copies before the tail transfer. Each copy and all its descendants belong to the pending mapper, even after another tail transfer. The backend keeps the pending mappers in a chain outside the control stack, applies them innermost first when a failure leaves, and drops them on a normal return (question 2).

#### Backend obligations for ownership

These obligations apply to every backend. Tests named below exercise parts of an obligation; a value comparison alone cannot establish where storage lives.

1. Scalars need no storage. Constants and literals are immutable. A non-owned parameter or capture, including everything it can reach, lives outside the activation (below the group mark or in static data), except for the read-only roots of an indirect tail call above. Keep borrowed storage alive and never overwrite it. No backend test checks these address bounds.
2. The external group entry must give each `Owned` parameter its own independent copy, even when two parameters receive the same value. Internal tail entries may rely on the proven argument modes. No backend test yet checks this entry discipline.
3. Each `$copy<T>` must create a deep, independent copy, including a function value's captures. The identity body specifies the value only. Reject the operation if the backend cannot copy it. `tero_wasm/tests/closures.rs::function_values_survive_a_copy_and_a_relocation` and `tests/typefns.rs::records_sums_arrays_and_unions_survive_a_copy_and_a_relocation` exercise the copy primitives. No backend test yet proves `$copy` calls use them on the full graph.
4. Ordinary call results and failures have unknown origin. They may include arguments, projections or captures. On return, preserve all reachable storage, relocating activation-local parts and leaving valid outside references alone. Do not infer ownership from a return. `tero_web/tests/closures.rs::function_values_are_returned_and_capture_function_values` covers returned captures; no backend test yet proves the return boundary after compaction.
5. A `Grow` or `RecordUpdate` with `consumes: false` must produce storage disjoint from its base, including when there is spare capacity or an insertion replaces an existing entry. In particular a flat result is a copy. This includes `Concat` of two `String`s. With `consumes: true`, read all inputs first; reuse only storage owned by this activation, copying if necessary. `tero_wasm/tests/storage.rs::grows_that_do_not_consume_never_view_the_storage_of_their_base` checks array addresses with spare capacity. `tero_rt/src/storage.rs::a_concatenation_never_hands_back_the_storage_of_either_operand` covers empty inputs. `tero_rt/src/map.rs` checks addresses in `a_map_insert_that_does_not_consume_never_extends_the_storage_of_its_base`, `a_replacement_that_does_not_consume_leaves_the_value_in_the_base_and_one_that_consumes_overwrites_it` and `inserting_an_item_a_set_already_holds_gives_new_storage`. `tero_web/tests/values.rs::records_with_spread_keep_the_other_fields_and_nest` checks record values; no backend test yet checks record storage addresses.
6. A fresh constructor, interpolation or closure needs independent root storage. Preserve the lifetimes of shared fields, views, captures and handler environments. Move only at a proven owned last use. No backend test yet proves this for every constructor and alias path.
7. Before releasing a tail frame, retain and relocate every reachable activation-local part of every kept argument and pending mapper, including copied captures. Preserve outside references, apply mappers innermost first on failure and discard them on success. No backend test yet checks compaction of all five modes with pending mappers.

### 6.5 Failures

- `Call.on_failure` has one `FailRoute` per failure type the callee can fail with, in the canonical union order. `Exit(Function)` ends the function with the failure. `Exit(Catch(region))` makes the enclosing `Catch` yield `Result.Err`. `Map` calls the `else` function value and fails with its result through `exit`.
- `FailAction::Map.mapper` is the `FunctionId` of the forwarding identity in 6.4 or the `else` function value, which is always written in place ([failures.try.else]); `captures` and `evidence` are what a closure of it would capture. For an ordinary call the closure is built only on failure. A tail call keeps it before releasing the frame (6.4). `suspends` is the mapper's `suspends`.
- A failure that leaves `With` regions runs their cleanups, innermost first.

### 6.6 Handlers and capabilities

- One Core `Capability` per (effect or machine, tag): `Db<Primary>` and `Db<Replica>` are two. `Capability.host` names a host capability.
- `Capability.operations` holds one slot per (operation, type arguments) used in the program, sorted by `declaration_index` (the operation's position in its `effect` declaration), then by `type_args` compared as `TypeId` lists. The slot of an operation is its position in this list; `Callee::Operation.operation` is that slot, and `HandlerKind::Defined.operations[slot]` implements it.
- One Core `Handler` per (handler declaration, `CapabilityId`). `with h() for Db<Primary>` and `with h() for Db<Replica>` use two `Handler`s, each with its own operation table ([capabilities.tag.install]). `With.handler` therefore fixes the capability.
- `Function.evidence` lists the capabilities a function receives; `EvidenceRef::Param(i)` is the i-th, `Installed(region)` the handler of an enclosing `With` of the same function. A `Call` to a function passes `evidence` in the callee's order. An operation call names its handler in `Callee::Operation.handler`, and `Call.evidence` holds exactly the operation's `implicit_evidence`, in that order (the `Clock` of `Tasks.within`, [tasks.within.clock]). A `Closure` captures evidence where it is written ([expressions.function.effects]). A `With` passes the evidence its handler's `needs` take at the `with` site ([capabilities.with.handler_needs]).
- An installed handler cannot leave its region in a value or a failure, including through a closure, aggregate or call. The validator tracks the innermost installation a value can depend on and rejects any escape before cleanup ([expressions.function.effects], [capabilities.with.region], [capabilities.cleanup.runs]).
- A `With` runs the handler's setup with `args` and `evidence`; the setup gives the environment record; operation functions take it as their first parameter. At region end, for any reason, `cleanup` runs once ([capabilities.cleanup.runs]), in reverse order ([capabilities.cleanup.order]), not when setup failed ([capabilities.cleanup.setup_failed]). A handler group is nested `With`s in the order of its lines; when the setup of one line fails, the regions of the lines before it end first.

### 6.7 Suspension and specialisation

`suspends` is the result of a fixed point over every way control can enter code that may wait:

- a host operation that waits: `tero_core::host_operation_waits(capability, operation)` is the one table both ends use (`Clock.wait`, `Console.read_line`, every operation of `Tasks`, `Fs`, `Http` and `Net`);
- machine operations `wait`, `snapshot` and `done`;
- an operation call: any function in that slot of any handler of the capability;
- a `Call` to a function whose `suspends` is true;
- a `With`: its handler's setup or cleanup (`With.suspends`, [capabilities.cleanup.needs]); the end of a `MachineRun` region (machine teardown) is always `true`;
- a `FailAction::Map`: its mapper (`Map.suspends`);
- a closure call, or a callback given to an intrinsic or a `Tasks` operation (whose joins wait), to every closure that may flow there.

`Call.suspends`, `With.suspends` and `Map.suspends` are set from these edges, and `Function.suspends` is true when any of them in the function is true. `true` is always safe; `false` is a promise that no suspension happens while the frame is on the stack.

`InstanceKey` is the specialisation key: `source` (the printed name of the declaration), `definition` (the `DefId` of a declared function, `None` for every other function; two declarations with the same printed name stay apart), `type_args`, and `callback_suspends`, one bit per parameter of function type in order. A false bit promises that no function value passed there may wait; a true bit, or a parameter whose incoming closures lowering can't see, means it may.

### 6.8 Cancellation

A capability call is a `Call` whose callee is `Operation` or `Machine`, whether or not it suspends. A cancelled task stops at its next capability call ([tasks.cancel.stop], [tasks.within.stop_point]). It leaves every frame by a third exit, besides return and failure: the cleanups of the `With` regions it crosses run innermost first ([tasks.cancel.cleanup]); `Catch` never stops it; mappers don't run. Cancellation that arrives during a cleanup waits until that cleanup ends (question 9).

### 6.9 Defects and undecided operations

- `Expr::Prim.defect` names the rule of a primitive check ([memory.defect.overflow]). `Call.defects` lists every rule the call can break beyond `UNIVERSAL_DEFECTS` (the intrinsic's catalogue, or `host_defects` for a host operation). `Call.type_args` is the instantiated type arguments of an intrinsic call (empty otherwise); the lowerer fills it from the checked call, so a generic wrapper gives the type of its own instance. `UNIVERSAL_DEFECTS` can happen at any statement (6.3). [host.entry.exit_code] is reported at the entry function's span.
- `Expr::Undecided { rule, span, operation }` wraps an operation whose run-time meaning the Reference leaves Open, such as a zero wait ([host.clock.not_positive]). The checker accepted it and `operation` keeps its typed form. A backend compiles a stop at this point that reports `rule` and `span` like a defect: a program that never reaches it runs normally; one that reaches it stops instead of choosing a meaning. `Program.undecided` lists the same uses so a tool can show them before running. When the owner answers, lowering stops wrapping and nothing else changes.

### 6.10 Machines (M3)

Every machine callback takes the machine's evidence (`Machine.evidence`, bound by the `With` that ran `M.run()`, [machines.work.handlers]) as its evidence parameters, and these value parameters, in this order:

| Function kind | Parameters | Result |
|---|---|---|
| `MachineInitial` | `parameters` | `context` |
| `MachineOnEvent { state }` | `parameters`, `context`, state fields, `event` | `outcome` |
| `MachineTimerDuration { state, timer }` | `parameters`, `context`, state fields | `Duration` |
| `MachineTimerOutcome { state, timer }` | `parameters`, `context`, state fields | `outcome` |
| `MachineWorkStart { state }` | `parameters`, `context`, state fields | `Result<T, E>` (runs the work call) |
| `MachineWorkOutcome { state }` | `parameters`, `context`, state fields, `Result<T, E>` | `outcome` |

- `Machine.parameters` is a record of the machine's parameters; `MachineState.fields` a record of the state's fields (empty for a state without fields).
- `Machine.outcome` is a sum type with variants, in this order: `Stay { context }`, then one `Enter<State> { context, fields }` per state in declaration order, then `Reject { rejection }`. `context` is the whole context with `set` already applied ([machines.set.form]). `Stay` keeps work and timers ([machines.stay.keeps]); `Enter` of the current state restarts them ([machines.leave.reenter]).
- The runtime counts state entries and drops a work result or timer from an earlier entry ([machines.leave.cancel]); results queue behind events ([machines.work.ordering]); reaching a final state drops the queue and fails pending `wait`s ([machines.ops.final_queued]).

### 6.11 Tests

In a test build, `Program.tests` lists every `test` (`integration` ones only when asked) and `Program.suites` every suite; `Expr::Check` runs a suite's cases with the handlers in place ([host.test.check_suite]).

- `SuiteId` is the position in `Program.suites`, which follows declaration order. `SuiteDef.params` are the parameter types of the suite, `SuiteDef.needs` the capabilities of its `needs` line in the order of `Function.evidence` ([6.6]) and `cases` its cases in source order.
- A case function has kind `SuiteCase` and takes exactly `SuiteDef.params` as its parameters and no captures. Its `evidence` is `SuiteDef.needs`, so evidence parameter `i` is the provider of the capability `SuiteDef.needs[i]`. Its `fails` are the failures of that case alone. Each case has its own locals.
- `Check.args` has one operand for each parameter, evaluated once, where the `check` stands; every case receives the same values. `Check.evidence` has one `EvidenceRef` for each entry of `SuiteDef.needs`, in order, as a call has for `Function.evidence`: the validator refuses a different count, a reference that is not in scope where the `check` stands, and a reference to another capability. A `Check` appears only in a `Test` or `SuiteCase` function, also inside the region of a `with` statement, and has no failure routes: a failed case is reported on its own line, not passed on. A suite case may check another suite.
- A function that contains a `Check` suspends when any case of that suite suspends.
- Lowering builds a suite with a `needs` line and a `check` of one like an ordinary call: a case function receives the suite's capabilities as evidence parameters, and a `check` gives `Check.evidence` from the providers in place at the `check`, the handlers installed by `with` statements before it in the same body or the evidence parameters of the enclosing test or case, with the innermost handler of a capability winning ([capabilities.with.same_capability]). A case receives the evidence of the suite's `needs` and nothing else of the test that checks it.
- Lowering does not yet build a generated argument (`any`). The checker reports each with `Diagnostic::not_implemented` for `Pass::Tests` and the build stops before lowering.

### 6.12 Time fields

`Expr::TimeField { value, ty, field }` reads one field of an intrinsic time value ([prelude.time.fields], [prelude.duration.fields], [prelude.instant.more]). `ty` must be `TypeKind::Time(kind)` and the type of `value`. `field` indexes `tero_core::time_kind_fields(kind)`, which is `tero_library::time_fields` for that kind. The result type is the one the entry names: `Int`, `Bool`, `String` or the `TimeZone` type. The validator refuses a `ty` that is not a time type, a `field` out of range and a receiver of another type. The read never fails and never defects. A `String` or `TimeZone` result is a new value, so it does not share storage with `value`.

## 7. Tests

### 7.1 Conformance suite

The harvester reads each chapter `spec/reference/NN-*.md` and takes each ```tero block ([notation.examples]).

- **Key** `<chapter stem>#<n>`, such as `06-types#24`. **Hash**: FNV-1a (8 hex digits) of the whole block, marker and `// In` lines included.
- **Expectation** from the first line: `// Valid` or `// Invalid: [id]`; any other first line makes the block unmarked. An Invalid ID not in the table fails as a Reference error.
- **Context**: an unmarked block within three lines after "assume these declarations" or "use these declarations" gives the chapter's context declarations.
- **Placement**: `// In <file>:`, `// In <folder>:` and `// In module <folder>:` start files. Other code goes to `app/example.tero` (`app/example_test.tero` for tests). The shape decides only clear cases: declarations without a top-level `let`, and tests. A top-level `let`, statements and machine items need a `place` or `wrap` entry, or the example fails with "needs placement". An Invalid example of a `lexical.*` rule is compiled as written.
- **Metadata** `conformance/examples.txt`, one line per action, `<key> <hash> <action>`: `place <path>`, `wrap <wrapper>`, `import <module> <A, B>` (prepends an import to the example's first file), `nomain`, `runtime-defect <function>`, `exclude <milestone> <reason>` (the milestone is `M3` or `later`), `reference-error <reason>` (the reason names the broken rules in brackets). A wrapper (`conformance/wrappers/<name>.tero`) must hold `{{example}}` exactly once. `metadata_matches_current_examples` fails on a stale key, hash or companion.
- **Companions** `conformance/companions/<chapter stem>_<n>/` add files the example needs in other modules (06-types#36 needs `ValidInvoice` in `billing/invoices`).
- **Project**: the base project `conformance/project/` (layers `App`, `Adapters`, `Domain`; modules `app`, `mail`, `billing`, `billing/invoices`, `billing/reminders`, the private `billing/pricing`), then companions, then the example's files. A file of the example may replace a build file; replacing any other file is a harness failure. Fixtures from the chapter context and `conformance/fixtures.tero` that the example mentions, and does not declare or import, go to `<folder of the first file>/fixtures.tero`. When no line starts with `fn main(` and there is no `nomain`, `app/entry.tero` adds `main`. `base_project_breaks_no_rule` checks the base project alone.
- **Build mode**: tests use `BuildMode::Tests { integration: true }`, everything else `BuildMode::Program`.
- **Pass**: Valid compiles through `Stop::AfterCheck` with no diagnostic. The compiler must also have completed the check phase and have seen the example's text. By default, Invalid has at least one diagnostic, every diagnostic is the expected rule or an equivalent (`conformance/equivalent.txt`), and at least one starts inside the example's own text or at the start of `project.tero`.
- **Runtime defects**: For an Invalid example marked `runtime-defect <function>`, the generated `main` calls the example's zero-argument function and drops its result. The harness requires clean lowering, emits Wasm and runs it with `tero_rt` and `web/test/run-batch.ts` (Bun and the Rust `wasm32-unknown-unknown` target). Only a defect with the exact rule from the Reference marker passes. The harness rejects compiler diagnostics, check-only results, normal exits and host errors. In 15-memory-and-execution#11, `too_large_factorial()` computes 21! and stops with [memory.defect.overflow].
- **Outcomes**: Pass, Fail (with reason; unplaced and harness errors are failures), Excluded (reviewed metadata), Unmarked. Nothing is skipped silently.
- **Ratchet**: `conformance/passing/<track>.txt` lists the keys a track made pass; `passing_examples_keep_passing` fails when one fails or disappears. The ignored test `chapters_three_to_twelve_have_no_failure` is the M2 gate.
- **Depth**: `Roots::Every` measures what `Pass` doesn't. For each Valid example the harness compiles again with every declaration a root and records three levels: `checks` (no diagnostic after the check phase), `lowers` (a Core program and no diagnostic; a test-build example has no `main` to lower and doesn't count) and `validates` (the emitted module passes the wasm validator). `Pass` keeps its meaning. A generic function that nothing instantiates is instantiated once, with `Ordering` for a type parameter that [failures.generic.fill] requires to be a sum type and `Int` for any other. `conformance/floors.txt` holds the floor of each level; the gate and `depth_floors_hold` fail below it.
- `cargo run -p tero_conformance -- --failures` prints the table per chapter, the table per owning track and every failure and exclusion. `-- --show <key>` prints the placed project of one example and `-- --diagnose <key>` its diagnostics.

The report's total row counts compile-time and runtime passes together. The depth table covers Valid examples only.

### 7.2 Other layers

1. Unit tests inside each crate.
2. `programs/<name>/`: complete virtual projects compiled by `tero_driver/tests`; from M1 on each has an `expected.core` snapshot.
3. `tero_rules` tests; `tero_library` tests; `every_cited_rule_exists`; `every_annex_b_rule_has_exactly_one_owner`.
4. The wasm build of `tero_driver`.

## 8. Open and Draft rules

**Draft rules: the compiler follows all 126.** They are:

- **lexical** (9): `lexical.space.indentation`, `lexical.name.single_letter`, `lexical.name.wildcard`, `lexical.number.no_space`, `lexical.string.escape_closed`, `lexical.string.brace`, `lexical.time.fraction`, `lexical.time.forms_only`, `lexical.time.at_digit`
- **modules** (21): `modules.module.order`, `modules.module.unique`, `modules.module.gap`, `modules.import.member`, `modules.path.plain`, `modules.path.project_reserved`, `modules.path.tero_reserved`, `modules.path.folder_case`, `modules.path.unknown`, `modules.path.package_root`, `modules.visible.chain`, `modules.visible.ancestor`, `modules.visible.package`, `modules.visible.declarations`, `modules.build.imports`, `modules.build.apart`, `modules.project.layer_variants`, `modules.project.package_unique`, `modules.uses.covers`, `modules.uses.own`, `modules.layer.packages`
- **names** (14): `names.case.state`, `names.case.type_parameter`, `names.case.layer`, `names.case.package`, `names.space.by_case`, `names.space.pascal_top`, `names.space.snake_top`, `names.space.member_unique`, `names.scope.module_order`, `names.scope.parameter`, `names.scope.block`, `names.scope.arm`, `names.shadow.function_value`, `names.keyword.reserved`
- **types** (13): `types.subtype.none`, `types.infer.unresolved`, `types.literal.int.fraction`, `types.record.complete`, `types.record.field.duplicate`, `types.record.spread.type`, `types.sum.variant.notype`, `types.variant.build`, `types.opaque.spread`, `types.opaque.pattern`, `types.generic.args.complete`, `types.collection.items`, `types.equality.time`
- **expressions** (11): `expressions.arithmetic.result_type`, `expressions.arithmetic.negate_overflow`, `expressions.arithmetic.brand_limits`, `expressions.arithmetic.brand_inner`, `expressions.comparison.result`, `expressions.comparison.same_type`, `expressions.comparison.variants`, `expressions.comparison.function_fields`, `expressions.logic.bool`, `expressions.pipe.placeholder_outside`, `expressions.interpolation.other_types`
- **bindings** (2): `bindings.block.fail.type`, `bindings.block.type`
- **matching** (10): `matching.arm.type`, `matching.arm.order`, `matching.record.all_fields`, `matching.or.same_names`, `matching.guard.bool`, `matching.coverage.by_values`, `matching.coverage.int_bounds`, `matching.coverage.decimal`, `matching.coverage.arrays`, `matching.let.definition`
- **functions** (2): `functions.body.return_type`, `functions.tail.position`
- **capabilities** (9): `capabilities.effect.signature`, `capabilities.handler.complete`, `capabilities.handler.operation_arity`, `capabilities.handler.operation_body`, `capabilities.cleanup.unit`, `capabilities.with.statement_cleanup`, `capabilities.with.setup`, `capabilities.with.handler_needs`, `capabilities.lambda.receiver`
- **failures** (1): `failures.catch.error_type`
- **machines** (17): `machines.decl.rejection_type`, `machines.decl.needs_exact`, `machines.decl.no_fails`, `machines.initial.context_required`, `machines.context.not_in_initial`, `machines.state.start_one`, `machines.state.unique`, `machines.on.no_shadow`, `machines.target.fields`, `machines.set.fields`, `machines.reject.no_set`, `machines.reject.type`, `machines.reject.events_only`, `machines.capability.run_forms`, `machines.capability.run_needs`, `machines.capability.region_end`, `machines.wait_event.never`
- **tasks** (3): `tasks.within.limit_field`, `tasks.within.stop_point`, `tasks.cancel.no_form`
- **memory** (1): `memory.eval.statements`
- **host** (1): `host.clock.exact_duration`
- **prelude** (12): `prelude.time_zone.offset`, `prelude.time_zone.id`, `prelude.duration.more`, `prelude.date.more_fields`, `prelude.date.more`, `prelude.time_of_day.operations`, `prelude.date_time.more`, `prelude.zoned.more`, `prelude.instant.more`, `prelude.year_month.operations`, `prelude.month_day.operations`, `prelude.time.later`

**Open rules.** The compiler doesn't decide them:

- **R**: the question is "is this form allowed, or what does it mean"; the compiler rejects the form with `Diagnostic::undecided`.
- **N**: the question is only "is this also a compile error"; no binding rule forbids it, so no diagnostic.
- **A**: the form is approved elsewhere; only a detail is Open; the compiler accepts the form and keeps the detail out of reach.
- **O**: a run-time or backend behaviour no compile-time form shows; the table gives the temporary choice, listed in section 12.
- **—**: not reached, or settled by a Draft or the grammar.

| Rule | Action | What the compiler does |
|---|---|---|
| [lexical.source.line_end] | A | Provisional: a carriage return outside a string is a compile error (lexer). |
| [lexical.space.tab] | A | Provisional: a tab outside strings and comments is a compile error, once per run of tabs (lexer). |
| [lexical.name.letters] | A | Provisional: a letter outside ASCII in a name is a compile error at that letter (lexer). |
| [lexical.name.acronym] | A | Provisional: no notion of an acronym: `HTTPClient` is a PascalCase name (lexer). |
| [lexical.number.fraction_grouping] | A | Provisional: `_` in a fraction is a compile error (lexer). |
| [lexical.number.leading_zero] | A | Provisional: a multi-digit integer part that starts with `0` is a compile error (lexer). |
| [lexical.number.bases] | A | Provisional: `0x`, `0o` and `0b` prefixes are compile errors (lexer). |
| [lexical.number.exponent] | A | Provisional: a Float literal takes `e`, an optional sign and digits after its fraction; a missing fraction, an upper-case `E` or a suffix other than `f` is a compile error; a value that rounds to infinity is [lexical.number.range] (lexer). |
| [lexical.string.close_brace] | A | Provisional: a `}` that closes no interpolation is plain text (lexer). |
| [lexical.string.unicode_escape] | A | Provisional: `\u{hex}` with one to six digits naming a Unicode scalar value, in both string forms; anything else after `\u{` is a compile error (lexer). |
| [lexical.interpolation.text] | O | Provisional, followed: a Float gives the shortest digits that read back as the same value, in plain decimal notation with `.0` kept, and an exponent from 10^21 or below 10^-6 with a fractional mantissa (`0.0f` gives `0.0`, `-0.0f` gives `-0.0`, `1.5f` gives `1.5`, `0.001f` gives `0.001`, `1000.0f` gives `1000.0`, 10^21 gives `1.0e21`, `1.5e-10f` gives `1.5e-10`). `Float.parse` accepts no text for NaN or an infinity, so their text stays undecided: the program stops with this rule at run time, and the constant evaluator reports `Diagnostic::unsupported` (question 10 of BACKEND.md). A failure or test report writes a Float in literal syntax (a point, grouped digits, no exponent), so a value whose literal needs more than 39 bytes stops the same way. |
| [lexical.multi_line.blank_lines] | A | Provisional: blank and whitespace-only lines are left out of the common indentation and are empty lines in the value (lexer). |
| [lexical.multi_line.escapes] | A | Provisional: `\n`, `\t`, `\\`, `\{` and `` \` ``; any other backslash sequence is a compile error (lexer). |
| [lexical.multi_line.mixed_indent] | A | Provisional: every indentation must be the start of the longest one; otherwise a compile error (lexer). |
| [lexical.interpolation.spacing] | A | Provisional: whitespace inside interpolation braces is a compile error (lexer). |
| [lexical.token.hash] | A | Provisional: `#` followed by whitespace is a compile error (lexer). |
| [modules.import.repeat] | A | Provisional: a second import of one module in a file, or one name imported twice, is a compile error. |
| [modules.import.unused] | A | Provisional: an imported name that its file never uses is a compile error at the name (resolver); library files are exempt. |
| [modules.path.relative] | A | Provisional: a path that starts with `.` is a compile error. |
| [modules.project.version_form] | R | A version that is three dot-separated decimal numbers (`2.4.1`) is accepted as exact; any other version is rejected with this rule. See question 14. |
| [modules.project.source] | R | A package declaration is checked and accepted ([modules.project.packages], [modules.project.package_unique]). An import from a package path is rejected, because no source can be fetched. |
| [modules.project.name_use] | N | The name is read and not used. |
| [modules.project.transitive] | — | Not reached: no package is ever loaded. |
| [names.case.project] | N | The project name is not checked. |
| [names.unused.top_level] | N | No diagnostic. |
| [names.keyword.after_dot] | A | Provisional: a keyword as a field or operation name, in a declaration or after `.`, is a compile error. |
| [names.keyword.contextual_field] | A | Provisional: a machine word after `.` inside a machine reads a field. |
| [types.record.spread.form] | A | Provisional: one spread, written last; a spread that copies no field is a compile error. Named fields win over the spread whatever the order. |
| [types.sum.variant.empty] | A | Provisional: `| Final {}` is a compile error (parser). |
| [types.variant.spread] | A | Provisional: the parser reports a compile error at the spread in a variant constructor, even when the source is the same variant. `...` in a variant pattern still ignores fields. |
| [types.brand.inner] | A | Provisional: any type but a function type; a generic brand is a compile error. A brand has a Core type of its own ([host.test.report] writes `Code { value: 7i }`). |
| [types.opaque.sum] | A | Provisional: `opaque` on a sum type: other modules can match, and building a variant there is [types.opaque.build]. |
| [types.generic.explicit] | A | Provisional: a call, a record value or a variant value that writes type arguments is inferred as if it had left them out. Its type arguments stay open while its arguments and fields are read: the plain values first, then the values that write type arguments of their own, then the function values. Reading a function value takes a written argument only where the body needs the type of an open variable of the site, which `field_read` and the end of the function value report: that variable is bound to the written type on the spot (`force_explicit`) and the site counts as needing them. At the end of the site the written arguments are redundant, and the site reports the rule, when it was never forced, every variable is fixed and the written types agree; a mismatch is an ordinary type error. A later use never counts. The site's state is a stack entry, so a nest of sites is read once: work is a constant number of steps for each site and each forced variable; the scale test measures 250 and 1000 sibling sites and nests of 8 and 16. |
| [types.array.spread.count] | A | Provisional: any number of array spreads; a spread in a map or set value is a compile error (parser). |
| [types.map.duplicate] | A | Provisional: a literal key or item written twice is a compile error; equal computed keys keep the first position and the last value. |
| [types.nonzero.args] | A | Provisional: `T` other than Int or Decimal is a compile error, also through generics. |
| [expressions.arithmetic.nonzero] | A | Provisional: arithmetic on `NonZero<T>` is a compile error, except `/` with it as the divisor. |
| [expressions.comparison.collections] | — | Decided, Provisional: `==` and `!=` on arrays, maps and sets compare content. Lowering emits the ordinary `PrimOp::Equal(ty)`; the compile-time evaluator compares arrays in order and maps and sets by content. |
| [expressions.field.sum] | A | Provisional: `.field` on a sum type is a compile error. |
| [expressions.function.inference_fails] | A | Provisional: a function value's parameter types are fixed at the end of its own expression, from its context and its body; a later use gives nothing, and a parameter still open is a compile error with this rule. |
| [bindings.block.empty] | A | Provisional: `{}` is a compile error (parser). |
| [matching.match.scrutinee_literal] | A | Provisional: an unparenthesised record or variant value with fields as the matched value is a compile error (parser). |
| [matching.literal.float] | A | Provisional: a Float literal pattern is a compile error; a Decimal literal pattern matches by numeric value, so `1.0d` and `1.00d` are one pattern. It is `Test::DecimalRange` with equal bounds. |
| [matching.range.types] | A | Provisional: a range has Int or Decimal bounds, and both bounds have one type (parser). A Float or String bound is a compile error. A Decimal range is `Test::DecimalRange`; an open end is the smallest or largest Decimal. A range pattern after `any` takes either type, as the grammar says; test generation is not built. |
| [matching.range.empty] | A | Provisional: a range whose lower bound is above its upper bound is a compile error. |
| [matching.variant.braces] | A | Provisional: a variant with fields matched without braces is a compile error. |
| [matching.record.field_order] | A | Provisional: the fields of a record or variant pattern may be listed in any order, as in a record value; fields are matched by name through their declared index, so the order changes no plan. No diagnostic. |
| [matching.brand.pattern] | A | Provisional: `Brand { value }` and `Brand { value: p }` match the wrapped value. |
| [matching.array.rest_position] | A | Provisional: an array pattern has at most one `...`, anywhere among its items, with an optional name; a second `...` is a compile error (parser). `ArrayRest.position` counts the items before it. |
| [matching.template.alone] | A | Provisional: a template of one placeholder is a compile error. |
| [matching.several.or_rows] | A | Provisional: `|` joins patterns at one position and binds tighter than `,`. No form joins rows, so `0i, 0i | 1i, 1i` is three patterns and breaks [matching.several.count]. |
| [functions.lines.order_in_line] | A | Provisional: the names of a `needs` or `fails` line come in alphabetical order, each once (parser). |
| [functions.tail.handlers] | A | Provisional: a call is not a tail call while a `with` of its function is in effect (lowering, `with_depth`). |
| [functions.tail.function_values] | A | Provisional: calls through function values use `TailCall` under the same conditions as named calls (6.4). |
| [capabilities.effect.generic] | A | Provisional: type parameters on an effect are a compile error (parser). |
| [capabilities.tag.mixed] | A | Provisional: a capability used or listed both with and without a tag is a compile error. |
| [capabilities.handler.setup_statements] | A | Provisional: a statement other than `let` in handler setup is a compile error (parser). |
| [capabilities.handler.machine_in_setup] | A | Provisional: starting a machine in handler setup is a compile error. |
| [capabilities.handler.parameter_names] | A | Provisional: a handler operation names its parameters as the effect declaration does; `_` stands for an unused one. |
| [capabilities.cleanup.defect] | A | Provisional: a defect runs no cleanups (the runtime stops hard). |
| [capabilities.with.placement] | A | Provisional: `with` is accepted in every block; in handler setup it is a compile error. |
| [capabilities.with.unused] | A | Provisional: a handler put in place that nothing in its region uses is a compile error (`capabilities::uses`). Each entry of `provided` records whether a use found it; `record` marks the innermost entry for the capability, so a use after an inner `with` for the same capability, and a call through a function value written before the `with`, belong to the other handler. A use is an operation, a function or machine that needs the capability, or a handler or machine run put in place in the region that needs it. A handler group's own `with` lines have no region and are not checked; a group put in place is checked for each handler it installs. `is_cleanup_only` spares a handler (a group's member included) for a capability that declares no operation when the handler has a `cleanup` block. The report waits until the body is fully read and is skipped for a body the collector could not read exactly. |
| [failures.fail.unreachable] | A | Provisional: a statement after `fail` is a compile error. |
| [failures.try.extra] | A | Provisional: `try` on a call with no failures to pass on is a compile error. |
| [failures.catch.unknown] | A | Provisional: a type in `catch<...>` that the call can't fail with is a compile error. |
| [failures.catch.nothing] | A | Provisional: `catch` on a call or block that can't fail is a compile error. Machine work requires `catch` ([machines.work.cant_fail]). |
| [failures.union.fail] | A | Provisional: `fail` of a union value adds every member to the failures of the function. |
| [failures.generic.union] | A | Provisional: a union or Never filling a failure type parameter is a compile error at the use. |
| [failures.generic.report] | A | Provisional: reported at the use, naming the type given for `E`. |
| [failures.defect.list] | A | Provisional: includes [memory.defect.explicit]. |
| [machines.decl.generic] | A | Provisional: type parameters on a machine are a compile error (parser). |
| [machines.initial.unit] | A | Provisional: an `initial` block, or a parameter list, on a machine whose context is `Unit` is a compile error with this rule. |
| [machines.state.unreachable] | A | Provisional: a state that no walk from the start state through `on`, `after` and work-arm targets reaches is a compile error at the state, naming it; one walk visits each state and target once. |
| [machines.state.item_order] | A | Provisional: the parser takes the items in the order `work`, `after`, `on` and reports the first item out of place, saying where it goes (parser). |
| [machines.work.count] | A | Provisional: a second `work` in a state is a compile error at it. |
| [machines.work.machines] | A | Provisional: work may call the operations of other machines (the machine then lists them in `needs`); listing or calling its own machine is a compile error with this rule. Machines that call each other in a cycle get the ordinary `run_needs` error; started-from-work machines are to be revisited. |
| [machines.after.same_moment] | A | Provisional: when several timers of one state pass at the same moment the `after` line written first wins; the others are dropped with the state. |
| [machines.after.not_positive] | A | Provisional: an `after` whose duration is zero or negative fires at once, behind the events already queued when the state was entered; it reads no clock. |
| [machines.capability.fake_form] | R | A handler declared for a machine capability is rejected (M3). |
| [machines.capability.other_region] | A | Provisional: an address works through any region while its machine runs; once the starting region ended, `send`, `wait` and `snapshot` fail with `MachineEnded` and `done` is a defect with this rule. A region's epoch is never reused. |
| [machines.done.type] | A | Provisional: `done` gives `FinalSnapshot<M>`, written in source as that name (`FinalSnapshot<Race>`); it is `Ty::FinalSnapshot`, distinct from `Snapshot<M>`, and a mismatch between them cites this rule ([matching.coverage.final_states]). |
| [machines.done.already_ended] | A | Provisional: `done` on a machine in a final state gives the final snapshot at once, every time, while the region lasts. |
| [machines.address.equality] | R | Provisional: `==` and `!=` on an `Address`, or on a type that holds one at any depth, are compile errors, and so is an address as a map key or set item (also through a generic parameter). |
| [tasks.capability.handler_form] | R | A handler declared for `Tasks` is rejected (M3). |
| [tasks.first.error_order] | A | Provisional: every run gives its error to the slot of its item, so the errors of `Tasks.first` are in item order whatever order the runs end in. |
| [tasks.first.empty] | A | Provisional: `Tasks.first` of no items gives `Result.Err` with an empty array at once and starts no run. |
| [tasks.within.late_value] | A | Provisional: work that returns after the limit but before a capability call stopped it gives its value; only a stop at a capability call fails with `TimedOut`. |
| [tasks.limit.type] | — | The `Tasks` declaration ([tasks.signature.exact]) gives `limit: Int`; the compiler follows it, with [tasks.limit.below_one]. |
| [memory.scope.extent] | A | Provisional: a value lives until the activation, task or machine step that holds it ends; blocks, arms and `with` regions don't end it. Core marks source blocks (`ScopeKind::Source`: blocks, bodies, arms, function values, `with` regions, handler setup). A backend may free a value at any source block end after its last use, never before. Synthetic blocks don't mark anything. |
| [memory.scope.captured] | O | Backend. |
| [memory.copy.cost] | O | Backend. |
| [memory.machine.free] | A | Provisional: a final machine's region is freed when its `run()` region ends (about 570 bytes kept for each ended machine until then). |
| [memory.defect.proven] | A | Provisional: an overflow in a constant's value is the compile error [bindings.constant.compile_time], and its message cites [memory.defect.overflow]. Anywhere else the defect happens at run time, when the program evaluates the operation, whatever the compiler can prove. No diagnostic of its own. |
| [memory.defect.report] | O | The playground shows the rule ID and the source position (question 15). |
| [memory.defect.explicit] | A | Provisional: `Never.unreachable` stops with its rule, reason and call site. Constant evaluation reports [bindings.constant.compile_time]. |
| [host.clock.not_positive] | A | Provisional: `Clock.wait` of zero or less yields once (the task goes to the back of the ready queue) and reads no clock. |
| [host.wasm] | R | Provisional: a WebAssembly host provides `Console`, `Clock` and `Tasks`. Every other `native_*` handler is a compile error under this rule. |
| [host.defect.response] | — | Not reached: no server. |
| [host.boundary.validation] | — | Not reached. |
| [host.cancel.signal] | — | Not reached. |
| [host.net.fake] | R | Later. |

## 9. Tracks

### 9.1 Track list

Each track works in its own worktree and branch from `feat/compiler`. `rule-owners.txt` names the primary owner of each Annex B rule; the prefixes below are a summary.

| Track | Owns (files) | Rules (summary) | In → out | Milestone |
|---|---|---|---|---|
| T1 Lexer | `tero_lexer/src/*` except `token.rs` | `lexical.*` except comma, end, angle and interpolation printing; [types.literal.int.fraction] | `SourceFile` → `Vec<Token>` | M1 |
| T2 Parser | `tero_parser/src/*` | comma, end, angle, precedence, pipe form, keywords, the parser-only rules of the changes section, parser rejections of section 8 | tokens → `FileAst` | M1 |
| T3 Project | `tero_project/src/*` | `modules.*` except those of T2 and T4 | `Program` → `ProjectGraph` | M1 |
| T4 Resolve | `tero_resolve/src/*` | `names.*` except keywords, qualified calls, namespaces, prelude names, [modules.module.unique], [modules.import.rename], [modules.import.type_namespace] | → `Resolved` | M1 |
| T5 Types | `tero_check/src/{collect,infer,whole_program}.rs`, `infer/` | `types.*`, `expressions.*`, `bindings.*`, `functions.*` not owned elsewhere, interpolation printability, obligations | → `TypedProgram` | M1 thin, M2 |
| T6 Matching | `tero_check/src/matching.rs`, `matching/` | `matching.*` except [matching.template.separated] | → `matches` | M2 |
| T7 Effects | `tero_check/src/{capabilities,failures,entry}.rs` | `capabilities.*`, `failures.*`, `host.entry.*` except the exit code, [host.reach.capability], [host.reach.foreign], function effects | → `bodies`, `function_values` | M1 thin, M2 |
| T8 Values | `tero_check/src/constants.rs`, `tero_base/src/{decimal,text}.rs` | `bindings.constant.*`, `types.decimal.*`, [lexical.interpolation.text] | → `constants`; Decimal, time and text helpers | M2 |
| T9 Library | `tero_library/**` | `prelude.*`, `library.*`, `json.*` and host-module rules (the Core tier first), intrinsic and host defects | library files, intrinsics | M1 thin, M2 |
| T10 Lowering | `tero_lower/src/{lib,builder,decision}.rs` and new modules, `tero_core/src/*` beyond the types | `functions.tail.*`, `memory.*`, run-time defects of the language | → `core::Program` | M1 thin, M2 |
| T11 Harness | `tero_driver/**`, `tero_conformance/**`, `conformance/**`, `programs/**` | [notation.examples] | placement, wrappers, companions, snapshots | M1, M2 |
| T12 Machines | `tero_check/src/machines.rs`, `tero_lower/src/machines.rs` | `machines.*` | | M3 |
| T13 Tasks and Clock | `tero_check/src/tasks.rs`, `tero_lower/src/tasks.rs` | `tasks.*`, `host.clock.*` | | M3 |
| T14 Tests | `tero_check/src/tests.rs` and later lowering files | `host.test.*` | | M4, then later |

Dependency order (who needs whose output, not who may start): T1 → T2 → T3 → T4 → T5 → {T6, T7, T8} → T10. T9 and T11 serve all.

### 9.2 Milestones

**M1**: `programs/hello` compiles in `BuildMode::Program` with no diagnostic. Its Core IR has an entry function with one `With` of the `Host(Console)` handler whose body calls slot `print` with an interpolated string made from a String and an Int ("Tero has 3 users") and yields `ExitCode.Success`; `programs/hello/expected.stdout` and `expected.exit` state what it prints and its exit status, and the snapshot `programs/hello/expected.core` passes once the Core printer exists. Needed: T1 (names, keywords, punctuation, Int, strings with interpolation), T2 (imports, `type`, `fn`, `effect`, bodiless library forms, `with`, calls, record, variant and array values, `return`), T3 (build literals, `uses`, import targets), T4 (imports, prelude, members), T5 (collect; infer for calls, literals, variants, records; whole_program with no generics), T7 (with of a host handler, `main`, empty `needs` and `fails`), T9 (what exists), T10 (`hello`), T11 (snapshot). `matching`, `constants`, `tests`, `tasks` and `machines` stay silent because `hello` uses none of them.

**M2**: for chapters 3 to 12, every example passes or is excluded by a reviewed line of `examples.txt`; the 17 current exclusion lines are M3 or later work (machines, `Tasks`, package imports, tests) or Reference errors. The test `chapters_three_to_twelve_have_no_failure` is enabled. For each track: every Invalid example of a rule it owns passes, and every Valid example of its chapters passes once the M2 tracks are integrated. The Core tier of chapter 17 is declared and lowers.

**M3**: `Clock`, `Tasks`, then machines, including the excluded examples of chapters 5 to 12.

**M4**: plain tests: `test` and `suite` declarations, `check` and the `Expect` checks, from the checker to `Program.tests` and `Program.suites`. A `host.test.*` rule is M4 in `rule-owners.txt` only when the compiler reports that rule itself; the others stay `later`.

### 9.3 Pre-registered modules and frozen interfaces

No track edits another's files. These modules exist already, registered in their crate roots:

| Module | Owner | Frozen interface |
|---|---|---|
| `tero_base::calendar` | T8 | `is_leap_year`, `days_in_month` (used by T1) |
| `tero_base::decimal`, `tero_base::text` | T8 | none yet; T8 adds functions |
| `tero_ast::visit` | skeleton | `Visit`, `walk_*` |
| `tero_check::{tests, tasks, machines}` | T14, T13, T12 | `check(input, typed, diagnostics)` |
| `tero_check::failures::catch_result` | T7 | signature in 2.7 and 5.2; called by T5 |
| `tero_lower::builder` | T10 | `FunctionBuilder::local`, `region`; `BlockBuilder::new`, `bind`, `run`, `finish`; `TypeMap::get`, `add` |
| `tero_lower::decision` | T10 | `FnLower::match_expr(expr, match, block, tail) -> Expr`, `FnLower::apply_irrefutable(block, plan, operand)`. The earlier `lower_plan(function, types, plan, scrutinees, arm_body)` could not work: lowering a plan binds the leaf's names for the arm body, evaluates the guard, keeps the tail position and substitutes type parameters, and all of that lives in the function lowering, not in a builder and a callback. |
| `tero_lower::machines::lower_machine` | T12 | `(input, types, machine) -> Option<MachineId>` |
| `tero_lower::tasks::lower_tasks_call` | T13 | `(function, tasks, call) -> Option<Call>` |

Integration files (`tero_check/src/lib.rs`, `tero_lower/src/lib.rs`, `tero_base/src/lib.rs`) change only through `feat(contract)` commits.

## 10. Gaps

Places where the Reference leaves the compiler guessing, with the choice made. Language questions are in section 12.

1. **Rule counts.** `spec/README.md`, the D.2 heading and Annex C say 101 Open and 236 Provisional; the rows and the chapter headers give 100 and 237. The tests follow the rows.
2. **No rule for a grammar mismatch.** `Diagnostic::syntax` cites a `*.form` rule or [notation.grammar] (question 17).
3. **Not-implemented diagnostic.** `Code::NotImplemented` has no rule; it is temporary.
4. **Intrinsics.** The Reference has no way to mark a library function as built in; library files may hold bodiless declarations.
5. **Prelude path.** The prelude has no module path; the compiler uses `#prelude`.
6. **Examples assume things in prose.** Chapters 7, 11 and others say in prose which declarations and imports their examples assume. The harness supplies them with fixtures, companions and `import` entries; they are not Reference errors.
7. **Examples are fragments.** A Valid example is valid in the harness project (7.1).
8. **`fn main() -> Int`.** `MainDecl` can't parse it, but the chapter expects [host.entry.main]; the parser treats `main` as a `FunctionDecl`.
9. **Most negative Int.** `-9_223_372_036_854_775_808i` in an expression is unary minus on an out-of-range literal, so [lexical.number.range] rejects it; in a pattern it is valid ([lexical.number.negative]). `Int.min_value()` is Common tier.
10. *Closed:* [matching.range.types] and [matching.literal.float] are decided (Provisional): `RangeBound` admits Int and Decimal, and a Float or String bound is a compile error. `"-" NumberLiteral` still parses a Float so the checker can name [matching.literal.float].
11. **Tasks limit.** [tasks.limit.type] is Open; the declaration gives `limit: Int`; followed.
12. *Closed:* [lexical.string.unicode_escape] is decided (Provisional): `\u{hex}` in both string forms.
13. **Annex C rows cut short** by an unescaped `|`: [types.sum.variant.empty]. The row of [matching.several.or_rows] went when the rule was decided.
14. **Missing project file.** File 0 is kept so [modules.project.file] has a span.
15. **Contextual keywords.** The lexer can't know it is inside a `machine`; the parser reserves the words.
16. **`// In` forms** are not defined in 2.5; the harvest reads all three.
17. **Uncatalogued rules.** Annex B misses rules that state errors or defects, such as [host.test.generation] and [types.decimal.precision] (question 10).
18. **Function types carry no capabilities** ([types.function.effects]); suspension of closure calls is decided over the whole program.
19. **Machine IR** is a convention of this contract (6.8); chapter 13 gives behaviour only.
20. **Tiers.** M2 implements the Core tier only, as [prelude.library.tiers] allows.
21. **Keyword-named prelude functions.** `NonZero.from`, `Date.from`, `Option.or` need a keyword after a dot, which [names.keyword.after_dot] leaves Open for fields and operations (question 12).
22. **Two IDs for one fault.** 08#4 cites [bindings.let.pattern] and 09#30 cites [matching.let.definition] for a refutable `let` (question 16).
23. **Test-only modules in normal builds.** [host.test.form] leaves test files out of normal builds; excluded files stay visible to the project graph so the right rule is reported.

## 11. Review 1 triage

Every finding of `contract-review-1.md`, checked against the Reference text.

| # | Verdict | Reason |
|---|---|---|
| 1 | Confirmed | [prelude.nonzero.signature] and [prelude.time.from] declare `NonZero.from` and the time `from` functions; [names.keyword.after_dot] asks only about field and operation names. Fixed in 3.4. |
| 2 | Confirmed | `hello` ran passes that always reported `NotImplemented`, and the skeleton test required a missing lexer. Gated passes and a rule-only test; M1 pass list in 9.2. |
| 3 | Confirmed | `failures::check` took `&TypedProgram` but had to write `bodies[*].fails` ([failures.fails.complete]). All passes now take `&mut`; 5.1 says who creates each entry. |
| 4 | Confirmed | Interpolations and templates held strings only, so [names.unused.binding] and [matching.template.binds] had nothing to key. New `Text` and `Template` nodes with `Name`s. |
| 5 | Confirmed | 12#23 declares `fails E` ([failures.generic.param]); 12#24 needs [failures.generic.fill] on an unreachable use. Obligations are checked at every use; reachability only selects code. |
| 6 | Confirmed | 08#16 makes a `Duration` and a `TimeZone` constant ([bindings.constant.compile_time]). `TimeValue` has all nine types; `constant_types`; constant mode in 5.6. |
| 7 | Confirmed | [capabilities.cleanup.needs] lets cleanup wait; setup and `else` mappers too. Suspension graph in 6.6; `With.suspends`, `FailAction::Map.suspends`. |
| 8 | Partly confirmed | [functions.tail.else] makes it a tail call; the IR now has a `TailCall` node that keeps `Map` routes, with a mapper chain off the control stack. Whether that memory meets [functions.tail.guaranteed] is question 2. |
| 9 | Confirmed | [machines.outcome.match] lets a `match` arm give `reject`. `Outcome` is replaced by `Expr` with `ExprKind::Reject`. |
| 10 | Confirmed | No interface carried rests, templates or bindings to lowering. `DecisionPlan` in `tero_types`, written by matching, read by `tero_lower::decision`. |
| 11 | Confirmed | `billing/mod.tero` exported children with no files ([modules.export.children], [modules.module.empty_folder]). Child files added; test `base_project_breaks_no_rule`. |
| 12 | Confirmed | [host.test.form]: normal builds leave test files out. `BuildMode`; excluded files stay in the source map; `Program.tests` and `suites`. |
| 13 | Confirmed | Prefixes left 20 Annex B rules without owner and 4 with two. `rule-owners.txt` gives all 414 one owner, tested. |
| 14 | Confirmed | [lexical.token.angle], [bindings.let.notype], [capabilities.with.fails_form] and others are visible only to the lexer or parser. Reassigned (changes section). |
| 15 | Confirmed | The contract named an Open rule as a grammar fallback, and `Diagnostic::rule` asserts on Open rules ([notation.status]). `Diagnostic::syntax` never panics. |
| 16 | Confirmed | [machines.after.several] is Approved; only [machines.after.same_moment] is Open. Several timers accepted. |
| 17 | Confirmed | 07#6 divides by `NonZero<Decimal>` ([expressions.arithmetic.divisor]). The divisor is exempt. |
| 18 | Confirmed | [expressions.comparison.equality] approves `==` on all data; only the meaning on collections is Open. Checker accepts; run waits (question 1). |
| 19 | Confirmed | A body-wide "minus what catch handles" is wrong for two calls ([failures.catch.rest], [capabilities.with.fails]). Boundary-sensitive algorithm in 5.4. |
| 20 | Confirmed | With `catch<X>` naming only types the call can't fail with, the handled set is empty ([failures.catch.error_type]). Now rejected as undecided ([failures.catch.unknown]). |
| 21 | Confirmed | [failures.union.identity] makes `A | B` and `B | A` one type. `TypeTable::union` sorts and rejects duplicates. |
| 22 | Confirmed | No rule forbids expanding recursion ([functions.recursion.allowed], [modules.program.specialise]). Detected and reported as `Unsupported` (question 4). |
| 23 | Confirmed | [types.generic.equality] covers only `==` and `!=`; [types.generic.noclass] forbids per-type behaviour. Generic arithmetic and ordering rejected at the definition. |
| 24 | Confirmed | `"inv_7"` after `"inv_{number}"` is unreachable by [matching.arm.unreachable]; Unit, time literals and uninhabited cases were missing. 5.3 rewritten. |
| 25 | Confirmed | 09#20 cites [matching.guard.no_coverage]; 08#4 and 09#30 cite two IDs for one fault; 09#18 needs the separation check first. Precedence in 3.5; `equivalent.txt`. |
| 26 | Partly confirmed | The conservative rule was correct but slow ([types.function.effects]). `InstanceKey.callback_suspends` added; the fallback stays. |
| 27 | Confirmed | Tags ([capabilities.tag.install]) and generic operations ([capabilities.operation.generic]) had no slot convention. 6.5 defines identities and slots. |
| 28 | Confirmed | `HostCapability` lacked `Tasks`, and `within` needs the caller's `Clock` ([tasks.within.clock]). `HostCapability::Tasks`, `implicit_needs`, `implicit_evidence`. |
| 29 | Partly confirmed | The callee kind already identified capability calls, but the text tied cancellation to suspension ([tasks.cancel.stop]). Rewritten in 6.7; cleanup shielding is question 9. |
| 30 | Confirmed | No callback convention for work, timers or `set` ([machines.set.form], [machines.leave.cancel]). Machine ABI in 6.8; `done` accepted with an internal type. |
| 31 | Confirmed | `IntrinsicEntry` had no defects ([prelude.int.defects]). `defects` per entry, `host_defects`, `Call.defects`, `UNIVERSAL_DEFECTS`. |
| 32 | Confirmed | No field, operation-implementation or obligation tables; or-pattern binders unspecified; inference variables in the shared table. All added; `Ty::Var` removed. |
| 33 | Confirmed | `() => f()` returned from `wrap` escapes a function parameter by capture ([capabilities.lambda.escape_check]). Rejected meanwhile (question 6). |
| 34 | Confirmed | Each row rechecked: packages, explicit type arguments, map duplicates, machine start in setup, cleanup on defect, `done`, scopes. Section 8 revised. |
| 35 | Confirmed | Several tracks needed others' files. Pre-registered modules and frozen interfaces (9.3); per-track passing lists. |
| 36 | Confirmed | 05#18, 11#23, 11#25 and others need M3 or test work. 27 reviewed exclusions in `examples.txt`; M2 criteria in 9.2. |
| 37 | Confirmed | 12#14 became a constant. A top-level `let` fragment now needs explicit placement. |
| 38 | Confirmed | Wrappers without a placeholder, silent overwrites, unattributed diagnostics. All are harness errors now; the hash covers the whole block. |
| 39 | Confirmed | 03#3 and 03#14 need no wrapper; skips were silent. Lexical negatives compile directly; unplaced examples fail with a reason; M2 gate test. |
| 40 | Confirmed | 06#24 needs `ValidInvoice` in another module; 12#24 needs `unwrap`; 07#19 needs an import. Companions and an `import` action. |
| 41 | Confirmed | A `fn main(` substring test, and reachability could hide unchecked bodies ([types.static.checked]). Structural main test; every body is checked (5.8). |
| 42 | Confirmed | `-9223372036854775808i` breaks [lexical.number.grouping]. Gap 11 corrected; `Int.min_value` is Common. |
| 43 | Partly confirmed | The Reference gives significant digits only ([types.decimal.precision]); `scale: u8` holds 28. The Reference now gives the scale 0 to 28; a longer literal is a compile error and `/` keeps 28 digits or 28 places. |
| 44 | Confirmed | `type Primary = {};` matched the old scanner ([types.record.empty]). Declaration-aware scanner with its own test. |
| 45 | Confirmed | [host.test.generation] and [types.decimal.precision] state an error and a defect but are not in Annex B. `Kind::Uncatalogued`; question 10. |

## 12. Questions for the language owner

Each question names its rules, shows one complete Tero example and says what the compiler does meanwhile. None of these is decided in code.

### 1. Collection equality

Decided as Provisional ([expressions.comparison.collections]): arrays compare item by item in order, and maps and sets by content whatever the order they were built in. No question remains.

### 2. Tail calls through `try … else`

Rules: [functions.tail.guaranteed], [functions.tail.else], [failures.try.else], [memory.scope.free].

```tero
type Problem =
  | End
  | Step { n: Int, previous: Problem };

fails Problem
fn descend(n: Int) -> Int {
  return match n == 0i {
    true => fail Problem.End,
    false => try descend(n - 1i) else (error) => Problem.Step { n, previous: error },
  };
}
```

The recursive call is a `TailCall`. Each level leaves a pending mapper that captures its own `n`; the backend keeps these mappers in a chain off the control stack, so memory grows with depth but the stack doesn't. Does that meet "a tail call uses no stack space", or must the mappers also take no memory?

### 3. Tail calls inside `with` and through function values (resolved)

Rules: [functions.tail.handlers], [functions.tail.function_values], [functions.tail.guaranteed].

```tero
effect Log {
  write(text: String) -> Unit;
}

handler silent_log() -> Log {
  write(text) {
    let _ = text;
  }
}

needs Log
fn count(n: Int) -> Unit {
  match n {
    0i => Log.write("done"),
    _ => count(n - 1i),
  };
}

fn quiet_count(n: Int) -> Unit {
  with silent_log();
  count(n);
}
```

`count(n)` in `quiet_count` stays an ordinary call so the handler can be removed afterward. A call through a function value has the same restriction. Outside such a region, both kinds of tail call share the constant-stack guarantee.

### 4. Expanding polymorphic recursion

Rules: [modules.program.specialise], [functions.recursion.allowed], [types.generic.infer].

```tero
fn grow<T>(value: T, depth: Int) -> Int {
  return match depth {
    0i => 0i,
    _ => grow([value], depth - 1i),
  };
}

fn start() -> Int {
  return grow(1i, 3i);
}
```

Specialising `grow` needs `grow<Int>`, `grow<Array<Int>>`, and so on without end. Meanwhile the compiler reports `Unsupported` with [modules.program.specialise] at the inner call. Is expanding polymorphic recursion part of the language?

### 5. Generic arithmetic and ordering

Rules: [types.generic.noclass], [types.generic.equality], [expressions.arithmetic.operators], [expressions.comparison.ordering].

```tero
fn add<T>(first: T, second: T) -> T {
  return first + second;
}
```

[types.generic.equality] defers `==` on a type parameter to the uses; nothing defers `+` or `<`. Meanwhile the compiler rejects arithmetic and ordering on a type parameter at the definition with [expressions.arithmetic.operators] or [expressions.comparison.ordering]. Confirm, or extend the deferral.

### 6. Function values that capture a function parameter and escape

Rules: [capabilities.lambda.escape], [capabilities.lambda.escape_check], [expressions.function.effects].

```tero
fn wrap(check: (Int) => Bool) -> (Int) => Bool {
  return (amount) => check(amount);
}
```

The returned function value is written where it is returned and uses no capability itself, but it carries `check`, which may use handlers of the caller's region. Meanwhile the compiler rejects a stored or returned function value that captures a function-typed parameter, with [capabilities.lambda.escape_check]. A generic identity `fn same<T>(value: T) -> T` filled with a function type is accepted meanwhile, because the rule is checked inside one function. Which reading is intended?

### 7. `catch<...>` naming a type the call can't fail with

Rules: [failures.catch.unknown], [failures.catch.error_type], [failures.catch.rest].

```tero
type StoreFailure =
  | Offline;

type MailFailure =
  | Rejected { reason: String };

fails MailFailure
fn send() -> Unit {
  fail MailFailure.Rejected { reason: "spam" };
}

fails MailFailure
fn attempt() -> Result<Unit, StoreFailure> {
  return try catch<StoreFailure> send();
}
```

Nothing is left for the Result's error type. Meanwhile any type in `catch<...>` that the call can't fail with is rejected as undecided ([failures.catch.unknown]).

### 8. Decimal scale

*Closed:* the scale runs 0 to 28 ([types.decimal.precision], amended): a literal with more places is a compile error, `+ - *` that need more places are a defect, and `/` rounds to 28 digits or 28 places, whichever gives fewer digits.

Rules: [lexical.number.range], [types.decimal.precision], [lexical.interpolation.text].

```tero
let tiny = 0.000000000000000000000000000001d;
```

The literal has one significant digit and a scale of 30. The Reference limits significant digits only. Meanwhile a scale above 28 is `Unsupported` with [types.decimal.precision]. What range of scale does Decimal have?

### 9. Cancellation during a cleanup

Rules: [tasks.cancel.stop], [tasks.cancel.cleanup], [capabilities.cleanup.runs], [capabilities.cleanup.needs].

```tero
from "@tero/host" import { Clock };

effect Marker {
  mark() -> Unit;
}

needs Clock
handler slow_marker() -> Marker {
  mark() {
    let _ = ();
  }

  cleanup {
    Clock.wait(Duration.seconds(5i));
  }
}

needs Clock
fn marked() -> Int {
  with slow_marker();
  Marker.mark();
  return 1i;
}

needs Clock, Tasks
fails TimedOut
fn bounded() -> Int {
  return try Tasks.within(Duration.seconds(1i), () => marked());
}
```

If the limit passes while the cleanup waits, does the cancellation stop the cleanup at its next capability call? Meanwhile the cleanup runs to its end, shielded, so [capabilities.cleanup.runs] holds.

### 10. Rules missing from Annex B

Rules: [host.test.generation], [types.decimal.precision], [notation.wording].

```tero
from "@tero/test" import { Expect };

suite Applies(apply: (Int) => Int) {
  "keeps two" {
    try Expect.equal(apply(2i), 2i);
  }
}

test "functions can't be generated" {
  check Applies(any (Int) => Int);
}
```

[host.test.generation] makes this a compile error and [types.decimal.precision] states a defect, but Annex B lists neither. Meanwhile they are `Kind::Uncatalogued`; diagnostics still cite them, but `rule-owners.txt` covers Annex B only. Please add them, or confirm that Annex B is not complete by design.

### 11. Which host capabilities the playground provides

Rules: [host.wasm], [host.native.handlers], [host.target].

```tero
from "@tero/host" import { Clock, native_clock };

fn main() -> ExitCode {
  with native_clock();
  return ExitCode.Success;
}
```

Settled by [host.wasm] (Provisional): `Console`, `Clock` and `Tasks` are accepted; every other `native_*` handler is rejected with [host.wasm].

### 12. Keywords as namespace function names

Rules: [names.keyword.after_dot], [prelude.nonzero.signature], [prelude.time.from].

```tero
fn average(total: Int, count: Int) -> Option<Int> {
  return match NonZero.from(count) {
    Option.Some { value } => Option.Some { value: total / value },
    Option.None => Option.None,
  };
}
```

The prelude needs `NonZero.from`, `Date.from` and `Option.or`. A keyword is accepted as a namespace function name and rejected as a field or operation name. *Closed:* [names.keyword.after_dot] is decided for fields and operations only, and its text says so.

### 13. Duplicate keys in a map value

Rules: [types.map.duplicate], [types.map.key].

```tero
fn labels(first: String, second: String) -> Map<String, Int> {
  return #{first: 1i, second: 2i};
}
```

*Closed:* [types.map.duplicate] is decided (Provisional). Literal duplicates are compile errors; computed duplicates keep the first position and the last value, in constants as at run time.

### 14. Version strings

Rules: [modules.project.version_form], [modules.project.exact].

```tero
from "@tero/build" import { Project, Package };

type Layer =
  | App;

fn project() -> Project<Layer> {
  return Project {
    name: "shop",
    layers: [Layer.App],
    packages: [Package { name: "stripe", version: "2.4" }],
  };
}
```

Meanwhile three dot-separated numbers (`2.4.1`) count as exact and anything else is rejected as undecided. Which forms are exact?

### 15. Run-time behaviour the playground must choose

Rules: [memory.defect.report], [capabilities.cleanup.defect].

```tero
fn main() -> ExitCode {
  let largest = 9_223_372_036_854_775_807i;
  let _ = largest + 1i;
  return ExitCode.Success;
}
```

Meanwhile a defect prints its rule ID and position and stops with no cleanup; timers that pass together take the earlier `after` line; the machine and task items wait for M3. Each needs your choice before M3 ships.

### 16. Two rule IDs for one fault

Rules: [bindings.let.pattern], [matching.let.definition].

```tero
fn first_amount(amounts: Array<Decimal>) -> Decimal {
  let Option.Some { value } = Array.get(amounts, 0i);
  return value;
}
```

08#4 cites [bindings.let.pattern] and 09#30 cites [matching.let.definition] for a refutable `let`. Meanwhile the compiler reports [bindings.let.pattern] and the harness accepts either. Which one should the examples cite?

### 17. A rule for text that doesn't match the grammar

Rules: [notation.grammar], [notation.rule.id].

```tero
fn total(amount: Decimal) -> Decimal {
  return amount +;
}
```

No rule says that text which doesn't match Annex A is a compile error. Meanwhile the parser cites the `*.form` rule of the construct, or [notation.grammar]. Could the Reference add one?

### 18. Two rule IDs for one fault: arithmetic across number types

*Closed:* one rule for each fault. 06#3 now cites [expressions.arithmetic.same_type], the most specific rule for an arithmetic operator's operands, and the harness no longer accepts [types.conversion.none] for it.

Rules: [types.conversion.none], [expressions.arithmetic.same_type].

```tero
fn total(count: Int, price: Decimal) -> Decimal {
  return count * price;
}
```

06#3 cites [types.conversion.none] for this fault. The example in 7.3 that cites [expressions.arithmetic.same_type] has the same fault: `invoice.amount + 1i` mixes `Decimal` and `Int`. Both rules are Approved and both apply. The compiler reports [expressions.arithmetic.same_type] and the harness accepts either (`conformance/equivalent.txt`). Which one should the examples cite?


### 19. Function values that use capabilities and sit in a generic result, or leave the region of their handler

Rules: [capabilities.lambda.escape], [capabilities.lambda.escape_check], [capabilities.with.region], [expressions.function.effects].

```tero
from "@tero/host" import { Console, native_console };

fn wrap<T>(value: T) -> Option<T> {
  return Option.Some { value };
}

fn main() -> ExitCode {
  with native_console();
  let later = wrap(() => Console.print("hi"));
  let _ = Option.is_some(later);
  return ExitCode.Success;
}
```

*Closed:* A generic call that puts a function value in a record, a variant or a collection stores it, even in a local binding. This includes callback results. In the example, `wrap` stores the argument, so [capabilities.lambda.escape] applies. A function-typed parameter in the same position breaks [capabilities.lambda.escape_check]. A generic identity can give a function value back for a local call. The value must stay in the region of the handler it uses ([capabilities.with.region]), even through a capture. Passing through a region that installs another handler for the same capability does not change which handler the value uses ([expressions.function.effects]).
