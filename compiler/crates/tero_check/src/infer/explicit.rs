use tero_ast::TypeExpr;
use tero_base::Span;

use super::mismatch::Ctx;
use super::{Checker, T};

#[derive(Debug)]
pub(crate) struct PendingExplicit {
    vars: Vec<T>,
    written: Vec<T>,
    forced: bool,
}

/// The type arguments a program writes at one site, set against the ones inference finds there.
pub(crate) struct Settle {
    vars: Vec<T>,
    written: Vec<T>,
    span: Span,
    malformed: bool,
}

impl Settle {
    pub(crate) fn new(vars: Vec<T>, written: Vec<T>, args: &[TypeExpr], malformed: bool) -> Self {
        let span = args[0].span.to(args[args.len() - 1].span);
        Self {
            vars,
            written,
            span,
            malformed,
        }
    }
}

impl Checker<'_> {
    pub(crate) fn written_arguments(
        &mut self,
        type_args: &[TypeExpr],
        vars: &[T],
        name: &str,
        span: Span,
    ) -> Option<Settle> {
        if type_args.is_empty() {
            return None;
        }
        let mut written: Vec<T> = type_args
            .iter()
            .map(|arg| {
                let ty = self.convert_type(arg);
                self.t_from_ty(ty, None)
            })
            .collect();
        let malformed = written.len() != vars.len();
        if malformed {
            self.report(
                tero_rules::types::generic::args::COMPLETE,
                span,
                format!("`{name}` takes {} type argument(s)", vars.len()),
            );
            written.truncate(vars.len());
            while written.len() < vars.len() {
                written.push(T::Error);
            }
        }
        Some(Settle::new(vars.to_vec(), written, type_args, malformed))
    }

    pub(crate) fn begin_explicit(&mut self, settle: Option<&Settle>) {
        let Some(settle) = settle else { return };
        crate::work::work!(EXPLICIT);
        self.body.explicit.push(PendingExplicit {
            vars: settle.vars.clone(),
            written: settle.written.clone(),
            forced: false,
        });
    }

    /// A site with no function value reads nothing between its start and its end.
    pub(crate) fn settle_explicit(&mut self, settle: Option<&Settle>) {
        self.begin_explicit(settle);
        self.end_explicit(settle);
    }

    /// [types.generic.explicit]: a site that writes type arguments is inferred as if it had left
    /// them out. Its type arguments stay open while its values and its function values are read,
    /// each from the context it is written in and its own body. A function value that needs a
    /// type nothing else gives takes it from the written argument ([Self::force_explicit]), and
    /// then the written arguments are needed. When the site has been read and every argument is
    /// fixed without them, they are redundant. A later use never counts.
    pub(crate) fn end_explicit(&mut self, settle: Option<&Settle>) {
        let Some(settle) = settle else { return };
        crate::work::work!(EXPLICIT);
        let Some(pending) = self.body.explicit.pop() else {
            return;
        };
        if !pending.forced && !settle.malformed && !settle.vars.is_empty() {
            let mut open = Vec::new();
            for var in &settle.vars {
                self.vars.unresolved(var, &mut open);
            }
            let poisoned = settle.vars.iter().any(|var| self.has_error(var));
            let mark = self.vars.snapshot();
            let agrees = settle
                .vars
                .iter()
                .zip(&settle.written)
                .all(|(var, written)| self.vars.unify(written, var));
            self.vars.rollback(mark);
            if open.is_empty() && !poisoned && agrees {
                self.report(
                    tero_rules::types::generic::EXPLICIT,
                    settle.span,
                    "inference already finds these type arguments from where this is written: leave them out",
                );
            }
        }
        for (var, written) in settle.vars.iter().zip(&settle.written) {
            self.expect(settle.span, written, var, Ctx::Default, None);
        }
    }

    /// Where reading a function value needs the type of an open variable that belongs to a site
    /// with written type arguments, the written argument gives it. Nothing else could, because
    /// inference does not look ahead.
    pub(crate) fn force_explicit(&mut self, ty: &T) -> bool {
        let T::Var(var) = self.vars.shallow(ty) else {
            return false;
        };
        for site in (0..self.body.explicit.len()).rev() {
            crate::work::work!(EXPLICIT);
            for index in 0..self.body.explicit[site].vars.len() {
                let open = self.body.explicit[site].vars[index].clone();
                if self.vars.shallow(&open) == T::Var(var) {
                    let written = self.body.explicit[site].written[index].clone();
                    self.vars.unify(&open, &written);
                    self.body.explicit[site].forced = true;
                    return true;
                }
            }
        }
        false
    }

    fn has_error(&self, ty: &T) -> bool {
        crate::work::work!(EXPLICIT);
        match self.vars.shallow(ty) {
            T::Error => true,
            T::Named(_, args) | T::Union(args) => args.iter().any(|arg| self.has_error(arg)),
            T::Fun(params, result) => {
                params.iter().any(|param| self.has_error(param)) || self.has_error(&result)
            }
            _ => false,
        }
    }
}
