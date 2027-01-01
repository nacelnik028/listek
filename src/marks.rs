//! Zvýraznění, podtržení, škrtnutí a zakroužkování. Pozice jsou ve znacích.

use std::ops::Range;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Pen {
    Yellow,
    Pink,
    Green,
    Blue,
    Underline,
    Strike,
    Circle,
}

impl Pen {
    /// Barvy se navzájem nahrazují, ostatní tužky můžou být přes ně.
    fn layer(self) -> u8 {
        match self {
            Pen::Underline => 1,
            Pen::Strike => 2,
            Pen::Circle => 3,
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Mark {
    pub start: usize,
    pub end: usize,
    pub pen: Pen,
    /// Určuje sklon a nerovnosti tahu, aby vypadal pořád stejně.
    pub seed: u32,
}

/// Nakreslí tah. Je-li celý rozsah už stejným perem označený, tah smaže.
pub fn toggle(marks: &mut Vec<Mark>, range: Range<usize>, pen: Pen, seed: u32) {
    if range.is_empty() {
        return;
    }
    let covered = marks.iter().any(|m| m.pen == pen && m.start <= range.start && range.end <= m.end);
    cut(marks, &range, |m| m.pen.layer() == pen.layer());
    if covered {
        return;
    }
    let mut new = Mark { start: range.start, end: range.end, pen, seed };
    let (touching, mut rest): (Vec<Mark>, Vec<Mark>) = std::mem::take(marks)
        .into_iter()
        .partition(|m| m.pen == pen && pen != Pen::Circle && m.start <= range.end && range.start <= m.end);
    for (i, m) in touching.iter().enumerate() {
        new.start = new.start.min(m.start);
        new.end = new.end.max(m.end);
        if i == 0 {
            new.seed = m.seed;
        }
    }
    rest.push(new);
    rest.sort_by_key(|m| (m.start, m.end));
    *marks = rest;
}

pub fn erase(marks: &mut Vec<Mark>, range: Range<usize>) {
    cut(marks, &range, |_| true);
}

fn cut(marks: &mut Vec<Mark>, range: &Range<usize>, affects: impl Fn(&Mark) -> bool) {
    let mut out = Vec::with_capacity(marks.len() + 1);
    for m in marks.drain(..) {
        if !affects(&m) || m.end <= range.start || range.end <= m.start {
            out.push(m);
            continue;
        }
        // Půlka kroužku nedává smysl, zmizí celý.
        if m.pen == Pen::Circle {
            continue;
        }
        if m.start < range.start {
            out.push(Mark { end: range.start, ..m.clone() });
        }
        if range.end < m.end {
            out.push(Mark { start: range.end, ..m });
        }
    }
    *marks = out;
}

/// Posune značky podle toho, co se v textu změnilo.
pub fn follow_edit(marks: &mut Vec<Mark>, old: &str, new: &str) {
    if marks.is_empty() || old == new {
        return;
    }
    let old: Vec<char> = old.chars().collect();
    let new: Vec<char> = new.chars().collect();
    let from = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old[from..].iter().rev().zip(new[from..].iter().rev()).take_while(|(a, b)| a == b).count();
    replace(marks, from..old.len() - tail, new.len() - tail - from);
}

/// Posune značky, když se úsek `old` nahradil `inserted` znaky.
pub fn replace(marks: &mut Vec<Mark>, old: Range<usize>, inserted: usize) {
    let Range { start: from, end: to } = old;
    let shift = |pos: usize| pos - (to - from) + inserted;
    marks.retain_mut(|m| {
        if m.start >= to {
            m.start = shift(m.start);
        } else if m.start > from {
            m.start = from + inserted;
        }
        if m.end > from {
            m.end = if m.end >= to { shift(m.end) } else { from };
        }
        m.start < m.end
    });
}

/// Značka uložená i s označeným textem, aby se našla, když soubor upraví jiný program.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anchored {
    start: usize,
    end: usize,
    pen: Pen,
    seed: u32,
    text: String,
}

pub fn anchor(marks: &[Mark], text: &str) -> Vec<Anchored> {
    let chars: Vec<char> = text.chars().collect();
    marks
        .iter()
        .filter_map(|m| {
            let text = chars.get(m.start..m.end)?.iter().collect();
            Some(Anchored { start: m.start, end: m.end, pen: m.pen, seed: m.seed, text })
        })
        .collect()
}

pub fn resolve(anchored: &[Anchored], text: &str) -> Vec<Mark> {
    let chars: Vec<char> = text.chars().collect();
    anchored
        .iter()
        .filter_map(|a| {
            let quote: Vec<char> = a.text.chars().collect();
            let start = if quote.is_empty() {
                return None;
            } else if chars.get(a.start..a.end) == Some(&quote[..]) {
                a.start
            } else {
                chars
                    .windows(quote.len())
                    .enumerate()
                    .filter(|(_, w)| *w == &quote[..])
                    .map(|(i, _)| i)
                    .min_by_key(|i| i.abs_diff(a.start))?
            };
            Some(Mark { start, end: start + quote.len(), pen: a.pen, seed: a.seed })
        })
        .collect()
}
