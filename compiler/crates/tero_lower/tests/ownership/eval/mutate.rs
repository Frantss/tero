use super::generate::{Seed, compile, root};
use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Rate {
    different: usize,
    faults: usize,
    tried: usize,
}

#[derive(Default)]
struct Trials(BTreeMap<&'static str, Rate>);

impl Trials {
    fn mutate(&mut self, p: &Program, name: &'static str, edit: impl FnOnce(&mut Program)) {
        let start = root(p, "sample");
        let expected = run(p, start, false).unwrap();
        assert_eq!(run(p, start, true).unwrap(), expected);
        let mut changed = p.clone();
        edit(&mut changed);
        assert!(
            validate(&changed).is_err(),
            "accepted {name}\n{}",
            print_program(&changed)
        );
        let rate = self.0.entry(name).or_default();
        rate.tried += 1;
        match run(&changed, start, true) {
            Ok(result) => rate.different += usize::from(result != expected),
            Err(Fault::Failure(..) | Fault::Jump) => panic!("unexpected control transfer: {name}"),
            Err(_) => rate.faults += 1,
        }
    }

    fn loops(&mut self, seed: &mut Seed) {
        let p = compile(&seed.loops());
        let hop = root(&p, "hop0").0 as usize;
        let modes = tail(arm(&mut p.functions[hop].body.clone()))
            .arg_modes
            .clone();
        let updated = modes
            .iter()
            .position(|m| matches!(m, ArgMode::Reuses(_)))
            .unwrap();
        let unchanged = 1 - updated;
        let held = modes.len() - 2;
        assert_eq!(
            modes[held],
            ArgMode::OwnedPassThrough,
            "the pinned callback is passed on as it is"
        );
        self.mutate(&p, "pinned-borrowed", |p| {
            tail(arm(&mut p.functions[hop].body)).arg_modes[held] = ArgMode::Borrowed;
        });
        for (i, mode) in modes.iter().enumerate() {
            let (name, drop_or_keep, equivalent) = match mode {
                ArgMode::Borrowed => ("borrowed", ArgMode::Fresh, ArgMode::Scalar),
                ArgMode::Scalar => ("scalar", ArgMode::Fresh, ArgMode::Borrowed),
                ArgMode::Fresh => ("fresh", ArgMode::Borrowed, ArgMode::OwnedPassThrough),
                ArgMode::OwnedPassThrough => ("pass", ArgMode::Borrowed, ArgMode::Fresh),
                ArgMode::Reuses(_) => ("reuses", ArgMode::Borrowed, ArgMode::Fresh),
            };
            let replacement = if seed.next(4) == 0 {
                equivalent
            } else {
                drop_or_keep
            };
            self.mutate(&p, name, |p| {
                tail(arm(&mut p.functions[hop].body)).arg_modes[i] = replacement;
            });
        }
        self.mutate(&p, "swap", |p| {
            tail(arm(&mut p.functions[hop].body))
                .arg_modes
                .swap(updated, unchanged);
        });
        self.mutate(&p, "ownership", |p| {
            p.functions[hop].locals[updated].ownership = Ownership::Borrowed;
        });
        self.mutate(&p, "group", |p| {
            p.functions[hop].tail_group = None;
        });
        self.mutate(&p, "release", |p| {
            let sample = root(p, "sample");
            let first = p.functions[sample.0 as usize]
                .body
                .statements
                .iter_mut()
                .find_map(|s| {
                    if let Stmt::Let {
                        value: Expr::Call(call),
                        ..
                    } = s
                        && call.callee == Callee::Function(FunctionId(hop as u32))
                    {
                        return Some(&mut call.args[0]);
                    }
                    None
                })
                .unwrap();
            let Operand::Local { last_use, .. } = first else {
                unreachable!()
            };
            *last_use = true;
        });
        self.mutate(&p, "consume-off", |p| {
            let statements = &mut arm(&mut p.functions[hop].body).statements;
            let mut updates = statements
                .iter_mut()
                .filter_map(|s| match s {
                    Stmt::Let {
                        value: Expr::Grow { consumes, .. } | Expr::RecordUpdate { consumes, .. },
                        ..
                    } if *consumes => Some(consumes),
                    _ => None,
                })
                .collect::<Vec<_>>();
            let i = if seed.next(2) == 0 {
                0
            } else {
                updates.len() - 1
            };
            *updates[i] = false;
        });
    }

    fn strings(&mut self, seed: &mut Seed) {
        let p = compile(&seed.strings());
        self.mutate(&p, "concat-live", |p| {
            let sample = root(p, "sample");
            for statement in &mut p.functions[sample.0 as usize].body.statements {
                let Stmt::Let { value, .. } = statement else {
                    continue;
                };
                let grown = match &*value {
                    Expr::Interpolate { parts } => match parts.as_slice() {
                        [
                            TextPart::Value {
                                value:
                                    base @ Operand::Local {
                                        last_use: false, ..
                                    },
                                ty,
                            },
                            TextPart::Text(text),
                        ] => Some(Expr::Grow {
                            op: GrowOp::Concat,
                            ty: *ty,
                            base: base.clone(),
                            args: vec![Operand::Literal(Literal::String(text.clone()))],
                            consumes: true,
                        }),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(grown) = grown {
                    *value = grown;
                    return;
                }
            }
            unreachable!("no live string base");
        });
    }

    fn aliased_reads(&mut self, seed: &mut Seed) {
        let p = compile(&seed.aliased_reads());
        self.mutate(&p, "pinned-alias", |p| {
            let sample = root(p, "sample");
            let grow = p.functions[sample.0 as usize]
                .body
                .statements
                .iter_mut()
                .find_map(|s| match s {
                    Stmt::Let {
                        value: Expr::Grow { base, consumes, .. },
                        ..
                    } => Some((base, consumes)),
                    _ => None,
                })
                .unwrap();
            let Operand::Local { last_use, .. } = grow.0 else {
                unreachable!()
            };
            *last_use = true;
            *grow.1 = true;
        });
    }

    fn collections(&mut self, seed: &mut Seed) {
        let p = compile(&seed.collections());
        for (name, kind) in [("array", 0), ("set", 1), ("map", 2)] {
            self.mutate(&p, name, |p| {
                let sample = root(p, "sample");
                let flag = p.functions[sample.0 as usize]
                    .body
                    .statements
                    .iter_mut()
                    .find_map(|s| {
                        let Stmt::Let {
                            value: Expr::Grow { consumes, op, .. },
                            ..
                        } = s
                        else {
                            return None;
                        };
                        let collection = match op {
                            GrowOp::MapInsert => 2,
                            GrowOp::SetInsert => 1,
                            _ => 0,
                        };
                        (collection == kind).then_some(consumes)
                    })
                    .unwrap();
                *flag = true;
            });
        }
    }

    fn handler(&mut self, seed: &mut Seed) {
        let p = compile(&seed.handling());
        self.mutate(&p, "record", |p| {
            let sample = root(p, "sample");
            let body = &mut p.functions[sample.0 as usize].body;
            for s in &mut body.statements {
                if let Stmt::Let {
                    value: Expr::With(w),
                    ..
                } = s
                {
                    for stmt in &mut w.body.statements {
                        if let Stmt::Let {
                            value: Expr::RecordUpdate { consumes, .. },
                            ..
                        } = stmt
                        {
                            *consumes = true;
                        }
                    }
                }
            }
        });
    }

    fn mapper(&mut self, seed: &mut Seed) {
        let fail = seed.next(4) != 0;
        let p = compile(&seed.mappers(fail, false));
        self.mutate(&p, "mapper", |p| {
            let index = root(p, "descend").0 as usize;
            let b = arm(&mut p.functions[index].body);
            let i = b.statements.len() - 1 - seed.next(2);
            let Stmt::Let {
                local,
                value: Expr::Call(copy),
                ..
            } = b.statements.remove(i)
            else {
                unreachable!()
            };
            let FailAction::Map { captures, .. } = &mut tail(b).call.on_failure[0].action else {
                unreachable!()
            };
            let captured = captures
                .iter_mut()
                .find(|op| matches!(op, Operand::Local {local:l,..} if *l==local))
                .unwrap();
            *captured = copy.args[0].clone();
        });
    }
}

fn arm(b: &mut Block) -> &mut Block {
    let BlockEnd::Yield(value) = &mut b.end else {
        unreachable!()
    };
    let Expr::Switch(s) = value.as_mut() else {
        unreachable!()
    };
    s.default.as_mut().unwrap()
}

fn tail(b: &mut Block) -> &mut TailCall {
    let BlockEnd::TailCall(t) = &mut b.end else {
        unreachable!()
    };
    t
}

#[test]
fn ownership_mutations() {
    let mut trials = Trials::default();
    for i in 0..64 {
        let mut seed = Seed(100_000 + i);
        trials.loops(&mut seed);
        trials.mapper(&mut seed);
        trials.handler(&mut seed);
        trials.collections(&mut seed);
        trials.strings(&mut seed);
        trials.aliased_reads(&mut seed);
    }
    for (name, rate) in &trials.0 {
        eprintln!(
            "{name}: {} different, {} faults / {}",
            rate.different, rate.faults, rate.tried
        );
    }
    assert_eq!(trials.0.len(), 18);
    for (name, rate) in trials.0 {
        assert!(
            rate.tried >= 64 && (rate.different + rate.faults) * 2 >= rate.tried,
            "below 50%: {name}"
        );
    }
}

#[test]
fn frontier_mutations() {
    let mut tried: BTreeMap<&'static str, usize> = BTreeMap::new();
    for i in 0..512 {
        let p = compile(&Seed(200_000 + i).loops());
        validate(&p).unwrap();
        let hop = root(&p, "hop0").0 as usize;
        let mut original = p.clone();
        let call = tail(arm(&mut original.functions[hop].body));
        let (frontiers, modes) = (call.frontiers.clone(), call.arg_modes.clone());
        let mut reject = |name: &'static str, edit: &dyn Fn(&mut Vec<Frontier>)| {
            let mut changed = p.clone();
            edit(&mut tail(arm(&mut changed.functions[hop].body)).frontiers);
            assert!(
                validate(&changed).is_err(),
                "accepted {name}\n{}",
                print_program(&changed)
            );
            *tried.entry(name).or_default() += 1;
        };
        if let Some(at) = frontiers
            .iter()
            .position(|f| matches!(f, Frontier::Appended(_)))
        {
            reject("frontier-clean", &|f| f[at] = Frontier::Clean);
            reject("frontier-base", &|f| f[at] = Frontier::Appended(LocalId(0)));
        }
        if let Some(at) = modes.iter().position(|m| *m == ArgMode::Fresh) {
            reject("frontier-claim", &|f| {
                f.resize(modes.len(), Frontier::Whole);
                f[at] = Frontier::Appended(LocalId(3));
            });
        }
        if !frontiers.is_empty() {
            reject("frontier-length", &|f| {
                f.pop();
            });
        }
    }
    assert_eq!(tried.len(), 4);
    for (name, count) in tried {
        assert!(count >= 64, "{name}: {count}");
    }
}
