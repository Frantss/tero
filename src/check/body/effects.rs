use std::collections::HashMap;

use crate::check::effects::{EffectScope, ScopeOwner};
use crate::check::infer::Inference;
use crate::check::program::Environment;
use crate::check::types::{EffectInstance, EffectSet, TypeArgument};
use crate::diagnostic::Diagnostic;
use crate::resolve::{DefinitionId, ResolvedProgram};
use crate::span::Span;
use crate::syntax::ast::NodeId;

struct Frame {
    owner: ScopeOwner,
    needs: EffectSet,
    scope: Option<EffectScope>,
    depth: usize,
    used: bool,
    lambda: Option<NodeId>,
    parent: Option<usize>,
}

#[derive(Debug, Default)]
pub struct Finished {
    pub diagnostics: Vec<Diagnostic>,
    pub provider_uses: HashMap<NodeId, Vec<Span>>,
    pub lambda_effects: Vec<(NodeId, EffectSet)>,
}

pub struct BodyEffects {
    frames: Vec<Frame>,
    current: Option<usize>,
    enabled: bool,
}

impl Default for BodyEffects {
    fn default() -> Self {
        Self {
            frames: Vec::new(),
            current: None,
            enabled: true,
        }
    }
}

impl BodyEffects {
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }
    pub fn add_callable(&mut self, owner: ScopeOwner, needs: EffectSet) {
        self.frames.push(Frame {
            owner,
            needs,
            scope: None,
            depth: 0,
            used: false,
            lambda: None,
            parent: None,
        });
        self.current = Some(self.frames.len() - 1);
    }

    pub fn enter_lambda(&mut self, lambda: NodeId) {
        let parent = self.current;
        self.frames.push(Frame {
            owner: ScopeOwner::Lambda(lambda),
            needs: EffectSet::default(),
            scope: None,
            depth: 0,
            used: false,
            lambda: Some(lambda),
            parent,
        });
        self.current = Some(self.frames.len() - 1);
    }

    pub fn leave_lambda(&mut self) {
        if let Some(current) = self.current {
            self.current = self.frames[current].parent;
        }
    }

    pub fn enter_block(&mut self) {
        let Some(current) = self.current else {
            return;
        };
        self.frames[current].depth += 1;
        if let Some(scope) = &mut self.frames[current].scope {
            scope.enter_block();
        }
    }

    pub fn leave_block(&mut self) {
        let Some(current) = self.current else {
            return;
        };
        let frame = &mut self.frames[current];
        if frame.depth > 0 {
            frame.depth -= 1;
        }
        if let Some(scope) = &mut frame.scope {
            scope.leave_block();
        }
    }

    pub fn require(&mut self, site: NodeId, needs: &EffectSet, span: Span) {
        if needs.is_empty() {
            return;
        }
        let Some(current) = self.current else {
            return;
        };
        self.frames[current].used = true;
        if !self.enabled {
            return;
        }
        self.ensure(current);
        if let Some(scope) = &mut self.frames[current].scope {
            scope.require(site, needs.clone(), span);
        }
    }

    pub fn provide(
        &mut self,
        application: NodeId,
        provided: EffectInstance,
        needs: EffectSet,
        span: Span,
    ) {
        let Some(current) = self.current else {
            return;
        };
        self.frames[current].used = true;
        if !self.enabled {
            return;
        }
        self.ensure(current);
        if let Some(scope) = &mut self.frames[current].scope {
            scope.provide(application, provided, needs, span);
        }
    }

    pub fn available(&self, inference: &Inference) -> Option<Vec<EffectInstance>> {
        if !self.enabled {
            return Some(Vec::new());
        }
        let Some(current) = self.current else {
            return Some(Vec::new());
        };
        match &self.frames[current].scope {
            Some(scope) => scope.available(inference),
            None => {
                let mut index = Some(current);
                while let Some(frame) = index {
                    if !self.frames[frame].needs.variables.is_empty() {
                        return None;
                    }
                    index = self.frames[frame].parent;
                }
                Some(Vec::new())
            }
        }
    }

    pub fn select_operation(
        &mut self,
        inference: &mut Inference,
        effect: DefinitionId,
        candidate: Vec<TypeArgument>,
        explicit: bool,
        span: Span,
    ) -> Result<EffectInstance, Diagnostic> {
        if !self.enabled {
            return Ok(EffectInstance {
                effect,
                arguments: candidate,
            });
        }
        let Some(current) = self.current else {
            return Err(Diagnostic::new(
                "an operation is not available here".to_string(),
                span,
            ));
        };
        self.ensure(current);
        self.frames[current].used = true;
        if let Some(scope) = &mut self.frames[current].scope {
            scope.select_operation(inference, effect, candidate, explicit, span)
        } else {
            Err(Diagnostic::new(
                "an operation is not available here".to_string(),
                span,
            ))
        }
    }

    pub fn current_used(&self) -> bool {
        self.current
            .and_then(|current| self.frames.get(current))
            .is_some_and(|frame| frame.used)
    }

    pub fn finish(
        mut self,
        program: &ResolvedProgram,
        environment: &Environment,
        inference: &Inference,
    ) -> Finished {
        let mut finished = Finished::default();
        let enabled = self.enabled;
        while let Some(frame) = self.frames.pop() {
            let lambda = frame.lambda;
            if !enabled {
                if let Some(lambda) = lambda {
                    finished.lambda_effects.push((lambda, EffectSet::default()));
                }
                continue;
            }
            let Some(scope) = frame.scope else {
                if let Some(lambda) = lambda {
                    finished.lambda_effects.push((lambda, EffectSet::default()));
                }
                continue;
            };
            let outcome = scope.finish(program, environment, inference);
            finished.diagnostics.extend(outcome.diagnostics);
            for (application, spans) in outcome.provider_uses {
                finished
                    .provider_uses
                    .entry(application)
                    .or_default()
                    .extend(spans);
            }
            if let Some(lambda) = lambda {
                finished.lambda_effects.push((lambda, outcome.inferred));
            }
        }
        finished
    }

    fn ensure(&mut self, index: usize) {
        if self
            .frames
            .get(index)
            .is_none_or(|frame| frame.scope.is_some())
        {
            return;
        }
        let (owner, needs, depth, lambda, parent) = {
            let frame = &self.frames[index];
            (
                frame.owner,
                frame.needs.clone(),
                frame.depth,
                frame.lambda,
                frame.parent,
            )
        };
        let mut created = match parent {
            Some(parent) => {
                self.ensure(parent);
                let enclosing = self.frames[parent]
                    .scope
                    .as_ref()
                    .expect("an enclosing scope exists once it is ensured");
                EffectScope::for_lambda(lambda.expect("only lambdas have a parent"), enclosing)
            }
            None => EffectScope::new(owner, needs),
        };
        for _ in 0..depth {
            created.enter_block();
        }
        self.frames[index].scope = Some(created);
    }
}
