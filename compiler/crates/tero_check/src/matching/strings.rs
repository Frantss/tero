use std::collections::{BTreeSet, HashSet, VecDeque};

use tero_types::TemplatePiece;

#[derive(Default)]
struct Automaton {
    symbols: Vec<Option<char>>,
    ends: Vec<usize>,
}

impl Automaton {
    fn add(&mut self, pieces: &[TemplatePiece], start: &mut Vec<usize>) {
        let first = self.symbols.len();
        for piece in pieces {
            match piece {
                TemplatePiece::Text(text) => self.symbols.extend(text.chars().map(Some)),
                TemplatePiece::Capture => self.symbols.push(None),
            }
        }
        self.ends.push(self.symbols.len());
        self.symbols.push(None);
        self.activate(first, start);
    }

    fn activate(&self, mut at: usize, next: &mut Vec<usize>) {
        loop {
            next.push(at);
            if self.symbols[at].is_some() || self.ends.binary_search(&at).is_ok() {
                return;
            }
            at += 1;
        }
    }

    fn step(&self, state: &[usize], ch: char) -> Vec<usize> {
        let mut next = Vec::new();
        for &at in state {
            match self.symbols[at] {
                Some(c) if c == ch => self.activate(at + 1, &mut next),
                None if self.ends.binary_search(&at).is_err() => self.activate(at, &mut next),
                _ => {}
            }
        }
        next.sort_unstable();
        next.dedup();
        next
    }
}

pub(super) fn partition(patterns: &[Vec<TemplatePiece>]) -> Vec<(String, Vec<bool>)> {
    let mut machine = Automaton::default();
    let mut start = Vec::new();
    for pattern in patterns {
        machine.add(pattern, &mut start);
    }
    let mut alphabet: BTreeSet<_> = machine.symbols.iter().copied().flatten().collect();
    if let Some(other) = ('a'..=char::MAX)
        .chain('\0'..'a')
        .find(|c| !alphabet.contains(c))
    {
        alphabet.insert(other);
    }
    let mut seen = HashSet::from([start.clone()]);
    let mut queue = VecDeque::from([(start, String::new())]);
    let mut masks = HashSet::new();
    let mut cells = Vec::new();
    while let Some((state, witness)) = queue.pop_front() {
        let mask: Vec<_> = machine
            .ends
            .iter()
            .map(|end| state.binary_search(end).is_ok())
            .collect();
        if masks.insert(mask.clone()) {
            cells.push((witness.clone(), mask));
        }
        for &ch in &alphabet {
            let next = machine.step(&state, ch);
            if seen.insert(next.clone()) {
                let mut text = witness.clone();
                text.push(ch);
                queue.push_back((next, text));
            }
        }
    }
    cells
}
