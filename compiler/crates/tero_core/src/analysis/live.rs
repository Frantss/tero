use std::collections::{BTreeSet, HashSet};

use crate::LocalId;

#[derive(Default)]
pub(super) struct Live {
    locals: HashSet<LocalId>,
    continuations: BTreeSet<usize>,
}

impl Live {
    pub(super) fn save(&mut self, stack: &mut Vec<Live>) -> usize {
        let index = stack.len();
        stack.push(std::mem::take(self));
        index
    }

    pub(super) fn include(&mut self, stack: &[Live], index: usize) {
        if stack[index].locals.is_empty() || self.continuations.insert(index) {
            work!(ANALYSIS, 1 + stack[index].continuations.len());
            self.continuations.extend(&stack[index].continuations);
        }
    }

    pub(super) fn insert(&mut self, stack: &[Live], local: LocalId) -> bool {
        for &index in &self.continuations {
            work!(ANALYSIS, 1);
            if stack[index].locals.contains(&local) {
                return false;
            }
        }
        self.locals.insert(local)
    }

    pub(super) fn merge(&mut self, arm: Live) {
        work!(ANALYSIS, arm.locals.len() + arm.continuations.len());
        self.locals.extend(arm.locals);
        self.continuations.extend(arm.continuations);
    }

    pub(super) fn resume(&mut self, stack: &mut Vec<Live>) {
        let mut after = stack.pop().unwrap();
        if self.continuations.remove(&stack.len()) {
            work!(ANALYSIS, self.locals.len());
            after.locals.extend(self.locals.drain());
            self.locals = after.locals;
        }
    }
}
