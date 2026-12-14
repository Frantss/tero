use std::collections::{BTreeMap, BTreeSet, HashMap};

use tero_resolve::DefId;
use tero_types::{Ty, TyId, TypeDefKind, TypedProgram};

use crate::work::work;

struct Parts {
    types: BTreeSet<DefId>,
    params: BTreeSet<u32>,
}

fn fields_of(typed: &TypedProgram, def: DefId) -> Vec<TyId> {
    match typed.type_defs.get(&def).map(|info| &info.kind) {
        Some(TypeDefKind::Record(fields)) => fields.iter().map(|field| field.ty).collect(),
        Some(TypeDefKind::Brand(inner)) => vec![*inner],
        _ => Vec::new(),
    }
}

fn plain_parts(
    typed: &TypedProgram,
    owner: DefId,
    ty: TyId,
    contained: &HashMap<DefId, BTreeSet<u32>>,
    parts: &mut Parts,
) {
    work!(RECORDS);
    match typed.types.get(ty) {
        Ty::Named { def, args } => {
            let Some(held) = contained.get(def) else {
                return;
            };
            parts.types.insert(*def);
            for index in held {
                if let Some(arg) = args.get(*index as usize) {
                    plain_parts(typed, owner, *arg, contained, parts);
                }
            }
        }
        Ty::Param {
            owner: found,
            index,
        } => {
            if *found == owner {
                parts.params.insert(*index);
            }
        }
        Ty::Function { params, result } => {
            for part in params.iter().chain(std::iter::once(result)) {
                plain_parts(typed, owner, *part, contained, parts);
            }
        }
        Ty::Union(_) | Ty::FinalSnapshot { .. } | Ty::Error => {}
    }
}

fn strongly_connected(edges: &BTreeMap<DefId, BTreeSet<DefId>>) -> Vec<Vec<DefId>> {
    struct Frame {
        node: DefId,
        next: Vec<DefId>,
    }
    let mut index_of: HashMap<DefId, usize> = HashMap::new();
    let mut low: HashMap<DefId, usize> = HashMap::new();
    let mut on_stack: BTreeSet<DefId> = BTreeSet::new();
    let mut stack: Vec<DefId> = Vec::new();
    let mut found = Vec::new();
    for root in edges.keys() {
        if index_of.contains_key(root) {
            continue;
        }
        let mut frames = vec![Frame {
            node: *root,
            next: edges[root].iter().rev().copied().collect(),
        }];
        index_of.insert(*root, index_of.len());
        low.insert(*root, index_of[root]);
        stack.push(*root);
        on_stack.insert(*root);
        while let Some(frame) = frames.last_mut() {
            let node = frame.node;
            if let Some(successor) = frame.next.pop() {
                if !index_of.contains_key(&successor) {
                    let number = index_of.len();
                    index_of.insert(successor, number);
                    low.insert(successor, number);
                    stack.push(successor);
                    on_stack.insert(successor);
                    frames.push(Frame {
                        node: successor,
                        next: edges
                            .get(&successor)
                            .map(|set| set.iter().rev().copied().collect())
                            .unwrap_or_default(),
                    });
                } else if on_stack.contains(&successor) {
                    let lowest = low[&node].min(index_of[&successor]);
                    low.insert(node, lowest);
                }
                continue;
            }
            frames.pop();
            if let Some(parent) = frames.last() {
                let lowest = low[&parent.node].min(low[&node]);
                low.insert(parent.node, lowest);
            }
            if low[&node] == index_of[&node] {
                let mut members = Vec::new();
                while let Some(member) = stack.pop() {
                    on_stack.remove(&member);
                    members.push(member);
                    if member == node {
                        break;
                    }
                }
                found.push(members);
            }
        }
    }
    found
}

pub(super) fn self_containing(typed: &TypedProgram) -> Vec<Vec<DefId>> {
    let mut defs: Vec<DefId> = typed
        .type_defs
        .iter()
        .filter(|(_, info)| matches!(info.kind, TypeDefKind::Record(_) | TypeDefKind::Brand(_)))
        .map(|(def, _)| *def)
        .collect();
    defs.sort();
    let mut contained: HashMap<DefId, BTreeSet<u32>> =
        defs.iter().map(|def| (*def, BTreeSet::new())).collect();
    let mut edges: BTreeMap<DefId, BTreeSet<DefId>> = BTreeMap::new();
    loop {
        let mut changed = false;
        for def in &defs {
            let mut parts = Parts {
                types: BTreeSet::new(),
                params: BTreeSet::new(),
            };
            for field in fields_of(typed, *def) {
                plain_parts(typed, *def, field, &contained, &mut parts);
            }
            if parts.params != contained[def] {
                contained.insert(*def, parts.params);
                changed = true;
            }
            edges.insert(*def, parts.types);
        }
        if !changed {
            break;
        }
    }
    let mut cycles: Vec<Vec<DefId>> = strongly_connected(&edges)
        .into_iter()
        .filter(|members| members.len() > 1 || edges[&members[0]].contains(&members[0]))
        .map(|mut members| {
            members.sort();
            members
        })
        .collect();
    cycles.sort();
    cycles
}
