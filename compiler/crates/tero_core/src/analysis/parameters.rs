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

pub(super) fn transfers(
    functions: &mut [Function],
    types: &[TypeDef],
    props: &Properties,
    entries: &IndirectEntries,
) -> HashMap<(TypeId, usize), usize> {
    let mut seen = HashSet::new();
    let mut candidates = HashMap::new();
    for (index, f) in functions.iter().enumerate() {
        let key = (f.result, f.params.len());
        if f.kind != FunctionKind::FunctionValue || !entries.signatures.contains(&key) {
            continue;
        }
        if !seen.insert(key) {
            candidates.remove(&key);
            continue;
        }
        let id = FunctionId(index as u32);
        if !f.captures.is_empty()
            || !f.evidence.is_empty()
            || f.suspends
            || !f.fails.is_empty()
            || matches!(types[f.result.0 as usize].kind, TypeKind::Never)
            || entries.ordinary_only.get(&id) != Some(&false)
            || entries.mappers.contains(&id)
        {
            continue;
        }
        let params: Vec<_> = f.params.iter().map(|p| f.locals[p.0 as usize].ty).collect();
        let mut storage = params
            .iter()
            .enumerate()
            .filter(|(_, ty)| !props.scalar(**ty));
        if let Some((position, &ty)) = storage.next()
            && storage.next().is_none()
            && props.flat(ty)
        {
            candidates.insert(key, (index, position, params));
        }
    }
    for f in functions.iter_mut() {
        if candidates.is_empty() {
            break;
        }
        let owned: HashSet<_> = f
            .params
            .iter()
            .copied()
            .filter(|p| f.locals[p.0 as usize].ownership == Ownership::Owned)
            .collect();
        each_tail_call(&mut f.body, &mut |tail, _| {
            let call = &tail.call;
            let Callee::Closure(operand) = &call.callee else {
                return;
            };
            let key = (call.result, call.args.len());
            let Some((_, position, signature)) = candidates.get(&key) else {
                return;
            };
            work!(ANALYSIS, 1 + call.args.len());
            let signature_matches = match operand {
                Operand::Local { local, .. } => {
                    let ty = f.locals[local.0 as usize].ty;
                    matches!(&types[ty.0 as usize].kind, TypeKind::Function { params, .. } if params == signature)
                }
                _ => false,
            };
            let private = matches!(call.args[*position], Operand::Local { local, last_use: true }
                if owned.contains(&local) && f.locals[local.0 as usize].ty == signature[*position]);
            if !signature_matches || !private || f.suspends || call.suspends {
                candidates.remove(&key);
            }
        });
    }
    candidates
        .into_iter()
        .map(|(key, (index, position, _))| {
            let f = &mut functions[index];
            f.locals[f.params[position].0 as usize].ownership = Ownership::Owned;
            (key, position)
        })
        .collect()
}
