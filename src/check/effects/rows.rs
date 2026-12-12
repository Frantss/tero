use crate::check::infer::{Inference, Mismatch};
use crate::check::types::EffectSet;

pub fn fit_effects(inference: &mut Inference, expected: &EffectSet, actual: &EffectSet) -> Result<(), Mismatch> {
    let _ = (inference, expected, actual);
    todo!("every effect of actual fits expected; expected's row variable takes the rest")
}
