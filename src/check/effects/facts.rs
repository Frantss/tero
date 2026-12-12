use crate::resolve::{DefinitionId, DefinitionKind, ItemIndex, ParsedFile, ResolvedProgram};
use crate::span::Span;
use crate::syntax::ast;

pub(crate) struct CallSite<'a> {
    pub callee: &'a ast::Callee,
    pub spans: Vec<Span>,
    pub node: ast::NodeId,
    pub callable: Option<ast::NodeId>,
    pub in_lambda: bool,
    pub in_finally: bool,
}

pub(crate) struct ApplicationSite<'a> {
    pub file: &'a ParsedFile,
    pub application: &'a ast::HandlerApplication,
    pub callable: Option<ast::NodeId>,
    pub in_lambda: bool,
    pub in_finally: bool,
}

pub(crate) struct BlockSite<'a> {
    pub file: &'a ParsedFile,
    pub block: &'a ast::Block,
}

pub(crate) struct WithListSite<'a> {
    pub file: &'a ParsedFile,
    pub handlers: &'a [ast::HandlerApplication],
    pub span: Span,
}

pub(crate) struct GroupSite<'a> {
    pub file: &'a ParsedFile,
    pub group: &'a ast::HandlerGroupDeclaration,
}

#[derive(Default)]
pub(crate) struct Facts<'a> {
    pub applications: Vec<ApplicationSite<'a>>,
    pub blocks: Vec<BlockSite<'a>>,
    pub with_lists: Vec<WithListSite<'a>>,
    pub groups: Vec<GroupSite<'a>>,
    pub calls: Vec<CallSite<'a>>,
}

struct Collector<'a> {
    facts: Facts<'a>,
    callable: Option<ast::NodeId>,
    in_lambda: bool,
    in_finally: bool,
}

pub(crate) fn collect(program: &ResolvedProgram) -> Facts<'_> {
    let mut collector = Collector {
        facts: Facts::default(),
        callable: None,
        in_lambda: false,
        in_finally: false,
    };
    for file in &program.files {
        for item in &file.ast.items {
            collector.item(file, item);
        }
    }
    collector.facts
}

impl<'a> Collector<'a> {
    fn item(&mut self, file: &'a ParsedFile, item: &'a ast::Item) {
        match item {
            ast::Item::Function(declaration) => {
                if let Some(body) = &declaration.body {
                    self.enter(declaration.id);
                    self.block(file, body);
                    self.leave();
                }
            }
            ast::Item::Handler(declaration) => {
                if let Some(body) = &declaration.body {
                    self.enter(declaration.id);
                    for statement in &body.setup {
                        self.expression(file, &statement.value);
                    }
                    for operation in &body.operations {
                        self.block(file, &operation.body);
                    }
                    if let Some(finally) = &body.finally {
                        self.in_finally = true;
                        self.block(file, &finally.body);
                        self.in_finally = false;
                    }
                    self.leave();
                }
            }
            ast::Item::HandlerGroup(group) => self.facts.groups.push(GroupSite { file, group }),
            ast::Item::Machine(declaration) => {
                self.enter(declaration.id);
                self.block(file, &declaration.initial.body);
                self.block(file, &declaration.transition.body);
                self.leave();
            }
            _ => {}
        }
    }

    fn enter(&mut self, callable: ast::NodeId) {
        self.callable = Some(callable);
        self.in_lambda = false;
        self.in_finally = false;
    }

    fn leave(&mut self) {
        self.callable = None;
        self.in_lambda = false;
        self.in_finally = false;
    }

    fn block(&mut self, file: &'a ParsedFile, block: &'a ast::Block) {
        self.facts.blocks.push(BlockSite { file, block });
        for statement in &block.statements {
            match statement {
                ast::Statement::Let(statement) => self.expression(file, &statement.value),
                ast::Statement::With(statement) => {
                    self.facts.applications.push(ApplicationSite {
                        file,
                        application: &statement.handler,
                        callable: self.callable,
                        in_lambda: self.in_lambda,
                        in_finally: self.in_finally,
                    });
                    self.application(file, &statement.handler);
                }
                ast::Statement::Return(statement) => self.expression(file, &statement.value),
                ast::Statement::Expression(statement) => {
                    self.expression(file, &statement.expression)
                }
            }
        }
    }

    fn application(&mut self, file: &'a ParsedFile, application: &'a ast::HandlerApplication) {
        for argument in &application.arguments {
            self.expression(file, argument);
        }
    }

    fn body(&mut self, file: &'a ParsedFile, body: &'a ast::Body) {
        match body {
            ast::Body::Expression(expression) => self.expression(file, expression),
            ast::Body::Block(block) => self.block(file, block),
        }
    }

    fn expression(&mut self, file: &'a ParsedFile, expression: &'a ast::Expression) {
        match &expression.kind {
            ast::ExpressionKind::Integer(_)
            | ast::ExpressionKind::Float(_)
            | ast::ExpressionKind::Decimal(_)
            | ast::ExpressionKind::Boolean(_)
            | ast::ExpressionKind::Unit
            | ast::ExpressionKind::Name(_)
            | ast::ExpressionKind::Constructor(_)
            | ast::ExpressionKind::Qualified { .. } => {}
            ast::ExpressionKind::String(parts) => {
                for part in parts {
                    if let ast::StringPart::Interpolation(value) = part {
                        self.expression(file, value);
                    }
                }
            }
            ast::ExpressionKind::Field { record, .. } => self.expression(file, record),
            ast::ExpressionKind::Call { callee, arguments } => {
                let spans = match callee {
                    ast::Callee::Qualified { name, .. } => vec![expression.span, name.span],
                    _ => vec![expression.span],
                };
                self.facts.calls.push(CallSite {
                    callee,
                    spans,
                    node: expression.id,
                    callable: self.callable,
                    in_lambda: self.in_lambda,
                    in_finally: self.in_finally,
                });
                for argument in arguments {
                    self.expression(file, argument);
                }
            }
            ast::ExpressionKind::Record { fields, .. } => {
                for field in fields {
                    match field {
                        ast::FieldInitializer::Field { value, .. } => self.expression(file, value),
                        ast::FieldInitializer::Spread(value) => self.expression(file, value),
                    }
                }
            }
            ast::ExpressionKind::Array(elements) | ast::ExpressionKind::Set(elements) => {
                for element in elements {
                    match element {
                        ast::Element::Item(value) | ast::Element::Spread(value) => {
                            self.expression(file, value)
                        }
                    }
                }
            }
            ast::ExpressionKind::Map(elements) => {
                for element in elements {
                    match element {
                        ast::MapElement::Entry { key, value } => {
                            self.expression(file, key);
                            self.expression(file, value);
                        }
                        ast::MapElement::Spread(value) => self.expression(file, value),
                    }
                }
            }
            ast::ExpressionKind::Unary { operand, .. } => self.expression(file, operand),
            ast::ExpressionKind::Binary { left, right, .. } => {
                self.expression(file, left);
                self.expression(file, right);
            }
            ast::ExpressionKind::Pipe { head, steps } => {
                self.expression(file, head);
                for step in steps {
                    let spans = match &step.callee {
                        ast::Callee::Qualified { name, .. } => vec![step.span, name.span],
                        _ => vec![step.span],
                    };
                    self.facts.calls.push(CallSite {
                        callee: &step.callee,
                        spans,
                        node: step.id,
                        callable: self.callable,
                        in_lambda: self.in_lambda,
                        in_finally: self.in_finally,
                    });
                    for argument in &step.arguments {
                        self.expression(file, argument);
                    }
                }
            }
            ast::ExpressionKind::Lambda(lambda) => {
                let in_lambda = self.in_lambda;
                let in_finally = self.in_finally;
                self.in_lambda = true;
                self.in_finally = false;
                self.body(file, &lambda.body);
                self.in_lambda = in_lambda;
                self.in_finally = in_finally;
            }
            ast::ExpressionKind::Match { scrutinees, arms } => {
                for scrutinee in scrutinees {
                    self.expression(file, scrutinee);
                }
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.expression(file, guard);
                    }
                    self.body(file, &arm.body);
                }
            }
            ast::ExpressionKind::With { handlers, body } => {
                self.facts.with_lists.push(WithListSite {
                    file,
                    handlers,
                    span: expression.span,
                });
                for handler in handlers {
                    self.facts.applications.push(ApplicationSite {
                        file,
                        application: handler,
                        callable: self.callable,
                        in_lambda: self.in_lambda,
                        in_finally: self.in_finally,
                    });
                    self.application(file, handler);
                }
                self.block(file, body);
            }
            ast::ExpressionKind::Abort(value) => self.expression(file, value),
            ast::ExpressionKind::Then { state, action } => {
                self.expression(file, state);
                self.expression(file, action);
            }
        }
    }
}

fn definition_item(
    program: &ResolvedProgram,
    definition: DefinitionId,
) -> Option<(&ParsedFile, &ast::Item)> {
    let index = match program.definition(definition).kind {
        DefinitionKind::Type(index)
        | DefinitionKind::TypeAlias(index)
        | DefinitionKind::Effect(index)
        | DefinitionKind::Function { item: index, .. }
        | DefinitionKind::Handler(index)
        | DefinitionKind::HandlerGroup(index)
        | DefinitionKind::Machine(index) => index,
        _ => return None,
    };
    Some((program.file(index.file), program.item(index)))
}

pub(crate) fn function(
    program: &ResolvedProgram,
    definition: DefinitionId,
) -> Option<(&ParsedFile, &ast::FunctionDeclaration)> {
    match definition_item(program, definition)? {
        (file, ast::Item::Function(declaration)) => Some((file, declaration)),
        _ => None,
    }
}

pub(crate) fn handler(
    program: &ResolvedProgram,
    definition: DefinitionId,
) -> Option<(&ParsedFile, &ast::HandlerDeclaration)> {
    match definition_item(program, definition)? {
        (file, ast::Item::Handler(declaration)) => Some((file, declaration)),
        _ => None,
    }
}

pub(crate) fn machine(
    program: &ResolvedProgram,
    definition: DefinitionId,
) -> Option<(&ParsedFile, &ast::MachineDeclaration)> {
    match definition_item(program, definition)? {
        (file, ast::Item::Machine(declaration)) => Some((file, declaration)),
        _ => None,
    }
}

pub(crate) fn handler_group(
    program: &ResolvedProgram,
    definition: DefinitionId,
) -> Option<(&ParsedFile, &ast::HandlerGroupDeclaration)> {
    match definition_item(program, definition)? {
        (file, ast::Item::HandlerGroup(declaration)) => Some((file, declaration)),
        _ => None,
    }
}

pub(crate) fn definition_for_item(
    program: &ResolvedProgram,
    index: ItemIndex,
) -> Option<DefinitionId> {
    program.definitions.iter().find_map(|definition| {
        let item = match definition.kind {
            DefinitionKind::Type(item)
            | DefinitionKind::TypeAlias(item)
            | DefinitionKind::Effect(item)
            | DefinitionKind::Function { item, .. }
            | DefinitionKind::Handler(item)
            | DefinitionKind::HandlerGroup(item)
            | DefinitionKind::Machine(item) => item,
            _ => return None,
        };
        (item == index).then_some(definition.id)
    })
}

pub(crate) fn definition_for_declaration(
    program: &ResolvedProgram,
    node: ast::NodeId,
) -> Option<DefinitionId> {
    program.definitions.iter().find_map(|definition| {
        let index = match definition.kind {
            DefinitionKind::Function { item, .. } => item,
            DefinitionKind::Handler(item) | DefinitionKind::Machine(item) => item,
            _ => return None,
        };
        let declaration = match program.item(index) {
            ast::Item::Function(declaration) => declaration.id,
            ast::Item::Handler(declaration) => declaration.id,
            ast::Item::Machine(declaration) => declaration.id,
            _ => return None,
        };
        (declaration == node).then_some(definition.id)
    })
}

pub(crate) fn span_text(program: &ResolvedProgram, span: Span) -> String {
    program
        .sources
        .file(span.file)
        .text
        .get(span.start..span.end)
        .map(str::to_string)
        .unwrap_or_default()
}

pub(crate) fn expression_text(program: &ResolvedProgram, expression: &ast::Expression) -> String {
    span_text(program, expression.span)
}

pub(crate) fn application_arguments_text(
    program: &ResolvedProgram,
    application: &ast::HandlerApplication,
) -> String {
    application
        .arguments
        .iter()
        .map(|argument| expression_text(program, argument))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn statement_span(statement: &ast::Statement) -> Span {
    match statement {
        ast::Statement::Let(statement) => statement.span,
        ast::Statement::With(statement) => statement.span,
        ast::Statement::Return(statement) => statement.span,
        ast::Statement::Expression(statement) => statement.span,
    }
}
