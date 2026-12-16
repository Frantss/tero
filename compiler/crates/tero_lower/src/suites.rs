use tero_ast::{CheckArg, CheckStmt, Item};
use tero_base::{BuildMode, Origin};
use tero_core::{
    Expr as CoreExpr, Function, FunctionId, FunctionKind, InstanceKey, ScopeKind, SuiteCase,
    SuiteDef, SuiteId,
};
use tero_resolve::{DefId, DefKind, Res};

use crate::builder::BlockBuilder;
use crate::function::{FnLower, Step};
use crate::handlers::evidence_providers;
use crate::state::{Lowered, Lowering, Subst, Work, internal, unsupported};

pub fn queue_suites(l: &mut Lowering) -> Lowered<()> {
    if !matches!(l.input.mode, BuildMode::Tests { .. }) {
        return Ok(());
    }
    let input = l.input;
    for def in &input.resolved.defs {
        if def.kind != DefKind::Suite || input.sources.get(def.file).origin != Origin::User {
            continue;
        }
        let Item::Suite(decl) = l.item(def.id) else {
            return internal(format!("definition {} is not a suite", def.name));
        };
        let Some(signature) = input.typed.signatures.get(&def.id) else {
            return internal(format!("suite {} has no signature", def.name));
        };
        let subst = Subst::of(def.id, Vec::new());
        let mut params = Vec::new();
        for param in &signature.params {
            params.push(l.ty(*param, &subst)?);
        }
        let needs = l.capability_set(&signature.needs);
        let mut cases = Vec::new();
        for (index, case) in decl.cases.iter().enumerate() {
            let function = l.reserve_function(None);
            l.queue.push_back(Work::SuiteCase {
                id: function,
                def: def.id,
                case: index,
            });
            cases.push(SuiteCase {
                name: case.name.clone(),
                function,
            });
        }
        l.suite_ids.insert(def.id, SuiteId(l.suites.len() as u32));
        l.suites.push(SuiteDef {
            name: decl.name.text.clone(),
            params,
            needs,
            cases,
        });
    }
    Ok(())
}

pub fn lower_suite_case(l: &mut Lowering, id: FunctionId, def: DefId, index: usize) -> Lowered<()> {
    let Item::Suite(decl) = l.item(def) else {
        return internal(format!("definition {} is not a suite", l.def(def).name));
    };
    let case = &decl.cases[index];
    let Some(signature) = l.input.typed.signatures.get(&def) else {
        return internal(format!("suite {} has no signature", decl.name.text));
    };
    let file = l.input.sources.get(case.span.file);
    let (line, column) = file.line_col(case.span.start);
    let source = format!(
        "{}:{line}:{column} suite {} case {:?}",
        file.path, decl.name.text, case.name
    );
    let subst = Subst::of(def, Vec::new());
    let callbacks = signature
        .params
        .iter()
        .filter(|param| {
            matches!(
                l.input.typed.types.get(**param),
                tero_types::Ty::Function { .. }
            )
        })
        .count();
    let bits = vec![true; callbacks];
    let mut f = FnLower::new(l, def, id, source.clone(), subst.clone(), bits.clone());
    let needs = f.l.capability_set(&signature.needs);
    f.providers = evidence_providers(&needs);
    let params = f.declare_params(&decl.params, &signature.params, &subst)?;
    let result = f.l.unit_type();
    let failures: Vec<_> =
        f.l.input
            .typed
            .bodies
            .get(&def)
            .and_then(|facts| facts.cases.get(index))
            .map(|failures| failures.iter().copied().collect())
            .unwrap_or_default();
    let fails = f.l.failures_in_order(&failures, &subst)?;
    f.tail_failures = Some(fails.clone());
    let steps: Vec<Step> = case.body.statements.iter().map(Step::of).collect();
    let block = f.lower_steps(&steps, case.body.span, ScopeKind::Source, true, result)?;
    let locals = std::mem::take(&mut f.builder.locals);
    let function = Function {
        name: format!("suite {} case {:?}", decl.name.text, case.name),
        instance: InstanceKey {
            source,
            definition: None,
            type_args: Vec::new(),
            callback_suspends: bits,
        },
        kind: FunctionKind::SuiteCase,
        span: case.span,
        params,
        captures: Vec::new(),
        evidence: needs,
        result,
        fails,
        suspends: false,
        tail_group: None,
        locals,
        body: block,
    };
    l.functions[id.0 as usize] = Some(function);
    Ok(())
}

impl FnLower<'_, '_> {
    pub fn check_statement(&mut self, b: &mut BlockBuilder, check: &CheckStmt) -> Lowered<()> {
        let Some(Res::Def(def)) = self.l.input.resolved.res(check.suite.id) else {
            return internal(format!("the suite {} is not resolved", check.suite.text));
        };
        let Some(suite) = self.l.suite_ids.get(&def).copied() else {
            return unsupported("a `check` of a suite outside the project", Some(check.span));
        };
        let mut args = Vec::new();
        for argument in &check.args {
            match argument {
                CheckArg::Value(value) => args.push(self.expr(value, b)?),
                CheckArg::GeneratedRange { .. } | CheckArg::GeneratedType(_) => {
                    return unsupported("a generated argument of `check`", Some(check.span));
                }
            }
        }
        let Some(signature) = self.l.input.typed.signatures.get(&def) else {
            return internal(format!("suite {} has no signature", check.suite.text));
        };
        let mut evidence = Vec::new();
        for need in &signature.needs {
            let capability = self.l.capability(*need);
            evidence.push(self.provider(capability)?);
        }
        b.run(
            CoreExpr::Check {
                suite,
                args,
                evidence,
                span: check.span,
            },
            check.span,
        );
        Ok(())
    }
}
