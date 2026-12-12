use crate::check::infer::Inference;
use crate::check::program::Environment;
use crate::check::types::{EffectInstance, EffectSet, TypeArgument};
use crate::diagnostic::Diagnostic;
use crate::resolve::{DefinitionId, ResolvedProgram};
use crate::span::Span;
use crate::syntax::ast::NodeId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeOwner {
    Function(DefinitionId),
    Lambda(NodeId),
    HandlerSetup(DefinitionId),
    HandlerOperation { handler: DefinitionId, operation: NodeId },
    HandlerFinally(DefinitionId),
    MachineOperation { machine: DefinitionId, operation: NodeId },
}

#[derive(Debug, Clone)]
pub struct EffectScope {
    pub owner: ScopeOwner,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EffectOutcome {
    pub diagnostics: Vec<Diagnostic>,
    pub inferred: EffectSet,
    pub provider_uses: Vec<(NodeId, Vec<Span>)>,
}

impl EffectScope {
    pub fn new(owner: ScopeOwner, needs: EffectSet) -> Self {
        let _ = needs;
        todo!("{owner:?}: a scope whose outermost providers are needs")
    }

    pub fn for_lambda(lambda: NodeId, enclosing: &EffectScope) -> Self {
        let _ = (lambda, enclosing);
        todo!("a lambda scope: enclosing instances are candidates for selection, uses become the lambda's inferred effects")
    }

    pub fn enter_block(&mut self) {
        todo!("open a block level for line-form providers")
    }

    pub fn leave_block(&mut self) {
        todo!("close the innermost block level and its providers")
    }

    pub fn provide(&mut self, application: NodeId, provided: EffectInstance, handler_needs: EffectSet, span: Span) {
        let _ = (application, provided, handler_needs, span);
        todo!("require handler_needs here, then make provided available to the rest of the block")
    }

    pub fn available(&self, inference: &Inference) -> Option<Vec<EffectInstance>> {
        let _ = inference;
        todo!("instances available now, or None when an effect variable is in scope")
    }

    pub fn require(&mut self, site: NodeId, needs: EffectSet, span: Span) {
        let _ = (site, needs, span);
        todo!("record that the code at site uses needs")
    }

    pub fn select_operation(
        &mut self,
        inference: &mut Inference,
        effect: DefinitionId,
        candidate: Vec<TypeArgument>,
        explicit: bool,
        span: Span,
    ) -> Result<EffectInstance, Diagnostic> {
        let _ = (inference, effect, candidate, explicit, span);
        todo!("pick the effect instance an operation call goes to")
    }

    pub fn finish(self, program: &ResolvedProgram, environment: &Environment, inference: &Inference) -> EffectOutcome {
        let _ = (program, environment, inference);
        todo!("resolve recorded uses: missing effects, unused providers, inferred lambda effects")
    }
}
