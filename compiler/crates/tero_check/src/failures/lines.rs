use std::collections::BTreeSet;

use tero_ast::{Item, TypeExpr};
use tero_base::{Diagnostic, Diagnostics};
use tero_resolve::DefId;
use tero_types::TyId;

use super::walk::{Outcome, Site};
use crate::capabilities::{Ctx, FailureKind};

pub(super) fn compare(
    ctx: &Ctx,
    name: &str,
    declared: &[TyId],
    lines: &Option<Vec<TypeExpr>>,
    outcome: &Outcome,
    diagnostics: &mut Diagnostics,
) -> BTreeSet<TyId> {
    let sink = outcome.sites.as_slice();
    let spans: Vec<_> = lines.iter().flatten().map(|ty| ty.span).collect();
    let span_of = |index: usize| spans.get(index).or(spans.first()).copied();
    let mut valid: Vec<TyId> = Vec::new();
    for (index, ty) in declared.iter().enumerate() {
        match ctx.failure_kind(*ty) {
            FailureKind::NotSum => {
                if let Some(span) = span_of(index) {
                    diagnostics.push(Diagnostic::rule(
                        tero_rules::failures::r#type::ONLY_SUM,
                        span,
                        format!(
                            "`{}` is not a sum type, and a `fails` line lists only sum types",
                            ctx.type_name(*ty)
                        ),
                    ));
                }
            }
            FailureKind::Union => {}
            FailureKind::Sum | FailureKind::Param | FailureKind::Unknown => valid.push(*ty),
        }
    }
    let mut seen: Vec<TyId> = Vec::new();
    let mut missing: Vec<TyId> = Vec::new();
    let mut timed_out_unhandled = false;
    for site in sink {
        if !seen.contains(&site.ty) {
            seen.push(site.ty);
        }
        if !declared.contains(&site.ty) && !site.reported && !missing.contains(&site.ty) {
            missing.push(site.ty);
            if site.within {
                timed_out_unhandled = true;
                diagnostics.push(Diagnostic::rule(
                    tero_rules::tasks::within::CALLER,
                    site.span,
                    format!(
                        "`Tasks.within` fails with `TimedOut`: `{name}` handles it with `catch` or lists it in its `fails` line"
                    ),
                ));
                continue;
            }
            diagnostics.push(Diagnostic::rule(
                tero_rules::failures::fails::COMPLETE,
                site.span,
                format!(
                    "`{name}` can end with `{}`, which its `fails` line doesn't list",
                    ctx.type_name(site.ty)
                ),
            ));
        }
    }
    for (index, ty) in declared.iter().enumerate() {
        if outcome.exact
            && !timed_out_unhandled
            && valid.contains(ty)
            && !seen.contains(ty)
            && declared[..index].iter().all(|earlier| earlier != ty)
            && let Some(span) = span_of(index)
        {
            diagnostics.push(Diagnostic::rule(
                tero_rules::failures::fails::USED,
                span,
                format!(
                    "`{name}` lists `{}` but can't end with it",
                    ctx.type_name(*ty)
                ),
            ));
        }
    }
    seen.into_iter().collect()
}

pub(super) fn operation_failures(
    ctx: &Ctx,
    operation: DefId,
    sink: &[Site],
    diagnostics: &mut Diagnostics,
) {
    let declared = ctx
        .signature(operation)
        .map(|signature| signature.fails.as_slice())
        .unwrap_or_default();
    let mut seen: Vec<TyId> = Vec::new();
    for site in sink {
        if seen.contains(&site.ty) {
            continue;
        }
        if !site.reported {
            seen.push(site.ty);
        }
        if !declared.contains(&site.ty) && !site.reported {
            diagnostics.push(Diagnostic::rule(
                tero_rules::capabilities::handler::OPERATION_FAILS,
                site.span,
                format!(
                    "the operation `{}` can't fail with `{}`: its declaration lists no such failure",
                    ctx.def(operation).name,
                    ctx.type_name(site.ty)
                ),
            ));
        }
    }
}

pub(super) fn operation_lines(ctx: &Ctx, diagnostics: &mut Diagnostics) {
    for site in ctx.sites() {
        let Item::Effect(effect) = site.item else {
            continue;
        };
        let Some(effect_def) = site.def else { continue };
        for operation in &effect.operations {
            let Some(operation_def) = ctx.input.resolved.member(effect_def, &operation.name.text)
            else {
                continue;
            };
            let Some(signature) = ctx.signature(operation_def) else {
                continue;
            };
            for (index, ty) in signature.fails.iter().enumerate() {
                if ctx.failure_kind(*ty) != FailureKind::NotSum {
                    continue;
                }
                let spans: Vec<_> = operation.fails.iter().flatten().map(|ty| ty.span).collect();
                if let Some(span) = spans.get(index).or(spans.first()) {
                    diagnostics.push(Diagnostic::rule(
                        tero_rules::failures::r#type::ONLY_SUM,
                        *span,
                        format!(
                            "`{}` is not a sum type, and a `fails` line lists only sum types",
                            ctx.type_name(*ty)
                        ),
                    ));
                }
            }
        }
    }
}
