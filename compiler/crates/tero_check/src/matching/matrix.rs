use std::collections::BTreeSet;

use tero_base::{Span, TimeValue, Value};
use tero_types::{Binding, Constructor, Decision, Place, TemplatePiece, Test};

use super::{Context, Domain, strings};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Predicate {
    Is(Constructor),
    Test(Test),
    Time(TimeValue, Span),
}

#[derive(Clone, Default)]
pub(super) struct Row {
    pub arm: u32,
    pub guarded: bool,
    pub bindings: Vec<Binding>,
    pub conditions: Vec<(usize, usize)>,
}

pub(super) struct Column {
    pub place: Place,
    pub ty: Domain,
    pub predicates: Vec<Predicate>,
}

#[derive(Debug)]
pub(super) enum Sample {
    Tag(u32),
    Length(u32),
    Bool(bool),
    Int(i64),
    String(String),
    Time(TimeValue, Option<Span>),
    Unit,
}

pub(super) struct Cell {
    pub sample: Sample,
    matches: Vec<bool>,
}

impl Predicate {
    fn accepts(&self, sample: &Sample) -> bool {
        match (self, sample) {
            (Self::Is(Constructor::Bool(b)), Sample::Bool(value)) => b == value,
            (Self::Is(Constructor::Variant(i) | Constructor::UnionMember(i)), Sample::Tag(tag)) => {
                i == tag
            }
            (Self::Is(Constructor::ArrayLength { length, or_more }), Sample::Length(n)) => {
                length == n || *or_more && n > length
            }
            (Self::Test(Test::IntRange { low, high }), Sample::Int(n)) => (low..=high).contains(&n),
            (Self::Test(Test::Equal(Value::Int(v))), Sample::Int(n)) => v == n,
            (Self::Time(v, _), Sample::Time(t, _)) => v == t,
            (Self::Test(Test::Equal(Value::Unit)), Sample::Unit) => true,
            _ => false,
        }
    }
}

impl Column {
    pub fn partition(
        &self,
        cx: &Context,
        templates: &[Vec<TemplatePiece>],
        finals: Option<&[u32]>,
    ) -> Vec<Cell> {
        let mut samples = Vec::new();
        match &self.ty {
            Domain::Union(members) => {
                for (i, member) in members.iter().enumerate() {
                    if cx.inhabited(member) {
                        samples.push(Sample::Tag(i as u32));
                    }
                }
            }
            Domain::Named(def, _) if *def == cx.b.bool => {
                samples.extend([Sample::Bool(false), Sample::Bool(true)])
            }
            Domain::Named(def, _) if *def == cx.b.unit => samples.push(Sample::Unit),
            Domain::Named(def, _) if *def == cx.b.int => {
                let mut points = BTreeSet::from([i64::MIN]);
                for p in &self.predicates {
                    let (lo, hi) = match p {
                        Predicate::Test(Test::Equal(Value::Int(i))) => (*i, *i),
                        Predicate::Test(Test::IntRange { low, high }) => (*low, *high),
                        _ => continue,
                    };
                    points.insert(lo);
                    points.extend(hi.checked_add(1));
                }
                samples.extend(points.into_iter().map(Sample::Int));
            }
            Domain::Named(def, args) if *def == cx.b.array => {
                let mut lengths = BTreeSet::from([0]);
                if args.first().is_some_and(|arg| cx.inhabited(arg)) {
                    for p in &self.predicates {
                        if let Predicate::Is(Constructor::ArrayLength { length, or_more }) = p {
                            lengths.insert(*length);
                            if !or_more {
                                lengths.insert(length + 1);
                            }
                        }
                    }
                }
                samples.extend(lengths.into_iter().map(Sample::Length));
            }
            Domain::Named(def, _) if *def == cx.b.string => {
                let languages: Vec<_> = self
                    .predicates
                    .iter()
                    .map(|p| match p {
                        Predicate::Test(Test::Equal(Value::String(text))) => {
                            vec![TemplatePiece::Text(text.clone())]
                        }
                        Predicate::Test(Test::Template(i)) => templates[*i as usize].clone(),
                        _ => unreachable!(),
                    })
                    .collect();
                return strings::partition(&languages)
                    .into_iter()
                    .map(|(text, matches)| Cell {
                        sample: Sample::String(text),
                        matches,
                    })
                    .collect();
            }
            _ if cx.sum(&self.ty) => {
                samples.extend(
                    cx.variants(&self.ty)
                        .into_iter()
                        .filter(|index| finals.is_none_or(|allowed| allowed.contains(index)))
                        .map(Sample::Tag),
                );
            }
            Domain::Named(def, _) => {
                for p in &self.predicates {
                    if let Predicate::Time(value, span) = p {
                        samples.push(Sample::Time(value.clone(), Some(*span)));
                    }
                }
                let other = (0..)
                    .map(|n| super::witness::time(cx, *def, n))
                    .find(|t| !self.predicates.iter().any(|p| p.accepts(t)))
                    .unwrap();
                samples.push(other);
            }
            Domain::Other => {}
        }
        samples
            .into_iter()
            .map(|sample| Cell {
                matches: self.predicates.iter().map(|p| p.accepts(&sample)).collect(),
                sample,
            })
            .collect()
    }
}

pub(super) struct Solution {
    pub tree: Decision,
    pub useful: Vec<bool>,
    pub missing: Option<(bool, Vec<usize>)>,
}

struct Search<'a> {
    columns: &'a [Column],
    cells: &'a [Vec<Cell>],
    allowed: Vec<Vec<usize>>,
    useful: Vec<bool>,
    missing: Option<(bool, Vec<usize>)>,
}

pub(super) fn solve(
    columns: &[Column],
    cells: &[Vec<Cell>],
    rows: &[Row],
    arms: usize,
) -> Solution {
    let mut search = Search {
        columns,
        cells,
        allowed: cells
            .iter()
            .map(|column| (0..column.len()).collect())
            .collect(),
        useful: vec![false; arms],
        missing: None,
    };
    let tree = search.decide(rows, 0, false);
    Solution {
        tree,
        useful: search.useful,
        missing: search.missing,
    }
}

impl Search<'_> {
    fn decide(&mut self, mut rows: &[Row], mut next: usize, guarded: bool) -> Decision {
        while let Some(row) = rows.first() {
            let Some(&(col, test)) = row.conditions.get(next) else {
                self.useful[row.arm as usize] = true;
                let otherwise = row.guarded.then(|| {
                    let skip = rows.partition_point(|other| other.arm == row.arm);
                    Box::new(self.decide(&rows[skip..], 0, true))
                });
                return Decision::Arm {
                    arm: row.arm,
                    bindings: row.bindings.clone(),
                    guarded: row.guarded,
                    otherwise,
                };
            };
            let (yes, no): (Vec<_>, Vec<_>) = self.allowed[col]
                .iter()
                .copied()
                .partition(|&i| self.cells[col][i].matches[test]);
            if yes.is_empty() {
                rows = &rows[1..];
                next = 0;
                continue;
            }
            let column = &self.columns[col];
            let predicate = &column.predicates[test];
            if no.is_empty() && !matches!(predicate, Predicate::Test(Test::Template(_))) {
                next += 1;
                continue;
            }
            let saved = std::mem::replace(&mut self.allowed[col], yes);
            let then = self.decide(rows, next + 1, guarded);
            let otherwise = if no.is_empty() {
                Decision::Unreachable
            } else {
                self.allowed[col] = no;
                self.decide(&rows[1..], 0, guarded)
            };
            self.allowed[col] = saved;
            let place = column.place.clone();
            let test = match predicate {
                Predicate::Is(tag) => {
                    return Decision::Switch {
                        place,
                        cases: vec![(tag.clone(), then)],
                        default: Some(Box::new(otherwise)),
                    };
                }
                Predicate::Test(test) => test.clone(),
                Predicate::Time(value, _) => Test::Equal(Value::Time(value.clone())),
            };
            return Decision::Test {
                place,
                test,
                then: Box::new(then),
                otherwise: Box::new(otherwise),
            };
        }
        if self
            .missing
            .as_ref()
            .is_none_or(|(old, _)| *old && !guarded)
        {
            self.missing = Some((
                guarded,
                self.allowed
                    .iter()
                    .map(|a| a.first().copied().unwrap_or_default())
                    .collect(),
            ));
        }
        Decision::Unreachable
    }
}
