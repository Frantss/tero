use tero_ast::visit::{Visit, walk_item};
use tero_ast::{Expr, ExprKind, Item, Stmt, WithClause};
use tero_base::{Diagnostic, Diagnostics};
use tero_library::{HostCapability, Intrinsic, StdModule};
use tero_project::ModuleKind;
use tero_resolve::{Def, DefKind};
use tero_types::{CallTarget, Ty, TypedProgram, WithSource};

use crate::CheckInput;
use crate::capabilities::Ctx;

pub(crate) const WASM_HOST: &[HostCapability] = &[
    HostCapability::Console,
    HostCapability::Clock,
    HostCapability::Tasks,
];

pub(crate) fn wasm_provides(host: HostCapability) -> bool {
    WASM_HOST.contains(&host)
}

pub(crate) fn check(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    let ctx = Ctx::new(input, typed);
    check_mains(&ctx, diagnostics);
    for site in ctx.sites() {
        let main = match site.item {
            Item::Function(_) => site.def.is_some_and(|def| ctx.is_main(ctx.def(def))),
            _ => false,
        };
        let entry = main || matches!(site.item, Item::Test(test) if test.integration);
        let mut installs = Installs {
            ctx: &ctx,
            diagnostics,
            entry,
            main,
        };
        if let Item::HandlerGroup(group) = site.item {
            for clause in &group.installs {
                installs.clause(clause);
            }
        }
        walk_item(&mut installs, site.item);
    }
}

fn check_mains(ctx: &Ctx, diagnostics: &mut Diagnostics) {
    let mains: Vec<&Def> = ctx
        .input
        .resolved
        .defs
        .iter()
        .filter(|def| ctx.is_main(def))
        .collect();
    match mains.split_first() {
        None => diagnostics.push(Diagnostic::rule(
            tero_rules::host::entry::COUNT,
            ctx.input.anchor(),
            "the program has no `fn main() -> ExitCode`",
        )),
        Some((first, rest)) => {
            for extra in rest {
                diagnostics.push(
                    Diagnostic::rule(
                        tero_rules::host::entry::COUNT,
                        extra.span,
                        "the program has more than one `main`",
                    )
                    .with_label(first.span, "the first `main` is here"),
                );
            }
        }
    }
    for main in mains {
        check_main_shape(ctx, main, diagnostics);
    }
}

fn check_main_shape(ctx: &Ctx, main: &Def, diagnostics: &mut Diagnostics) {
    let Some(Item::Function(function)) = ctx.item_of(main) else {
        return;
    };
    if !function.params.is_empty() || !function.type_params.is_empty() {
        diagnostics.push(Diagnostic::rule(
            tero_rules::host::entry::MAIN,
            function.name.span,
            "`main` takes no parameters",
        ));
    }
    if let (Some(signature), Some(builtins)) = (ctx.signature(main.id), ctx.typed.builtins) {
        let exit_code = matches!(
            ctx.typed.types.get(signature.result),
            Ty::Named { def, args } if *def == builtins.exit_code && args.is_empty()
        );
        let unknown = matches!(ctx.typed.types.get(signature.result), Ty::Error);
        if !exit_code && !unknown {
            diagnostics.push(Diagnostic::rule(
                tero_rules::host::entry::MAIN,
                function.result.span,
                "`main` gives `ExitCode`",
            ));
        }
    }
    if let Some(needs) = &function.lines.needs
        && let (Some(first), Some(last)) = (needs.first(), needs.last())
    {
        diagnostics.push(Diagnostic::rule(
            tero_rules::host::entry::SIGNATURE,
            first.span.to(last.span),
            "`main` has no `needs` line: it puts the host handlers in place itself",
        ));
    }
}

struct Installs<'c, 'a> {
    ctx: &'c Ctx<'a>,
    diagnostics: &'c mut Diagnostics,
    entry: bool,
    main: bool,
}

impl Installs<'_, '_> {
    fn clause(&mut self, clause: &WithClause) {
        let Some(info) = self.ctx.typed.withs.get(&clause.id) else {
            return;
        };
        let WithSource::Handler(handler) = info.source else {
            return;
        };
        let Some(Intrinsic::NativeHandler(host)) = self.ctx.def(handler).intrinsic else {
            return;
        };
        if !self.entry {
            self.diagnostics.push(Diagnostic::rule(
                tero_rules::host::entry::REAL_HANDLERS,
                clause.span,
                format!(
                    "`{}` is a host handler, and only `main` and integration tests can put one in place",
                    self.ctx.def(handler).name
                ),
            ));
        } else if !wasm_provides(host) {
            self.diagnostics.push(Diagnostic::rule(
                tero_rules::host::WASM,
                clause.span,
                format!(
                    "the host handler `{}` is not provided by a WebAssembly host",
                    self.ctx.def(handler).name
                ),
            ));
        }
    }

    fn serves_http(&self, expr: &Expr) -> bool {
        let Some(info) = self.ctx.call(expr.id) else {
            return false;
        };
        let CallTarget::Operation { operation, .. } = info.target else {
            return false;
        };
        let operation_def = self.ctx.def(operation);
        let DefKind::Operation { effect, .. } = operation_def.kind else {
            return false;
        };
        let effect_def = self.ctx.def(effect);
        let in_host_module = self.ctx.input.graph.modules.iter().any(|module| {
            module.id == effect_def.module && module.kind == ModuleKind::Standard(StdModule::Host)
        });
        in_host_module && effect_def.name == "Http" && operation_def.name == "serve"
    }
}

impl Visit for Installs<'_, '_> {
    fn stmt(&mut self, stmt: &Stmt) {
        if let Stmt::With(clause) = stmt {
            self.clause(clause);
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::With { clause, .. } => self.clause(clause),
            ExprKind::Call(_) if !self.main && self.serves_http(expr) => {
                self.diagnostics.push(Diagnostic::rule(
                    tero_rules::host::entry::SERVER_MAIN,
                    expr.span,
                    "`Http.serve` can only be called in the body of `main`",
                ));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
