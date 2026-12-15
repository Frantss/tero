use tero_ast::visit::{Visit, walk_test_body};
use tero_ast::{Expr, ExprKind, Item};
use tero_base::{Diagnostic, Diagnostics, Pass};
use tero_types::TypedProgram;

use crate::{CheckInput, Construct};

pub(crate) fn check(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    let _ = typed;
    for file in input
        .program
        .files
        .iter()
        .filter(|file| input.is_user_file(file.file))
    {
        for item in &file.items {
            check_no_match(item, diagnostics);
        }
    }
    if input.user_program_has(|construct| {
        matches!(
            construct,
            Construct::Item(tero_ast::Item::Test(_) | tero_ast::Item::Suite(_))
        )
    }) {
        input.not_implemented(Pass::Tests, diagnostics);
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
