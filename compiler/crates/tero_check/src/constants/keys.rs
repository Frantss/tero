use std::collections::HashSet;
use tero_base::{Value, keys::KeyClasses};

use super::{failure::Outcome, ops};

#[derive(Default)]
pub(super) struct Keys {
    classes: KeyClasses,
    roots: HashSet<usize>,
    needs_comparison: bool,
}

impl Keys {
    pub(super) fn duplicate<'a>(
        &mut self,
        key: &Value,
        earlier: impl Iterator<Item = &'a Value>,
    ) -> Outcome<bool> {
        if !self.needs_comparison {
            if let Some(id) = self.classes.intern(key) {
                return Ok(!self.roots.insert(id) && self.classes.is_reflexive(id));
            }
            self.needs_comparison = true;
        }
        for other in earlier {
            if ops::equal(other, key)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
