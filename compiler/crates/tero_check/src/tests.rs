use tero_ast::visit::{Visit, walk_test_body};
use tero_ast::{CheckArg, CheckStmt, Expr, ExprKind, Item, Stmt, TestBody, TestStmt};
use tero_base::{Diagnostic, Diagnostics, Pass, Span};
use tero_library::StdModule;
use tero_project::ModuleKind;
use tero_resolve::{DefId, DefKind, Res};
use tero_types::{Ty, TypedProgram};

use crate::CheckInput;
use crate::capabilities::{Child, Ctx, children, clause_arguments};

pub(crate) fn check(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    let ctx = Ctx::new(input, typed);
    let expect_failure = expect_failure(input);
    for file in input
        .program
        .files
        .iter()
        .filter(|file| input.is_user_file(file.file))
    {
        for item in &file.items {
            check_no_match(item, diagnostics);
            match item {
                Item::Test(test) => {
                    check_required(
                        &ctx,
                        expect_failure,
                        &test.body,
                        &test.name_span,
                        format!("the test \"{}\"", test.name),
                        diagnostics,
                    );
                }
                Item::Suite(suite) => {
                    for case in &suite.cases {
                        check_required(
                            &ctx,
                            expect_failure,
                            &case.body,
                            &case.name_span,
                            format!(
                                "the case \"{}\" of the suite {}",
                                case.name, suite.name.text
                            ),
                            diagnostics,
                        );
                    }
                }
                _ => {}
            }
        }
    }
    if let Some((span, message)) = first_unsupported(input, typed) {
        diagnostics.push(Diagnostic {
            message: message.to_string(),
            ..Diagnostic::not_implemented(Pass::Tests, span)
        });
    }
}

fn first_unsupported(input: &CheckInput, typed: &TypedProgram) -> Option<(Span, &'static str)> {
    let needs_evidence = |suite: DefId| {
        typed
            .signatures
            .get(&suite)
            .is_some_and(|signature| !signature.needs.is_empty())
    };
    let unsupported_check = |check: &CheckStmt| {
        if check
            .args
            .iter()
            .any(|argument| !matches!(argument, CheckArg::Value(_)))
        {
            return Some((
                check.span,
                "generated arguments of `check` are not implemented yet",
            ));
        }
        match input.resolved.res(check.suite.id) {
            Some(Res::Def(suite)) if needs_evidence(suite) => Some((
                check.span,
                "`check` of a suite with a `needs` line is not implemented yet",
            )),
            _ => None,
        }
    };
    let body_unsupported = |body: &TestBody| {
        body.statements
            .iter()
            .find_map(|statement| match statement {
                TestStmt::Check(check) => unsupported_check(check),
                TestStmt::Stmt(_) => None,
            })
    };
    input
        .program
        .files
        .iter()
        .filter(|file| input.is_user_file(file.file))
        .flat_map(|file| &file.items)
        .find_map(|item| match item {
            Item::Suite(suite) if suite.needs.as_ref().is_some_and(|needs| !needs.is_empty()) => {
                Some((
                    suite.name.span,
                    "a suite with a `needs` line is not implemented yet",
                ))
            }
            Item::Suite(suite) => suite
                .cases
                .iter()
                .find_map(|case| body_unsupported(&case.body)),
            Item::Test(test) => body_unsupported(&test.body),
            _ => None,
        })
}

fn expect_failure(input: &CheckInput) -> Option<DefId> {
    input
        .resolved
        .defs
        .iter()
        .find(|def| {
            def.kind == DefKind::Type
                && def.name == "ExpectFailure"
                && input.graph.module(def.module).kind == ModuleKind::Standard(StdModule::Test)
        })
        .map(|def| def.id)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Found {
    Check,
    Unknown,
    Nothing,
}

impl Found {
    fn or(self, other: impl FnOnce() -> Found) -> Found {
        match self {
            Found::Check => Found::Check,
            Found::Unknown => match other() {
                Found::Check => Found::Check,
                _ => Found::Unknown,
            },
            Found::Nothing => other(),
        }
    }
}

struct Checks<'c, 'a> {
    ctx: &'c Ctx<'a>,
    expect_failure: Option<DefId>,
}

impl Checks<'_, '_> {
    fn test_body(&self, body: &TestBody) -> Found {
        body.statements
            .iter()
            .fold(Found::Nothing, |found, statement| {
                found.or(|| match statement {
                    TestStmt::Check(_) => Found::Check,
                    TestStmt::Stmt(stmt) => self.stmt(stmt),
                })
            })
    }

    fn stmt(&self, stmt: &Stmt) -> Found {
        match stmt {
            Stmt::Let(binding) => self.body(&binding.value),
            Stmt::With(clause) => self.all(clause_arguments(clause)),
            Stmt::Return { value, .. } | Stmt::Fail { value, .. } | Stmt::Expr(value) => {
                self.expr(value)
            }
        }
    }

    fn body(&self, body: &tero_ast::Body) -> Found {
        match body {
            tero_ast::Body::Expr(expr) => self.expr(expr),
            tero_ast::Body::Block(block) => self.block(block),
        }
    }

    fn block(&self, block: &tero_ast::Block) -> Found {
        block
            .statements
            .iter()
            .fold(Found::Nothing, |found, stmt| found.or(|| self.stmt(stmt)))
    }

    fn all<'e>(&self, exprs: impl Iterator<Item = &'e Expr>) -> Found {
        exprs.fold(Found::Nothing, |found, expr| found.or(|| self.expr(expr)))
    }

    fn expr(&self, expr: &Expr) -> Found {
        if matches!(expr.kind, ExprKind::Function { .. }) {
            return Found::Nothing;
        }
        let own = match (&expr.kind, self.ctx.call(expr.id)) {
            (ExprKind::Call(_), Some(info)) => {
                let fails_with_expect_failure = info.fails.iter().any(|failure| {
                    matches!(
                        self.ctx.typed.types.get(*failure),
                        Ty::Named { def, .. } if Some(*def) == self.expect_failure
                    )
                });
                if fails_with_expect_failure {
                    Found::Check
                } else {
                    Found::Nothing
                }
            }
            (ExprKind::Call(_), None) => Found::Unknown,
            _ => Found::Nothing,
        };
        own.or(|| {
            children(expr)
                .into_iter()
                .fold(Found::Nothing, |found, child| {
                    found.or(|| match child {
                        Child::Expr(inner) => self.expr(inner),
                        Child::Body(body, _) => self.body(body),
                        Child::Block(block, _) => self.block(block),
                    })
                })
        })
    }
}

fn check_required(
    ctx: &Ctx,
    expect_failure: Option<DefId>,
    body: &TestBody,
    name_span: &Span,
    subject: String,
    diagnostics: &mut Diagnostics,
) {
    let checks = Checks {
        ctx,
        expect_failure,
    };
    if checks.test_body(body) == Found::Nothing {
        diagnostics.push(Diagnostic::rule(
            tero_rules::host::test::CHECK_REQUIRED,
            *name_span,
            format!("{subject} contains no check"),
        ));
    }
}

fn check_no_match(item: &Item, diagnostics: &mut Diagnostics) {
    match item {
        Item::Test(test) => {
            let mut visitor = NoMatch { diagnostics };
            walk_test_body(&mut visitor, &test.body);
        }
        Item::Suite(suite) => {
            for case in &suite.cases {
                let mut visitor = NoMatch { diagnostics };
                walk_test_body(&mut visitor, &case.body);
            }
        }
        _ => {}
    }
}

struct NoMatch<'a> {
    diagnostics: &'a mut Diagnostics,
}

impl Visit for NoMatch<'_> {
    fn expr(&mut self, expr: &Expr) {
        if matches!(expr.kind, ExprKind::Match(_)) {
            self.diagnostics.push(Diagnostic::rule(
                tero_rules::host::test::NO_MATCH,
                expr.span,
                "a test body can't contain `match`",
            ));
        }
    }
}

#[cfg(test)]
mod test_forms;
