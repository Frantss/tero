mod index;
#[cfg(test)]
pub(crate) mod oracle;
mod shape;
#[cfg(test)]
mod tests;
mod uses;

use tero_base::Diagnostics;
use tero_types::TypedProgram;

use crate::CheckInput;

pub(crate) use index::Ctx;

pub(crate) fn check(input: &CheckInput, typed: &mut TypedProgram, diagnostics: &mut Diagnostics) {
    let results = {
        let ctx = Ctx::new(input, typed);
        uses::analyse(&ctx, diagnostics)
    };
    for (def, uses) in results.bodies {
        typed.bodies.entry(def).or_default().uses = uses;
    }
    typed.function_values.extend(results.function_values);
}
