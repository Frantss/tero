use std::cell::Cell;

use tero_ast::*;
use tero_base::{CalendarDate, FileId, Span};

pub type OperationSpec<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str);

pub struct Kit<'w> {
    pub file: FileId,
    ids: &'w Cell<u32>,
    cursor: &'w Cell<u32>,
}

impl<'w> Kit<'w> {
    pub fn new(file: FileId, ids: &'w Cell<u32>, cursor: &'w Cell<u32>) -> Kit<'w> {
        Kit { file, ids, cursor }
    }

    fn node(&self) -> NodeId {
        let next = self.ids.get();
        self.ids.set(next + 1);
        NodeId(next)
    }

    pub fn span(&self, length: usize) -> Span {
        let start = self.cursor.get();
        self.cursor.set(start + length as u32 + 1);
        Span::new(self.file, start, start + length as u32)
    }

    pub fn name(&self, text: &str) -> Name {
        Name {
            id: self.node(),
            text: text.to_string(),
            span: self.span(text.len()),
        }
    }

    pub fn expr(&self, kind: ExprKind) -> Expr {
        Expr {
            id: self.node(),
            kind,
            span: self.span(1),
        }
    }

    pub fn pattern(&self, kind: PatternKind) -> Pattern {
        Pattern {
            id: self.node(),
            kind,
            span: self.span(1),
        }
    }

    pub fn ty(&self, text: &str) -> TypeExpr {
        self.ty_args(text, Vec::new())
    }

    pub fn ty_args(&self, text: &str, args: Vec<TypeExpr>) -> TypeExpr {
        TypeExpr {
            id: self.node(),
            kind: TypeExprKind::Named {
                name: self.name(text),
                args,
            },
            span: self.span(text.len()),
        }
    }

    pub fn fn_ty(&self, params: Vec<TypeExpr>, result: TypeExpr) -> TypeExpr {
        TypeExpr {
            id: self.node(),
            kind: TypeExprKind::Function {
                params,
                result: Box::new(result),
            },
            span: self.span(2),
        }
    }

    pub fn union_ty(&self, members: Vec<TypeExpr>) -> TypeExpr {
        TypeExpr {
            id: self.node(),
            kind: TypeExprKind::Union(members),
            span: self.span(2),
        }
    }

    pub fn var(&self, text: &str) -> Expr {
        self.expr(ExprKind::Name(self.name(text)))
    }

    pub fn int(&self, value: u64) -> Expr {
        self.expr(ExprKind::Literal(Literal::Int { magnitude: value }))
    }

    pub fn date(&self) -> Expr {
        self.expr(ExprKind::Literal(Literal::Time(
            tero_base::TimeValue::Date(CalendarDate {
                year: 2026,
                month: 12,
                day: 14,
            }),
        )))
    }

    pub fn text(&self, parts: Vec<TextPart>) -> Expr {
        let span = self.span(1);
        self.expr(ExprKind::Literal(Literal::String(Text {
            parts,
            multi_line: false,
            span,
        })))
    }

    pub fn interpolation(&self, root: &str, fields: &[&str]) -> TextPart {
        TextPart::Interpolation {
            root: self.name(root),
            fields: fields.iter().map(|field| self.name(field)).collect(),
            span: self.span(1),
        }
    }

    pub fn interpolated(&self, root: &str) -> Expr {
        self.text(vec![self.interpolation(root, &[])])
    }

    pub fn paren(&self, inner: Expr) -> Expr {
        self.expr(ExprKind::Paren(Box::new(inner)))
    }

    pub fn add(&self, left: Expr, right: Expr) -> Expr {
        self.expr(ExprKind::Binary {
            op: BinaryOp::Add,
            op_span: self.span(1),
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    pub fn equal(&self, left: Expr, right: Expr) -> Expr {
        self.expr(ExprKind::Binary {
            op: BinaryOp::Equal,
            op_span: self.span(2),
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    pub fn field(&self, base: Expr, field: &str) -> Expr {
        self.expr(ExprKind::Field {
            base: Box::new(base),
            field: self.name(field),
        })
    }

    pub fn call(&self, name: &str, args: Vec<Expr>) -> Expr {
        self.expr(ExprKind::Call(Call {
            namespace: None,
            name: self.name(name),
            type_args: Vec::new(),
            args,
        }))
    }

    pub fn qcall(&self, namespace: &str, name: &str, args: Vec<Expr>) -> Expr {
        self.expr(ExprKind::Call(Call {
            namespace: Some(Namespace {
                name: self.name(namespace),
                type_args: Vec::new(),
            }),
            name: self.name(name),
            type_args: Vec::new(),
            args,
        }))
    }

    pub fn record(&self, type_name: &str, fields: Vec<FieldInit>) -> Expr {
        self.expr(ExprKind::Record {
            type_name: self.name(type_name),
            type_args: Vec::new(),
            fields,
        })
    }

    pub fn variant(&self, type_name: &str, variant: &str, fields: Option<Vec<FieldInit>>) -> Expr {
        self.expr(ExprKind::Variant {
            type_name: self.name(type_name),
            type_args: Vec::new(),
            variant: self.name(variant),
            fields,
        })
    }

    pub fn init(&self, name: &str, value: Option<Expr>) -> FieldInit {
        FieldInit::Field {
            name: self.name(name),
            value,
        }
    }

    pub fn lambda(&self, params: &[&str], body: Expr) -> Expr {
        self.expr(ExprKind::Function {
            params: params.iter().map(|param| self.binder(param)).collect(),
            body: Body::Expr(Box::new(body)),
        })
    }

    pub fn lambda_block(&self, params: &[&str], body: Block) -> Expr {
        self.expr(ExprKind::Function {
            params: params.iter().map(|param| self.binder(param)).collect(),
            body: Body::Block(body),
        })
    }

    pub fn binder(&self, text: &str) -> Binder {
        if text == "_" {
            Binder::Wildcard(self.span(1))
        } else {
            Binder::Name(self.name(text))
        }
    }

    pub fn matched(&self, scrutinee: Expr, arms: Vec<Arm>) -> Expr {
        self.expr(ExprKind::Match(MatchExpr {
            scrutinees: vec![scrutinee],
            arms,
            span: self.span(1),
        }))
    }

    pub fn arm(&self, pattern: Pattern, guard: Option<Expr>, body: Expr) -> Arm {
        Arm {
            patterns: vec![pattern],
            guard,
            body: Body::Expr(Box::new(body)),
            span: self.span(1),
        }
    }

    pub fn arm_block(&self, pattern: Pattern, body: Block) -> Arm {
        Arm {
            patterns: vec![pattern],
            guard: None,
            body: Body::Block(body),
            span: self.span(1),
        }
    }

    pub fn p_wild(&self) -> Pattern {
        self.pattern(PatternKind::Wildcard)
    }

    pub fn p_bind(&self, text: &str) -> Pattern {
        self.pattern(PatternKind::Bind(self.name(text)))
    }

    pub fn p_int(&self, value: u64) -> Pattern {
        self.pattern(PatternKind::Literal {
            value: Literal::Int { magnitude: value },
            negative: false,
        })
    }

    pub fn p_variant(
        &self,
        type_name: &str,
        variant: &str,
        fields: Option<Vec<FieldPattern>>,
    ) -> Pattern {
        self.pattern(PatternKind::Variant {
            type_name: self.name(type_name),
            variant: self.name(variant),
            fields: fields.map(|fields| FieldPatterns {
                fields,
                rest: false,
            }),
        })
    }

    pub fn p_record(&self, type_name: &str, fields: Vec<FieldPattern>, rest: bool) -> Pattern {
        self.pattern(PatternKind::Record {
            type_name: self.name(type_name),
            fields: FieldPatterns { fields, rest },
        })
    }

    pub fn fp(&self, name: &str, pattern: Option<Pattern>) -> FieldPattern {
        FieldPattern {
            name: self.name(name),
            pattern,
        }
    }

    pub fn p_or(&self, alternatives: Vec<Pattern>) -> Pattern {
        self.pattern(PatternKind::Or(alternatives))
    }

    pub fn p_as(&self, inner: Pattern, name: &str) -> Pattern {
        self.pattern(PatternKind::As {
            pattern: Box::new(inner),
            name: self.name(name),
        })
    }

    pub fn p_type(&self, name: &str) -> Pattern {
        self.pattern(PatternKind::Type(self.name(name)))
    }

    pub fn p_array(&self, items: Vec<Pattern>, rest: Option<&str>) -> Pattern {
        let position = items.len();
        self.pattern(PatternKind::Array {
            items,
            rest: rest.map(|rest| ArrayRest {
                position,
                name: Some(self.name(rest)),
                span: self.span(1),
            }),
        })
    }

    pub fn p_template(&self, parts: Vec<TemplatePart>) -> Pattern {
        let span = self.span(1);
        self.pattern(PatternKind::Template(Template { parts, span }))
    }

    pub fn placeholder(&self, name: &str) -> TemplatePart {
        TemplatePart::Placeholder(self.name(name))
    }

    pub fn let_(&self, name: &str, value: Expr) -> Stmt {
        self.let_pattern(self.p_bind(name), value)
    }

    pub fn let_pattern(&self, pattern: Pattern, value: Expr) -> Stmt {
        Stmt::Let(self.let_stmt(pattern, value))
    }

    pub fn let_stmt(&self, pattern: Pattern, value: Expr) -> LetStmt {
        LetStmt {
            pattern,
            value: Body::Expr(Box::new(value)),
            span: self.span(1),
        }
    }

    pub fn let_block(&self, name: &str, block: Block) -> Stmt {
        Stmt::Let(LetStmt {
            pattern: self.p_bind(name),
            value: Body::Block(block),
            span: self.span(1),
        })
    }

    pub fn ret(&self, value: Expr) -> Stmt {
        Stmt::Return {
            value,
            span: self.span(1),
        }
    }

    pub fn stmt(&self, value: Expr) -> Stmt {
        Stmt::Expr(value)
    }

    pub fn block(&self, statements: Vec<Stmt>) -> Block {
        Block {
            statements,
            span: self.span(1),
        }
    }

    pub fn with_clause(&self, handler: &str, args: Vec<Expr>) -> WithClause {
        WithClause {
            id: self.node(),
            marked_try: false,
            call: HandlerCall::Handler {
                name: self.name(handler),
                args,
            },
            for_capability: None,
            span: self.span(1),
        }
    }

    pub fn with_stmt(&self, handler: &str, args: Vec<Expr>) -> Stmt {
        Stmt::With(self.with_clause(handler, args))
    }

    pub fn with_block(&self, handler: &str, args: Vec<Expr>, body: Block) -> Expr {
        self.expr(ExprKind::With {
            clause: self.with_clause(handler, args),
            body,
        })
    }

    pub fn capability(&self, name: &str, tag: Option<&str>) -> CapabilityRef {
        CapabilityRef {
            name: self.name(name),
            tag: tag.map(|tag| self.name(tag)),
            span: self.span(1),
        }
    }

    pub fn param(&self, name: &str, ty: &str) -> Param {
        Param {
            binder: self.binder(name),
            ty: self.ty(ty),
        }
    }

    pub fn params(&self, params: &[(&str, &str)]) -> Vec<Param> {
        params
            .iter()
            .map(|(name, ty)| self.param(name, ty))
            .collect()
    }

    pub fn field_decl(&self, name: &str, ty: &str) -> FieldDecl {
        FieldDecl {
            name: self.name(name),
            ty: self.ty(ty),
        }
    }

    pub fn field_decls(&self, fields: &[(&str, &str)]) -> Vec<FieldDecl> {
        fields
            .iter()
            .map(|(name, ty)| self.field_decl(name, ty))
            .collect()
    }

    pub fn function(&self, name: &str, params: &[(&str, &str)], result: &str, body: Block) -> Item {
        Item::Function(self.function_decl(None, name, &[], params, result, Some(body)))
    }

    pub fn namespaced(
        &self,
        namespace: &str,
        name: &str,
        params: &[(&str, &str)],
        result: &str,
        body: Block,
    ) -> Item {
        Item::Function(self.function_decl(Some(namespace), name, &[], params, result, Some(body)))
    }

    pub fn bodiless(
        &self,
        namespace: Option<&str>,
        name: &str,
        params: &[(&str, &str)],
        result: &str,
    ) -> Item {
        Item::Function(self.function_decl(namespace, name, &[], params, result, None))
    }

    pub fn function_decl(
        &self,
        namespace: Option<&str>,
        name: &str,
        type_params: &[&str],
        params: &[(&str, &str)],
        result: &str,
        body: Option<Block>,
    ) -> FunctionDecl {
        FunctionDecl {
            lines: SignatureLines::default(),
            namespace: namespace.map(|namespace| self.name(namespace)),
            name: self.name(name),
            type_params: type_params.iter().map(|param| self.name(param)).collect(),
            params: self.params(params),
            result: self.ty(result),
            body,
            span: self.span(1),
        }
    }

    pub fn function_item_with_generic(&self) -> Item {
        Item::Function(self.function_decl(
            None,
            "first",
            &["T"],
            &[("items", "Array")],
            "T",
            Some(self.block(vec![self.ret(self.var("items"))])),
        ))
    }

    pub fn needing(&self, item: Item, capabilities: &[&str]) -> Item {
        let Item::Function(mut decl) = item else {
            panic!("needing takes a function")
        };
        decl.lines.needs = Some(
            capabilities
                .iter()
                .map(|capability| self.capability(capability, None))
                .collect(),
        );
        Item::Function(decl)
    }

    pub fn constant(&self, name: &str, value: Expr) -> Item {
        Item::Constant(ConstantDecl {
            name: self.name(name),
            value,
            span: self.span(1),
        })
    }

    pub fn type_decl(&self, name: &str, params: &[&str], body: Option<TypeBody>) -> Item {
        Item::Type(TypeDecl {
            opaque: false,
            name: self.name(name),
            params: params.iter().map(|param| self.name(param)).collect(),
            body,
            span: self.span(1),
        })
    }

    pub fn record_type(&self, name: &str, fields: &[(&str, &str)]) -> Item {
        self.type_decl(name, &[], Some(TypeBody::Record(self.field_decls(fields))))
    }

    pub fn sum_type(
        &self,
        name: &str,
        params: &[&str],
        variants: &[(&str, &[(&str, &str)])],
    ) -> Item {
        let variants = variants
            .iter()
            .map(|(variant, fields)| VariantDecl {
                name: self.name(variant),
                fields: if fields.is_empty() {
                    None
                } else {
                    Some(self.field_decls(fields))
                },
                span: self.span(1),
            })
            .collect();
        self.type_decl(name, params, Some(TypeBody::Sum(variants)))
    }

    pub fn opaque_type(&self, name: &str, params: &[&str]) -> Item {
        self.type_decl(name, params, None)
    }

    pub fn effect(&self, name: &str, operations: &[OperationSpec]) -> Item {
        let operations = operations
            .iter()
            .map(|(operation, params, result)| OperationDecl {
                fails: None,
                name: self.name(operation),
                type_params: Vec::new(),
                params: self.params(params),
                result: self.ty(result),
                span: self.span(1),
            })
            .collect();
        Item::Effect(EffectDecl {
            name: self.name(name),
            operations,
            span: self.span(1),
        })
    }

    pub fn operation_impl(&self, name: &str, params: &[&str], body: Block) -> OperationImpl {
        OperationImpl {
            name: self.name(name),
            params: params.iter().map(|param| self.binder(param)).collect(),
            body,
            span: self.span(1),
        }
    }

    pub fn handler(
        &self,
        name: &str,
        params: &[(&str, &str)],
        capability: &str,
        setup: Vec<LetStmt>,
        operations: Vec<OperationImpl>,
        cleanup: Option<Block>,
    ) -> Item {
        Item::Handler(HandlerDecl {
            lines: SignatureLines::default(),
            name: self.name(name),
            params: self.params(params),
            capability: self.name(capability),
            body: Some(HandlerBody {
                setup,
                operations,
                cleanup,
            }),
            span: self.span(1),
        })
    }

    pub fn native_handler(&self, name: &str, capability: &str) -> Item {
        Item::Handler(HandlerDecl {
            lines: SignatureLines::default(),
            name: self.name(name),
            params: Vec::new(),
            capability: self.name(capability),
            body: None,
            span: self.span(1),
        })
    }

    pub fn group(&self, name: &str, params: &[(&str, &str)], installs: Vec<WithClause>) -> Item {
        Item::HandlerGroup(HandlerGroupDecl {
            lines: SignatureLines::default(),
            name: self.name(name),
            params: self.params(params),
            installs,
            span: self.span(1),
        })
    }

    pub fn machine(
        &self,
        name: &str,
        params: &[(&str, &str)],
        initial: Option<Block>,
        states: Vec<StateDecl>,
    ) -> Item {
        Item::Machine(MachineDecl {
            needs: None,
            name: self.name(name),
            params: self.params(params),
            context: self.ty("Unit"),
            event: self.ty("Unit"),
            rejection: self.ty("Never"),
            initial,
            states,
            span: self.span(1),
        })
    }

    pub fn state(
        &self,
        kind: StateKind,
        name: &str,
        fields: &[(&str, &str)],
        items: Vec<StateItem>,
    ) -> StateDecl {
        StateDecl {
            kind,
            name: self.name(name),
            fields: self.field_decls(fields),
            items,
            span: self.span(1),
        }
    }

    pub fn on(&self, pattern: Pattern, guard: Option<Expr>, outcome: Expr) -> StateItem {
        StateItem::On(OnItem {
            pattern,
            guard,
            outcome,
            span: self.span(1),
        })
    }

    pub fn after(&self, duration: Expr, outcome: Expr) -> StateItem {
        StateItem::After(AfterItem {
            duration,
            outcome,
            span: self.span(1),
        })
    }

    pub fn work(&self, call: Expr, arms: Vec<Arm>) -> StateItem {
        StateItem::Work(WorkItem {
            call,
            arms,
            span: self.span(1),
        })
    }

    pub fn goto(&self, state: &str, fields: Option<Vec<FieldInit>>) -> Expr {
        self.expr(ExprKind::Transition(Transition {
            target: TransitionTarget::State {
                name: self.name(state),
                fields,
            },
            set: None,
            span: self.span(1),
        }))
    }

    pub fn stay(&self) -> Expr {
        self.expr(ExprKind::Transition(Transition {
            target: TransitionTarget::Stay(self.span(4)),
            set: None,
            span: self.span(1),
        }))
    }

    pub fn test(&self, name: &str, statements: Vec<TestStmt>) -> Item {
        Item::Test(TestDecl {
            integration: false,
            name: name.to_string(),
            name_span: self.span(name.len()),
            body: TestBody {
                statements,
                span: self.span(1),
            },
            span: self.span(1),
        })
    }

    pub fn suite(&self, name: &str, params: &[(&str, &str)], cases: Vec<SuiteCase>) -> Item {
        Item::Suite(SuiteDecl {
            needs: None,
            name: self.name(name),
            params: self.params(params),
            cases,
            span: self.span(1),
        })
    }

    pub fn case(&self, name: &str, statements: Vec<TestStmt>) -> SuiteCase {
        SuiteCase {
            name: name.to_string(),
            name_span: self.span(name.len()),
            body: TestBody {
                statements,
                span: self.span(1),
            },
            span: self.span(1),
        }
    }

    pub fn check(&self, suite: &str, args: Vec<Expr>) -> TestStmt {
        TestStmt::Check(CheckStmt {
            suite: self.name(suite),
            args: args.into_iter().map(CheckArg::Value).collect(),
            span: self.span(1),
        })
    }

    pub fn import_item(&self, name: &str, alias: Option<&str>) -> ImportItem {
        ImportItem {
            name: self.name(name),
            alias: alias.map(|alias| self.name(alias)),
        }
    }
}
