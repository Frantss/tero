use tero_core::{Block, BlockEnd, Expr, Operand, ScopeKind};
use tero_types::DecisionPlan;

use crate::{BlockBuilder, FunctionBuilder, TypeMap};

pub(crate) fn lower_plan(
    function: &mut FunctionBuilder,
    types: &mut TypeMap,
    plan: &DecisionPlan,
    scrutinees: &[Operand],
    arm_body: &mut dyn FnMut(u32, &mut FunctionBuilder) -> Block,
) -> Expr {
    let _ = (function, types, plan, scrutinees, arm_body);
    let span = tero_base::Span::start_of(tero_base::FileId(0));
    Expr::Block(BlockBuilder::new(ScopeKind::Synthetic, span).finish(BlockEnd::Unreachable(span)))
}
