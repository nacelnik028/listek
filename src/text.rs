//! Drobná práce s textem poznámky. Všechny pozice jsou ve znacích, ne v bajtech.

use std::ops::Range;

/// Co je řádek zač. V souboru to poznáš podle značky na začátku,
/// na papíře se místo ní nakreslí nadpis nebo políčko.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Heading,
    Todo { done: bool },
}

impl Kind {
    fn is_like(self, other: Kind) -> bool {
        matches!((self, other), (Kind::Todo { .. }, Kind::Todo { .. })) || self == other
    }

    fn mark(self) -> &'static str {
        match self {
            Kind::Plain => "",
            Kind::Heading => "# ",
            Kind::Todo { done: false } => "[ ] ",
            Kind::Todo { done: true } => "[x] ",
        }
    }
}

/// Jeden řádek. Nadpis a úkol mají mezi `mark` a `content` značku, která se
/// na papíře nepíše. Obyčejný řádek má obojí na stejném místě.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub start: usize,
    pub mark: usize,
    pub content: usize,
    pub end: usize,
    pub kind: Kind,
}

/// Nahrazení úseku textu jiným.
pub type Edit = (Range<usize>, String);

pub fn lines(text: &str) -> Vec<Line> {
    let mut start = 0;
    text.split('\n')
        .map(|line| {
            let chars: Vec<char> = line.chars().collect();
            let indent = indent(&chars);
            let (kind, length) = hidden_mark(&chars[indent..]);
            let mark = start + indent;
            let line = Line { start, mark, content: mark + length, end: start + chars.len(), kind };
            start = line.end + 1;
            line
        })
        .collect()
}

fn line_at(text: &str, at: usize) -> Option<Line> {
    lines(text).into_iter().find(|l| l.start <= at && at <= l.end)
}

fn indent(line: &[char]) -> usize {
    line.iter().take_while(|c| **c == ' ' || **c == '\t').count()
}

fn hidden_mark(item: &[char]) -> (Kind, usize) {
    let hashes = item.iter().take_while(|c| **c == '#').count();
    if (1..=3).contains(&hashes) && item.get(hashes) == Some(&' ') {
        return (Kind::Heading, hashes + 1);
    }
    let bullet = bullet(item);
    match &item[bullet..] {
        ['[', ']', ' ', ..] => (Kind::Todo { done: false }, bullet + 3),
        ['[', ' ', ']', ' ', ..] => (Kind::Todo { done: false }, bullet + 4),
        ['[', 'x' | 'X', ']', ' ', ..] => (Kind::Todo { done: true }, bullet + 4),
        _ => (Kind::Plain, 0),
    }
}

fn bullet(item: &[char]) -> usize {
    if let ['-' | '*' | '•', ' ', ..] = item { 2 } else { 0 }
}

/// Řádek bez skryté značky a bez mezer na krajích.
pub fn plain(line: &str) -> &str {
    let line = line.trim_start();
    let chars: Vec<char> = line.chars().take(8).collect();
    let (_, length) = hidden_mark(&chars);
    line.char_indices().nth(length).map_or("", |(i, _)| line[i..].trim())
}

/// Prázdný je i lístek, kde zbyly jen značky nadpisů a políček.
pub fn is_blank(text: &str) -> bool {
    text.lines().all(|l| plain(l).is_empty())
}

/// Název poznámky je její první neprázdný řádek.
pub fn title(text: &str) -> &str {
    text.lines().map(plain).find(|l| !l.is_empty()).unwrap_or("")
}

/// Udělá z vybraných řádků `kind`. Když už jím všechny jsou, vrátí je na obyčejné.
/// Úpravy jdou od konce, aby si navzájem neposouvaly místa.
pub fn toggle_kind(text: &str, selection: Range<usize>, kind: Kind) -> Vec<Edit> {
    let chars: Vec<char> = text.chars().collect();
    let mut chosen: Vec<Line> = lines(text)
        .into_iter()
        .filter(|l| l.start <= selection.end && selection.start <= l.end)
        .filter(|l| selection.is_empty() || l.start < selection.end || l.start == selection.start)
        .collect();
    if chosen.len() > 1 {
        chosen.retain(|l| l.content < l.end);
    }
    let off = chosen.iter().all(|l| l.kind.is_like(kind));
    chosen
        .iter()
        .rev()
        .filter(|l| off || !l.kind.is_like(kind))
        .map(|l| {
            let bullet = if l.kind == Kind::Plain { bullet(&chars[l.mark..l.end]) } else { 0 };
            (l.mark..l.content + bullet, if off { String::new() } else { kind.mark().into() })
        })
        .collect()
}

/// Odškrtne úkol na řádku, kde je `at`, nebo odškrtnutí zruší.
pub fn toggle_done(text: &str, at: usize) -> Option<Edit> {
    let line = line_at(text, at)?;
    let Kind::Todo { done } = line.kind else { return None };
    let chars: Vec<char> = text.chars().collect();
    let from = line.mark + bullet(&chars[line.mark..line.end]);
    Some((from..line.content, Kind::Todo { done: !done }.mark().into()))
}

/// Kurzor nesmí zůstat uvnitř skryté značky. Kdo šel ze začátku řádku doleva
/// (`leaving`), pokračuje na konec předchozího.
pub fn visible_cursor(text: &str, at: usize, leaving: bool) -> usize {
    match line_at(text, at) {
        Some(l) if l.kind != Kind::Plain && at < l.content => {
            if leaving && l.start > 0 { l.start - 1 } else { l.content }
        }
        _ => at,
    }
}

/// Mazání na hraně skryté značky ji bere celou: Backspace na začátku nadpisu
/// z něj udělá obyčejný řádek, Delete na konci předchozího řádku ho připojí.
pub fn delete_mark(text: &str, at: usize, back: bool) -> Option<Edit> {
    let all = lines(text);
    let here = all.iter().position(|l| l.start <= at && at <= l.end)?;
    let range = if back {
        let line = &all[here];
        (line.kind != Kind::Plain && at == line.content).then_some(line.mark..at)?
    } else {
        let next = all.get(here + 1)?;
        let joins = at == all[here].end && all[here].start < at && next.kind != Kind::Plain;
        joins.then_some(at..next.content)?
    };
    Some((range, String::new()))
}

/// Co udělá Enter uvnitř seznamu: pokračuje odrážkou nebo číslem,
/// na prázdné položce seznam ukončí. `None` je obyčejný nový řádek.
pub fn continue_list(text: &str, cursor: usize) -> Option<(String, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let start = chars[..cursor].iter().rposition(|&c| c == '\n').map_or(0, |i| i + 1);
    let end = chars[cursor..].iter().position(|&c| c == '\n').map_or(chars.len(), |i| cursor + i);
    let line = &chars[start..end];

    let indent = indent(line);
    if let (Kind::Heading, mark) = hidden_mark(&line[indent..]) {
        // Před začátkem nadpisu: odsune se dolů celý i se značkou.
        let split = start + indent + mark;
        return (cursor == split && split < end).then(|| {
            let mut out = chars.clone();
            out.insert(start, '\n');
            (out.into_iter().collect(), cursor + 1)
        });
    }
    let (marker, next) = list_marker(&line[indent..])?;
    let content = start + indent + marker;
    if cursor < content {
        return None;
    }

    let mut out: String = chars[..start].iter().collect();
    if chars[content..end].iter().all(|c| c.is_whitespace()) {
        out.extend(&chars[end..]);
        return Some((out, start));
    }
    out.extend(&chars[start..cursor]);
    out.push('\n');
    out.extend(&line[..indent]);
    out.push_str(&next);
    let new_cursor = cursor + 1 + indent + next.chars().count();
    out.extend(&chars[cursor..]);
    Some((out, new_cursor))
}

/// Délka značky na začátku položky a značka pro další položku.
fn list_marker(item: &[char]) -> Option<(usize, String)> {
    if let (Kind::Todo { .. }, length) = hidden_mark(item) {
        let bullet: String = item[..bullet(item)].iter().collect();
        return Some((length, bullet + Kind::Todo { done: false }.mark()));
    }
    if let [c @ ('-' | '*' | '•'), ' ', ..] = item {
        return Some((2, format!("{c} ")));
    }
    let digits = item.iter().take_while(|c| c.is_ascii_digit()).count();
    let number: u32 = item[..digits].iter().collect::<String>().parse().ok()?;
    match item.get(digits..digits + 2)? {
        [c @ ('.' | ')'), ' '] => Some((digits + 2, format!("{}{c} ", number.checked_add(1)?))),
        _ => None,
    }
}

/// Uřízne z výběru mezery a konce řádků na krajích.
pub fn trim_range(text: &str, range: Range<usize>) -> Range<usize> {
    let chars: Vec<char> = text.chars().collect();
    let mut end = range.end.min(chars.len());
    let mut start = range.start.min(end);
    while start < end && chars[start].is_whitespace() {
        start += 1;
    }
    while end > start && chars[end - 1].is_whitespace() {
        end -= 1;
    }
    start..end
}

/// Slovo, kterého se kurzor dotýká. Mimo slovo vrací prázdný rozsah.
pub fn word_at(text: &str, cursor: usize) -> Range<usize> {
    let chars: Vec<char> = text.chars().collect();
    let cursor = cursor.min(chars.len());
    let before = chars[..cursor].iter().rev().take_while(|c| c.is_alphanumeric()).count();
    let after = chars[cursor..].iter().take_while(|c| c.is_alphanumeric()).count();
    cursor - before..cursor + after
}
