mod declarations;
mod facts;
mod instances;
mod naming;
mod order;
pub mod rows;
mod scope;
mod signatures;
#[cfg(test)]
mod test_support;

pub use declarations::{check_declarations, check_instantiations};
pub use order::check_with_groups;
pub use scope::{EffectOutcome, EffectScope, ScopeOwner, SelectionFailure};
