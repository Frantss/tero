use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use std::cmp::Ordering;

use tero_base::{Decimal, Span, TimeValue, Value, decimal};
use tero_types::{Binding, Constructor, Decision, Place, TemplatePiece, Test};

use super::decimal::ByValue;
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
    Decimal(Decimal),
    String(String),
    Time(TimeValue, Option<Span>),
    Unit,
}

pub(super) struct Cell {
    pub sample: Sample,
    mask: Vec<bool>,
    other: bool,
}

impl Cell {
    fn new(sample: Sample) -> Self {
        Self {
            sample,
            mask: vec![],
            other: false,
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
                    visit();
                    if let Some((lo, hi)) = p.interval() {
                        points.insert(lo);
                        points.extend(hi.checked_add(1));
                    }
                }
                samples.extend(points.into_iter().map(Sample::Int));
            }
            Domain::Named(def, _) if *def == cx.b.decimal => {
                let mut points = BTreeSet::from([ByValue(decimal::MIN)]);
                for p in &self.predicates {
                    visit();
                    if let Some((lo, hi)) = p.decimal_interval() {
                        points.insert(ByValue(lo));
                        points.extend(decimal::next_up(hi).map(ByValue));
                    }
                }
                samples.extend(points.into_iter().map(|point| Sample::Decimal(point.0)));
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
                if self
                    .predicates
                    .iter()
                    .any(|p| matches!(p, Predicate::Test(Test::Template(_))))
                {
                    let languages: Vec<_> = self
                        .predicates
                        .iter()
                        .map(|p| match p {
                            Predicate::Test(Test::Equal(Value::String(text))) => {
                                vec![TemplatePiece::Text(text.clone())]
                            }
                            Predicate::Test(Test::Template(i)) => templates[*i as usize].clone(),
                            _ => Vec::new(),
                        })
                        .collect();
                    return strings::partition(&languages)
                        .into_iter()
                        .map(|(text, mask)| Cell {
                            sample: Sample::String(text),
                            mask,
                            other: false,
                        })
                        .collect();
                }
                let mut texts = BTreeSet::new();
                for p in &self.predicates {
                    if let Predicate::Test(Test::Equal(Value::String(text))) = p {
                        texts.insert(text.clone());
                    }
                }
                let mut other = String::new();
                while texts.contains(&other) {
                    other.push('a');
                }
                texts.insert(other.clone());
                return texts
                    .into_iter()
                    .map(|s| Cell {
                        other: s == other,
                        sample: Sample::String(s),
                        mask: vec![],
                    })
                    .collect();
            }
            _ if cx.sum(&self.ty) => {
                let allowed = finals.map(|indices| indices.iter().copied().collect::<HashSet<_>>());
                samples.extend(
                    cx.variants(&self.ty)
                        .into_iter()
                        .filter(|index| allowed.as_ref().is_none_or(|set| set.contains(index)))
                        .map(Sample::Tag),
                );
            }
            Domain::Named(def, _) => {
                let mut seen = HashSet::new();
                for p in &self.predicates {
                    if let Predicate::Time(value, span) = p
                        && seen.insert(value)
                    {
                        samples.push(Sample::Time(value.clone(), Some(*span)));
                    }
                }
                let other = (0..=self.predicates.len() as u32)
                    .map(|n| super::witness::time(cx, *def, n))
                    .find(|s| matches!(s,Sample::Time(t, _) if !seen.contains(t)));
                let mut result: Vec<_> = samples.into_iter().map(Cell::new).collect();
                if let Some(other) = other {
                    result.push(Cell {
                        other: true,
                        ..Cell::new(other)
                    });
                }
                return result;
            }
            Domain::Other => {}
        }
        samples.into_iter().map(Cell::new).collect()
    }
}

fn predicate_ranges(column: &Column, cells: &[Cell]) -> Vec<Range<usize>> {
    if cells.first().is_some_and(|cell| !cell.mask.is_empty()) {
        return Vec::new();
    }
    if matches!(cells.first().map(|c| &c.sample), Some(Sample::Time(..))) {
        let by_time: HashMap<_, _> = cells
            .iter()
            .enumerate()
            .filter_map(|(i, c)| match &c.sample {
                Sample::Time(t, _) => Some((t, i)),
                _ => None,
            })
            .collect();
        return column
            .predicates
            .iter()
            .map(|p| {
                let Predicate::Time(t, _) = p else {
                    return 0..0;
                };
                let i = by_time[t];
                i..i + 1
            })
            .collect();
    }
    column.predicates.iter().map(|p| p.range(cells)).collect()
}

impl Predicate {
    fn interval(&self) -> Option<(i64, i64)> {
        match self {
            Self::Test(Test::Equal(Value::Int(i))) => Some((*i, *i)),
            Self::Test(Test::IntRange { low, high }) => Some((*low, *high)),
            _ => None,
        }
    }

    fn decimal_interval(&self) -> Option<(Decimal, Decimal)> {
        match self {
            Self::Test(Test::DecimalRange { low, high }) => Some((*low, *high)),
            _ => None,
        }
    }

    fn range(&self, cells: &[Cell]) -> Range<usize> {
        let before = |f: &dyn Fn(&Sample) -> bool| {
            cells.partition_point(|cell| {
                visit();
                f(&cell.sample)
            })
        };
        if let Some((lo, hi)) = self.interval() {
            return before(&|s| matches!(s, Sample::Int(n) if *n < lo))
                ..before(&|s| matches!(s, Sample::Int(n) if *n <= hi));
        }
        if let Some((lo, hi)) = self.decimal_interval() {
            let compared = |s: &Sample, to: Decimal| match s {
                Sample::Decimal(n) => Some(decimal::compare(*n, to)),
                _ => None,
            };
            return before(&|s| compared(s, lo) == Some(Ordering::Less))..before(&|s| {
                compared(s, hi).is_some_and(Ordering::is_le)
            });
        }
        let start = match self {
            Self::Is(Constructor::Bool(value)) => usize::from(*value),
            Self::Is(Constructor::Variant(tag) | Constructor::UnionMember(tag)) => {
                let index = before(&|s| matches!(s, Sample::Tag(n) if n < tag));
                if !matches!(cells.get(index).map(|c| &c.sample), Some(Sample::Tag(n)) if n == tag)
                {
                    return 0..0;
                }
                index
            }
            Self::Is(Constructor::ArrayLength { length, or_more }) => {
                let index = before(&|s| matches!(s, Sample::Length(n) if n < length));
                if *or_more {
                    return index..cells.len();
                }
                if index == cells.len() {
                    return 0..0;
                }
                index
            }
            Self::Test(Test::Equal(Value::String(text))) => {
                before(&|s| matches!(s, Sample::String(t) if t < text))
            }
            Self::Test(Test::Equal(Value::Unit)) => 0,
            Self::Time(..) => unreachable!(),
            _ => return 0..0,
        };
        start..(start + 1).min(cells.len())
    }
}

#[cfg(test)]
thread_local! { pub(super) static WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

#[inline]
pub(super) fn visit() {
    #[cfg(test)]
    WORK.with(|n| n.set(n.get() + 1));
}

pub(super) struct Solution {
    pub tree: Decision,
    pub useful: Vec<bool>,
    pub missing: Option<(bool, Vec<usize>)>,
}

#[derive(Clone, Copy)]
struct Candidate<'a> {
    row: &'a Row,
    next: usize,
}

impl Candidate<'_> {
    fn condition(self) -> Option<(usize, usize)> {
        self.row.conditions.get(self.next).copied()
    }

    fn advance(mut self) -> Self {
        self.next += 1;
        self
    }
}

#[derive(Clone)]
struct Queue<'a> {
    list: Rc<[Candidate<'a>]>,
    start: usize,
    next: usize,
}

impl<'a> Queue<'a> {
    fn new(items: Vec<Candidate<'a>>) -> Self {
        Self {
            list: items.into(),
            start: 0,
            next: 0,
        }
    }

    fn first(&self) -> Option<Candidate<'a>> {
        let mut first = *self.list.get(self.start)?;
        first.next += self.next;
        Some(first)
    }

    fn skip(&mut self, n: usize) {
        self.start += n;
        self.next = 0;
    }
}

type Selection = Vec<Range<usize>>;

enum Task<'a> {
    Visit(Queue<'a>, bool),
    Select(usize, Selection),
    Impossible,
    Guard(&'a Row),
    Split(usize, usize),
    Dispatch(usize, Vec<usize>, usize),
}

struct Search<'a> {
    columns: &'a [Column],
    cells: &'a [Vec<Cell>],
    allowed: Vec<Selection>,
    ranges: Vec<Vec<Range<usize>>>,
    useful: Vec<bool>,
    missing: Option<(bool, Vec<usize>)>,
    tasks: Vec<Task<'a>>,
    results: Vec<Decision>,
}

pub(super) fn solve(
    columns: &[Column],
    cells: &[Vec<Cell>],
    rows: &[Row],
    arms: usize,
) -> Solution {
    let queue = Queue::new(rows.iter().map(|row| Candidate { row, next: 0 }).collect());
    let mut search = Search {
        columns,
        cells,
        ranges: columns
            .iter()
            .zip(cells)
            .map(|(column, cells)| predicate_ranges(column, cells))
            .collect(),
        allowed: cells
            .iter()
            .map(|column| std::iter::once(0..column.len()).collect())
            .collect(),
        useful: vec![false; arms],
        missing: None,
        tasks: vec![Task::Visit(queue, false)],
        results: Vec::new(),
    };
    while let Some(task) = search.tasks.pop() {
        match task {
            Task::Impossible => search.results.push(Decision::Unreachable),
            Task::Visit(queue, guarded) => search.decide(queue, guarded),
            Task::Select(col, values) => search.allowed[col] = values,
            Task::Guard(row) => {
                let otherwise = search.results.pop().map(Box::new);
                search.results.push(leaf(row, otherwise));
            }
            Task::Split(col, test) => {
                let no = search.results.pop().unwrap();
                let yes = search.results.pop().unwrap();
                let column = &columns[col];
                search.results.push(split(
                    column.place.clone(),
                    &column.predicates[test],
                    yes,
                    no,
                ));
            }
            Task::Dispatch(col, indices, fallback) => {
                let start = search.results.len() - indices.len();
                let branches = search.results.split_off(start);
                let branch = dispatch(&columns[col], &cells[col], indices, fallback, branches);
                search.results.push(branch);
            }
        }
    }
    Solution {
        tree: bounded(search.results.pop().unwrap()),
        useful: search.useful,
        missing: search.missing,
    }
}

fn leaf(row: &Row, otherwise: Option<Box<Decision>>) -> Decision {
    Decision::Arm {
        arm: row.arm,
        bindings: row.bindings.clone(),
        guarded: row.guarded,
        otherwise,
    }
}

fn split(place: Place, predicate: &Predicate, yes: Decision, no: Decision) -> Decision {
    let test = match predicate {
        Predicate::Is(tag) => {
            return Decision::Switch {
                place,
                cases: vec![(tag.clone(), yes)],
                default: Some(Box::new(no)),
            };
        }
        Predicate::Test(test) => test.clone(),
        Predicate::Time(value, _) => Test::Equal(Value::Time(value.clone())),
    };
    Decision::Test {
        place,
        test,
        then: Box::new(yes),
        otherwise: Box::new(no),
    }
}

fn divide(
    allowed: &[Range<usize>],
    cells: &[Cell],
    ranges: &[Range<usize>],
    test: usize,
) -> (Selection, Selection) {
    let mut yes = Vec::new();
    let mut no = Vec::new();
    if cells.first().is_some_and(|cell| !cell.mask.is_empty()) {
        for i in allowed.iter().cloned().flatten() {
            if cells[i].mask[test] {
                yes.push(i..i + 1)
            } else {
                no.push(i..i + 1)
            }
        }
    } else {
        let range = &ranges[test];
        for active in allowed {
            visit();
            let start = active.start.max(range.start);
            let end = active.end.min(range.end);
            if start >= end {
                no.push(active.clone());
                continue;
            }
            yes.push(start..end);
            if active.start < start {
                no.push(active.start..start)
            }
            if end < active.end {
                no.push(end..active.end)
            }
        }
    }
    (yes, no)
}

impl<'a> Search<'a> {
    fn decide(&mut self, mut queue: Queue<'a>, guarded: bool) {
        while let Some(candidate) = queue.first() {
            visit();
            let row = candidate.row;
            let Some((col, test)) = candidate.condition() else {
                self.useful[row.arm as usize] = true;
                if row.guarded {
                    let n =
                        queue.list[queue.start..].partition_point(|item| item.row.arm == row.arm);
                    queue.skip(n);
                    self.tasks.push(Task::Guard(row));
                    self.tasks.push(Task::Visit(queue, true));
                } else {
                    self.results.push(leaf(row, None));
                }
                return;
            };
            if self.batch(&queue, col, guarded) {
                return;
            }
            let predicate = &self.columns[col].predicates[test];
            let (yes, no) = divide(
                &self.allowed[col],
                &self.cells[col],
                &self.ranges[col],
                test,
            );
            if yes.is_empty() {
                queue.skip(1);
                continue;
            }
            if no.is_empty() && !matches!(predicate, Predicate::Test(Test::Template(_))) {
                queue.next += 1;
                continue;
            }
            self.tasks.push(Task::Split(col, test));
            self.tasks
                .push(Task::Select(col, std::mem::take(&mut self.allowed[col])));
            let mut rest = queue.clone();
            rest.skip(1);
            if no.is_empty() {
                self.tasks.push(Task::Impossible);
            } else {
                self.tasks.push(Task::Visit(rest, guarded));
                self.tasks.push(Task::Select(col, no));
            }
            self.allowed[col] = yes;
            queue.next += 1;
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
                    .map(|a| a.first().map_or(0, |r| r.start))
                    .collect(),
            ));
        }
        self.results.push(Decision::Unreachable);
    }

    fn batch(&mut self, queue: &Queue<'a>, col: usize, guarded: bool) -> bool {
        let items = &queue.list[queue.start..];
        let cells = &self.cells[col];
        let [bounds] = self.allowed[col].as_slice() else {
            return false;
        };
        if items.len() < 8
            || bounds.len() < 2
            || !cells[0].mask.is_empty()
            || matches!(cells[0].sample, Sample::Bool(_) | Sample::Unit)
            || !items[1..8]
                .iter()
                .all(|item| item.condition().is_some_and(|(c, _)| c == col))
        {
            return false;
        }
        let mut events = BTreeMap::<usize, Vec<(usize, bool)>>::new();
        let mut active = BTreeSet::new();
        let mut ordered = items.to_vec();
        ordered[0].next += queue.next;
        for (i, item) in ordered.iter_mut().enumerate() {
            visit();
            if let Some((c, test)) = item.condition()
                && c == col
            {
                let range = &self.ranges[col][test];
                let start = bounds.start.max(range.start);
                let end = bounds.end.min(range.end);
                if start < end {
                    events.entry(start).or_default().push((i, true));
                    events.entry(end).or_default().push((i, false));
                }
                *item = item.advance();
            } else {
                active.insert(i);
            }
        }
        let intervals = matches!(
            cells[0].sample,
            Sample::Int(_) | Sample::Decimal(_) | Sample::Length(_)
        );
        events.entry(bounds.start).or_default();
        let mut events = events.into_iter().peekable();
        let mut children = Vec::new();
        let mut indices = Vec::new();
        let mut fallback = 0;
        while let Some((index, changes)) = events.next() {
            if index >= bounds.end {
                break;
            }
            for (i, enter) in changes {
                visit();
                if enter {
                    active.insert(i);
                } else {
                    active.remove(&i);
                }
            }
            let end = events.peek().map_or(bounds.end, |(next, _)| *next);
            let mut branch = Vec::new();
            for &i in &active {
                visit();
                let item = ordered[i];
                branch.push(item);
                if item.condition().is_none() && !item.row.guarded {
                    break;
                }
            }
            let queue = Queue::new(branch);
            if intervals {
                indices.push(index);
                children.push((index..end, queue));
            } else {
                for (at, cell) in cells.iter().enumerate().take(end).skip(index) {
                    if cell.other {
                        fallback = indices.len()
                    }
                    indices.push(at);
                    children.push((at..at + 1, queue.clone()));
                }
            }
        }

        self.tasks.push(Task::Dispatch(col, indices, fallback));
        self.tasks
            .push(Task::Select(col, std::mem::take(&mut self.allowed[col])));
        for (range, child) in children.into_iter().rev() {
            self.tasks.push(Task::Visit(child, guarded));
            self.tasks
                .push(Task::Select(col, std::iter::once(range).collect()));
        }
        true
    }
}

fn dispatch(
    column: &Column,
    cells: &[Cell],
    indices: Vec<usize>,
    fallback: usize,
    mut branches: Vec<Decision>,
) -> Decision {
    let place = &column.place;
    if matches!(cells[0].sample, Sample::Int(_)) {
        let mut level: Vec<_> = indices.into_iter().zip(branches).collect();
        while level.len() > 1 {
            let mut pairs = level.into_iter();
            level = Vec::with_capacity(pairs.len().div_ceil(2));
            while let Some((start, left)) = pairs.next() {
                let Some((mid, right)) = pairs.next() else {
                    level.push((start, left));
                    break;
                };
                let Sample::Int(low) = cells[mid].sample else {
                    unreachable!()
                };
                let test = Test::IntRange {
                    low: i64::MIN,
                    high: low - 1,
                };
                level.push((
                    start,
                    Decision::Test {
                        place: place.clone(),
                        test,
                        then: Box::new(left),
                        otherwise: Box::new(right),
                    },
                ));
            }
        }
        return level.pop().unwrap().1;
    }
    if matches!(cells[0].sample, Sample::Decimal(_)) {
        let mut level: Vec<_> = indices.into_iter().zip(branches).collect();
        while level.len() > 1 {
            let mut pairs = level.into_iter();
            level = Vec::with_capacity(pairs.len().div_ceil(2));
            while let Some((start, left)) = pairs.next() {
                let Some((mid, right)) = pairs.next() else {
                    level.push((start, left));
                    break;
                };
                let Sample::Decimal(boundary) = cells[mid].sample else {
                    unreachable!()
                };
                let test = Test::DecimalRange {
                    low: decimal::MIN,
                    high: decimal::next_down(boundary).unwrap_or(decimal::MIN),
                };
                level.push((
                    start,
                    Decision::Test {
                        place: place.clone(),
                        test,
                        then: Box::new(left),
                        otherwise: Box::new(right),
                    },
                ));
            }
        }
        return level.pop().unwrap().1;
    }
    let default = std::mem::replace(&mut branches[fallback], Decision::Unreachable);
    let mut cases = Vec::new();
    let mut rest = default;
    for (i, (index, branch)) in indices.into_iter().zip(branches).enumerate() {
        if i == fallback {
            continue;
        }
        let tag = match &cells[index].sample {
            Sample::Tag(tag) if matches!(column.ty, Domain::Union(_)) => {
                Constructor::UnionMember(*tag)
            }
            Sample::Tag(tag) => Constructor::Variant(*tag),
            Sample::Length(n) => Constructor::ArrayLength {
                length: *n,
                or_more: true,
            },
            Sample::Time(_, _) | Sample::String(_) => {
                let value = match &cells[index].sample {
                    Sample::String(s) => Value::String(s.clone()),
                    Sample::Time(t, _) => Value::Time(t.clone()),
                    _ => unreachable!(),
                };
                rest = Decision::Test {
                    place: place.clone(),
                    test: Test::Equal(value),
                    then: Box::new(branch),
                    otherwise: Box::new(rest),
                };
                continue;
            }
            _ => unreachable!(),
        };
        cases.push((tag, branch));
    }
    if matches!(cells[0].sample, Sample::Length(_)) {
        cases.reverse();
    }
    if cases.is_empty() {
        return rest;
    }
    Decision::Switch {
        place: place.clone(),
        cases,
        default: Some(Box::new(rest)),
    }
}

fn children<'a>(node: &'a mut Decision, mut f: impl FnMut(&'a mut Decision)) {
    match node {
        Decision::Test {
            then, otherwise, ..
        } => {
            f(then);
            f(otherwise);
        }
        Decision::Switch { cases, default, .. } => {
            for (_, child) in cases {
                f(child)
            }
            if let Some(child) = default {
                f(child)
            }
        }
        Decision::Arm {
            otherwise: Some(next),
            ..
        } => f(next),
        _ => {}
    }
}

const MAX_INLINE_DEPTH: usize = 18;
const CONTINUATION_TABLE: u32 = u32::MAX;

fn bounded(mut tree: Decision) -> Decision {
    let mut pending = vec![(&mut tree, 0)];
    while let Some((node, depth)) = pending.pop() {
        if depth >= MAX_INLINE_DEPTH {
            return continuations(tree);
        }
        children(node, |child| pending.push((child, depth + 1)));
    }
    tree
}

fn continuations(tree: Decision) -> Decision {
    let mut cases = Vec::new();
    let mut pending = std::collections::VecDeque::from([tree]);
    while let Some(mut node) = pending.pop_front() {
        let label = cases.len() as u32;
        children(&mut node, |child| {
            if matches!(
                child,
                Decision::Unreachable
                    | Decision::Arm {
                        otherwise: None,
                        ..
                    }
            ) {
                return;
            }
            let target = label + 1 + pending.len() as u32;
            pending.push_back(std::mem::replace(
                child,
                Decision::Switch {
                    place: Place {
                        scrutinee: target,
                        path: vec![],
                    },
                    cases: vec![],
                    default: None,
                },
            ));
        });
        cases.push((Constructor::Variant(label), node));
    }
    Decision::Switch {
        place: Place {
            scrutinee: CONTINUATION_TABLE,
            path: vec![],
        },
        cases,
        default: None,
    }
}
