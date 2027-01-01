//! Hledání ve všech poznámkách bez ohledu na velikost písmen a diakritiku.

use std::ops::Range;

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::store::Note;
use crate::text::plain;

const MAX_LINE: usize = 160;
const LEAD: usize = 24;

/// Řádek do seznamu, `hits` jsou nalezená místa v bajtech.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    pub hits: Vec<Range<usize>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub id: String,
    pub title: Line,
    pub snippet: Line,
}

/// Všechna slova se musí v poznámce najít. Shoda v názvu má přednost,
/// jinak zůstává pořadí od nejnovější.
pub fn search(notes: &[Note], query: &str) -> Vec<Hit> {
    let words: Vec<Vec<char>> = query.split_whitespace().map(|w| Folded::new(w).chars).collect();
    let mut hits: Vec<(bool, Hit)> = notes
        .iter()
        .filter_map(|note| {
            let mut lines = note.text.lines().map(plain).filter(|l| !l.is_empty());
            let title = lines.next()?;
            let in_title = Folded::new(title);
            let rest: Vec<&str> = lines.collect();
            let missing: Vec<&Vec<char>> = words.iter().filter(|w| in_title.find(w).is_none()).collect();

            let snippet = if missing.is_empty() {
                rest.first().copied()
            } else {
                let body = Folded::new(&rest.join("\n"));
                if missing.iter().any(|w| body.find(w).is_none()) {
                    return None;
                }
                rest.iter().copied().find(|l| {
                    let line = Folded::new(l);
                    missing.iter().any(|w| line.find(w).is_some())
                })
            };
            let hit = Hit {
                id: note.id.clone(),
                title: line(title, &words),
                snippet: line(snippet.unwrap_or(""), &words),
            };
            Some((!missing.is_empty(), hit))
        })
        .collect();
    hits.sort_by_key(|(only_body, _)| *only_body);
    hits.into_iter().map(|(_, hit)| hit).collect()
}

/// Zkrátí dlouhý řádek tak, aby bylo první nalezené místo vidět.
fn line(text: &str, words: &[Vec<char>]) -> Line {
    let first = Folded::new(text).first_hit(words).map_or(0, |r| text[..r.start].chars().count());
    let skip = if first > 2 * LEAD { first - LEAD } else { 0 };
    let mut out: String = if skip > 0 { "…".into() } else { String::new() };
    out.extend(text.chars().skip(skip).take(MAX_LINE));

    let folded = Folded::new(&out);
    let mut hits: Vec<Range<usize>> = words.iter().flat_map(|w| folded.find_all(w)).collect();
    hits.sort_by_key(|r| r.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for r in hits {
        match merged.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => merged.push(r),
        }
    }
    Line { text: out, hits: merged }
}

/// Text malými písmeny bez háčků a čárek, s odkazem zpátky na původní bajty.
struct Folded {
    chars: Vec<char>,
    source: Vec<Range<usize>>,
}

impl Folded {
    fn new(text: &str) -> Self {
        let mut f = Self { chars: Vec::with_capacity(text.len()), source: Vec::with_capacity(text.len()) };
        for (i, c) in text.char_indices() {
            for low in c.to_lowercase().nfd().filter(|c| !is_combining_mark(*c)) {
                f.chars.push(low);
                f.source.push(i..i + c.len_utf8());
            }
        }
        f
    }

    fn find(&self, word: &[char]) -> Option<Range<usize>> {
        self.find_all(word).next()
    }

    fn find_all<'a>(&'a self, word: &'a [char]) -> impl Iterator<Item = Range<usize>> + 'a {
        self.chars
            .windows(word.len().max(1))
            .enumerate()
            .filter(move |(_, w)| *w == word)
            .map(move |(i, _)| self.source[i].start..self.source[i + word.len() - 1].end)
    }

    fn first_hit(&self, words: &[Vec<char>]) -> Option<Range<usize>> {
        words.iter().filter_map(|w| self.find(w)).min_by_key(|r| r.start)
    }
}
