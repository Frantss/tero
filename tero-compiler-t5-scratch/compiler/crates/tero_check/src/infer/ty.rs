use tero_base::Span;
use tero_resolve::DefId;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum T {
    Var(u32),
    Named(DefId, Vec<T>),
    Fun(Vec<T>, Box<T>),
    Param(DefId, u32),
    Union(Vec<T>),
    Final(DefId),
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VarOrigin {
    Generic,
    Empty,
    Variant,
    Lambda,
    Other,
}

#[derive(Debug, Default)]
pub(crate) struct Vars {
    slots: Vec<Option<T>>,
    origins: Vec<(VarOrigin, Span)>,
    trail: Vec<u32>,
}

impl Vars {
    pub(crate) fn fresh(&mut self, origin: VarOrigin, span: Span) -> T {
        self.slots.push(None);
        self.origins.push((origin, span));
        T::Var((self.slots.len() - 1) as u32)
    }

    fn rank(&self, var: u32) -> u8 {
        match self.origins[var as usize].0 {
            VarOrigin::Lambda => 4,
            VarOrigin::Generic => 3,
            VarOrigin::Variant => 2,
            VarOrigin::Empty => 1,
            VarOrigin::Other => 0,
        }
    }

    pub(crate) fn origin(&self, var: u32) -> (VarOrigin, Span) {
        self.origins[var as usize]
    }

    pub(crate) fn shallow(&self, ty: &T) -> T {
        let mut current = ty.clone();
        while let T::Var(var) = current {
            match &self.slots[var as usize] {
                Some(bound) => current = bound.clone(),
                None => return T::Var(var),
            }
        }
        current
    }

    pub(crate) fn deep(&self, ty: &T) -> T {
        match self.shallow(ty) {
            T::Named(def, args) => T::Named(def, args.iter().map(|arg| self.deep(arg)).collect()),
            T::Fun(params, result) => T::Fun(
                params.iter().map(|param| self.deep(param)).collect(),
                Box::new(self.deep(&result)),
            ),
            T::Union(members) => T::Union(members.iter().map(|member| self.deep(member)).collect()),
            other => other,
        }
    }

    pub(crate) fn snapshot(&self) -> usize {
        self.trail.len()
    }

    pub(crate) fn rollback(&mut self, mark: usize) {
        while self.trail.len() > mark {
            let var = self.trail.pop().expect("trail entry");
            self.slots[var as usize] = None;
        }
    }

    pub(crate) fn unresolved(&self, ty: &T, out: &mut Vec<u32>) {
        match self.shallow(ty) {
            T::Var(var) => {
                if !out.contains(&var) {
                    out.push(var);
                }
            }
            T::Named(_, args) | T::Union(args) => {
                for arg in &args {
                    self.unresolved(arg, out);
                }
            }
            T::Fun(params, result) => {
                for param in &params {
                    self.unresolved(param, out);
                }
                self.unresolved(&result, out);
            }
            _ => {}
        }
    }

    fn occurs(&self, var: u32, ty: &T) -> bool {
        match self.shallow(ty) {
            T::Var(other) => other == var,
            T::Named(_, args) | T::Union(args) => args.iter().any(|arg| self.occurs(var, arg)),
            T::Fun(params, result) => {
                params.iter().any(|param| self.occurs(var, param)) || self.occurs(var, &result)
            }
            _ => false,
        }
    }

    pub(crate) fn unify(&mut self, left: &T, right: &T) -> bool {
        let left = self.shallow(left);
        let right = self.shallow(right);
        match (&left, &right) {
            (T::Error, other) | (other, T::Error) => {
                self.poison(other);
                true
            }
            (T::Var(a), T::Var(b)) if a == b => true,
            (T::Var(a), T::Var(b)) => {
                let (keep, bind) = if self.rank(*a) > self.rank(*b) {
                    (*a, *b)
                } else {
                    (*b, *a)
                };
                self.slots[bind as usize] = Some(T::Var(keep));
                self.trail.push(bind);
                true
            }
            (T::Var(var), other) | (other, T::Var(var)) => {
                if self.occurs(*var, other) {
                    return false;
                }
                self.slots[*var as usize] = Some(other.clone());
                self.trail.push(*var);
                true
            }
            (T::Named(a, left_args), T::Named(b, right_args)) => {
                a == b
                    && left_args.len() == right_args.len()
                    && left_args
                        .iter()
                        .zip(right_args)
                        .all(|(x, y)| self.unify(x, y))
            }
            (T::Fun(left_params, left_result), T::Fun(right_params, right_result)) => {
                left_params.len() == right_params.len()
                    && left_params
                        .iter()
                        .zip(right_params)
                        .all(|(x, y)| self.unify(x, y))
                    && self.unify(left_result, right_result)
            }
            (T::Param(a, i), T::Param(b, j)) => a == b && i == j,
            (T::Union(left_members), T::Union(right_members)) => {
                left_members.len() == right_members.len()
                    && left_members
                        .iter()
                        .zip(right_members)
                        .all(|(x, y)| self.unify(x, y))
            }
            (T::Final(a), T::Final(b)) => a == b,
            _ => false,
        }
    }

    fn poison(&mut self, ty: &T) {
        match self.shallow(ty) {
            T::Var(var) => {
                self.slots[var as usize] = Some(T::Error);
                self.trail.push(var);
            }
            T::Named(_, args) | T::Union(args) => {
                for arg in &args {
                    self.poison(arg);
                }
            }
            T::Fun(params, result) => {
                for param in &params {
                    self.poison(param);
                }
                self.poison(&result);
            }
            _ => {}
        }
    }

    pub(crate) fn hint(&mut self, left: &T, right: &T) {
        let mark = self.snapshot();
        if !self.unify(left, right) {
            self.rollback(mark);
        }
    }
}
