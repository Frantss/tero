use super::*;

#[derive(Default)]
pub(super) struct Demand {
    edges: Vec<Vec<usize>>,
    pending: Vec<usize>,
}

impl Demand {
    fn node(&mut self) -> usize {
        let id = self.edges.len();
        self.edges.push(Vec::new());
        id
    }

    pub(super) fn either(&mut self, left: usize, right: usize) -> usize {
        if left == right {
            return left;
        }
        let id = self.node();
        self.edges[left].push(id);
        self.edges[right].push(id);
        id
    }

    fn solve(mut self) -> Vec<bool> {
        let mut owned = vec![false; self.edges.len()];
        while let Some(i) = self.pending.pop() {
            work!(ANALYSIS, 1);
            if !std::mem::replace(&mut owned[i], true) {
                self.pending.extend(&self.edges[i]);
            }
        }
        owned
    }
}

pub(super) fn assign(
    functions: &mut [Function],
    types: &Properties,
    copies: &HashSet<FunctionId>,
    entries: &IndirectEntries,
) {
    let mut demand = Demand::default();
    let mut nodes = Vec::with_capacity(functions.len());
    for function in functions.iter_mut() {
        let eligible = function.tail_group.is_some() && accepts_tail_calls(function);
        let mut params = Vec::with_capacity(function.params.len());
        for param in &function.params {
            let decl = &mut function.locals[param.0 as usize];
            decl.ownership = if types.scalar(decl.ty) {
                Ownership::Scalar
            } else {
                Ownership::Borrowed
            };
            params.push((eligible && decl.ownership == Ownership::Borrowed).then(|| demand.node()));
        }
        nodes.push(params);
    }
    for (index, (function, params)) in functions.iter_mut().zip(&nodes).enumerate() {
        if function.tail_group.is_none() {
            continue;
        }
        let origins = derive_ownership(
            function,
            types,
            copies,
            params,
            &mut demand,
            entries.accepts(index, function),
        );
        each_tail_call(&mut function.body, &mut |tail, _| {
            let Callee::Function(target) = tail.call.callee else {
                return;
            };
            for (arg, node) in tail.call.args.iter().zip(&nodes[target.0 as usize]) {
                let Some(to) = *node else { continue };
                match operand_prov(&origins, arg) {
                    Prov::Static => {}
                    Prov::Depends(from) => demand.edges[from].push(to),
                    _ => demand.pending.push(to),
                }
            }
        });
    }
    let owned = demand.solve();
    for (function, params) in functions.iter_mut().zip(nodes) {
        for (param, node) in function.params.iter().zip(params) {
            if node.is_some_and(|i| owned[i]) {
                function.locals[param.0 as usize].ownership = Ownership::Owned;
            }
        }
    }
}
