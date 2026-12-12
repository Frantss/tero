use crate::check::types::{EffectInstance, EffectSet, InferenceVariable, Type, TypeArgument};

#[derive(Debug, Clone, Default)]
pub struct Inference {
    next_variable: u32,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub next_variable: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mismatch {
    pub expected: Type,
    pub actual: Type,
}

impl Inference {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn fresh_variable(&mut self) -> InferenceVariable {
        let variable = InferenceVariable(self.next_variable);
        self.next_variable += 1;
        variable
    }

    pub fn fresh_type(&mut self) -> Type {
        Type::Variable(self.fresh_variable())
    }

    pub fn unify(&mut self, expected: &Type, actual: &Type) -> Result<(), Mismatch> {
        let _ = (expected, actual);
        todo!("unification; function types fit their effects with check::effects::rows::fit_effects")
    }

    pub fn unify_arguments(&mut self, expected: &[TypeArgument], actual: &[TypeArgument]) -> Result<(), Mismatch> {
        let _ = (expected, actual);
        todo!("unify type arguments pairwise")
    }

    pub fn bind_effects(&mut self, variable: InferenceVariable, set: EffectSet) {
        let _ = (variable, set);
        todo!("bind an effect row variable")
    }

    pub fn effects_binding(&self, variable: InferenceVariable) -> Option<EffectSet> {
        let _ = variable;
        todo!("current binding of an effect row variable")
    }

    pub fn resolve(&self, value: &Type) -> Type {
        let _ = value;
        todo!("apply the substitution")
    }

    pub fn resolve_effects(&self, set: &EffectSet) -> EffectSet {
        let _ = set;
        todo!("apply the substitution to an effect set, flattening bound row variables")
    }

    pub fn resolve_instance(&self, instance: &EffectInstance) -> EffectInstance {
        let _ = instance;
        todo!("apply the substitution to an effect instance")
    }

    pub fn snapshot(&self) -> Snapshot {
        todo!("capture the substitution")
    }

    pub fn rollback(&mut self, snapshot: Snapshot) {
        let _ = snapshot;
        todo!("restore the substitution")
    }
}
