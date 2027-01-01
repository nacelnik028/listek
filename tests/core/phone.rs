//! Vzorové výsledky, proti kterým se zkouší mobil. Obě aplikace musí stejný lístek
//! číst, upravovat i kreslit stejně. Přegeneruje je `LISTEK_VZORY=1 cargo test --test core vzory`.

use std::ops::Range;
use std::path::Path;

use chrono::NaiveDateTime;
use listek::marks::{self, Mark, Pen};
use listek::paper::{circle_shape, stroke_shape};
use listek::store::Store;
use listek::sync::{Ask, Desk, fingerprint};
use listek::text::*;
use listek::{dates, search};
use serde_json::{Value, json};

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/mobil/app/src/test/resources/vzory.json");

const TEXTS: [&str; 22] = [
    "",
    "Nákup",
    "\n  \n  Nákup  \nmléko\n",
    "# Nadpis\ntext pod ním\n## Druhý\n#### moc",
    "[ ] mléko\n[x] chleba\n[] máslo\n- [X] sůl\n  - [ ] odsazený",
    "[a] poznámka\n[ ]bez mezery\n#1 v žebříčku",
    "- jedna\n- dva\n- ",
    "  * žluť\n  * ",
    "9. devět\n10. ",
    "1) a\n2) b",
    "99999999999999999999999. x",
    "4294967295. poslední",
    "x\n# \ny",
    "# \n[ ] ",
    "text\n# Nadpis",
    "text\n\n[x] úkol\n",
    "\n# Nadpis",
    "žlutý kůň, pes-kočka 3.5 kg",
    "😀 smajlík\n[ ] 👩‍👩‍👧 rodina\n- 🐎 kůň",
    "\t# odsazený\n\t[x] tab",
    "• tečka\n•[ ] bez mezery\n• [ ] s ní",
    "- [ ] \nkonec",
];

fn kind(k: Kind) -> &'static str {
    match k {
        Kind::Plain => "plain",
        Kind::Heading => "heading",
        Kind::Todo { done: false } => "todo",
        Kind::Todo { done: true } => "done",
    }
}

fn apply(text: &str, edits: &[Edit]) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    for (range, new) in edits {
        chars.splice(range.clone(), new.chars());
    }
    chars.into_iter().collect()
}

const TODO: Kind = Kind::Todo { done: false };

fn texts() -> Value {
    let one = |text: &str| {
        let count = text.chars().count();
        let at = |i: usize| {
            json!({
                "done": toggle_done(text, i).map(|e| apply(text, &[e])),
                "stay": visible_cursor(text, i, false),
                "leave": visible_cursor(text, i, true),
                "back": delete_mark(text, i, true).map(|e| apply(text, &[e])),
                "forward": delete_mark(text, i, false).map(|e| apply(text, &[e])),
                "enter": continue_list(text, i),
                "word": [word_at(text, i).start, word_at(text, i).end],
            })
        };
        let mut picks: Vec<Range<usize>> = (0..=count).map(|i| i..i).collect();
        picks.extend((0..count).step_by(3).flat_map(|a| (a + 1..=count).step_by(5).map(move |b| a..b)));
        let pick = |r: &Range<usize>| {
            let trimmed = trim_range(text, r.clone());
            json!({
                "range": [r.start, r.end],
                "heading": apply(text, &toggle_kind(text, r.clone(), Kind::Heading)),
                "todo": apply(text, &toggle_kind(text, r.clone(), TODO)),
                "trim": [trimmed.start, trimmed.end],
            })
        };
        json!({
            "text": text,
            "title": title(text),
            "blank": is_blank(text),
            "lines": lines(text).iter().map(|l| json!([l.start, l.mark, l.content, l.end, kind(l.kind)])).collect::<Vec<_>>(),
            "at": (0..=count).map(at).collect::<Vec<_>>(),
            "pick": picks.iter().map(pick).collect::<Vec<_>>(),
        })
    };
    TEXTS.iter().map(|t| one(t)).collect()
}

const PENS: [Pen; 7] = [Pen::Yellow, Pen::Pink, Pen::Green, Pen::Blue, Pen::Underline, Pen::Strike, Pen::Circle];

fn strokes_over_text() -> Value {
    let mut seed = 20_270_101_u32;
    let mut dice = |sides: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as usize % sides
    };
    let (mut list, mut text) = (Vec::new(), "žlutý kůň 😀 úpěl ďábelské ódy a nic".to_string());
    let mut steps = Vec::new();
    for n in 0..160 {
        let count = text.chars().count();
        let from = dice(count + 1);
        let to = (from + dice(9)).min(count);
        let step = match dice(8) {
            0 => {
                marks::erase(&mut list, from..to);
                json!({ "op": "erase", "from": from, "to": to })
            }
            1 | 2 => {
                let insert = ["", "x", "😀", "ab cd", "kůň "][dice(5)];
                let new = apply(&text, &[(from..to, insert.to_string())]);
                marks::follow_edit(&mut list, &text, &new);
                text = new.clone();
                json!({ "op": "edit", "text": new })
            }
            _ => {
                let pen = PENS[dice(7)];
                marks::toggle(&mut list, from..to, pen, n + 4_000_000_000);
                json!({ "op": "toggle", "from": from, "to": to, "pen": pen, "seed": n + 4_000_000_000 })
            }
        };
        steps.push(json!({ "do": step, "marks": list, "hash": fingerprint(&text, &list) }));
    }
    json!({ "text": "žlutý kůň 😀 úpěl ďábelské ódy a nic", "steps": steps })
}

fn shapes() -> Value {
    let round = |v: f32| (v as f64 * 1000.0).round() / 1000.0;
    let mut out = Vec::new();
    for seed in [0, 1, 7, 42, 20_270_101, u32::MAX] {
        for (x0, x1, height) in [(0.0, 8.0, 20.0), (46.0, 131.5, 20.0), (10.0, 320.0, 1.7)] {
            let stroke: Vec<f64> = stroke_shape(x0, x1, 100.0, height, seed)
                .iter()
                .flat_map(|[a, b]| [round(a.x), round(a.y), round(b.x), round(b.y)])
                .collect();
            let circle: Vec<f64> =
                circle_shape(x0, x1, 100.0, seed).iter().flat_map(|p| [round(p.x), round(p.y)]).collect();
            out.push(json!({ "x0": x0, "x1": x1, "height": height, "seed": seed, "stroke": stroke, "circle": circle }));
        }
    }
    out.into()
}

fn searches() -> Value {
    let dir = tempfile::TempDir::new().unwrap();
    let mut desk = Desk::open(dir.path()).unwrap();
    let long = format!("{}žluťoučký kůň na konci dlouhého řádku", "slovo ".repeat(20));
    let notes = [
        ("a.txt", "Nákup\n[ ] mléko\n[x] žluťoučký sýr"),
        ("b.txt", "# Žlutý seznam\nmléko a 😀 smajlík"),
        ("c.txt", long.as_str()),
        ("d.txt", "\n\nPrázdný začátek\n\n   odsazeno   "),
        ("e.txt", "Úkoly\nStraße İstanbul ﬁn"),
    ];
    for (i, (id, text)) in notes.iter().enumerate() {
        let modified = 1_700_000_000_000 + i as u64 * 60_000;
        desk.answer(Ask::Put { id: id.to_string(), text: text.to_string(), marks: vec![], modified, expect: None });
    }
    let store = Store::open(dir.path()).unwrap();
    let order: Vec<Value> = store.notes().iter().map(|n| json!({ "id": n.id, "text": n.text })).collect();
    let line = |l: &search::Line| {
        let chars = |byte: usize| l.text[..byte].chars().count();
        json!({ "text": l.text, "hits": l.hits.iter().map(|r| [chars(r.start), chars(r.end)]).collect::<Vec<_>>() })
    };
    let queries = ["", "mleko", "ZLUT", "kůň konci", "zlut mlek", "nic takového", "strasse", "istanbul", "o", "😀", "začátek odsazeno"];
    let found = queries.map(|q| {
        let hits: Vec<Value> = search::search(store.notes(), q)
            .iter()
            .map(|h| json!({ "id": h.id, "title": line(&h.title), "snippet": line(&h.snippet) }))
            .collect();
        json!({ "query": q, "hits": hits })
    });
    json!({ "notes": order, "found": found })
}

fn when() -> Value {
    let at = |s: &str| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap();
    let now = "2027-03-01 08:05";
    ["2027-03-01 00:00", "2027-02-28 23:59", "2027-02-27 12:00", "2026-12-24 18:30", "2024-02-29 07:09"]
        .iter()
        .map(|s| json!({ "at": s, "now": now, "page": dates::page_date(at(s)), "short": dates::short_date(at(s), at(now)) }))
        .collect()
}

#[test]
fn vzory_for_the_phone_are_current() {
    let all = json!({
        "texts": texts(), "marks": strokes_over_text(), "shapes": shapes(), "search": searches(), "dates": when(),
    });
    let text = serde_json::to_string(&all).unwrap();
    if std::env::var_os("LISTEK_VZORY").is_some() {
        std::fs::create_dir_all(Path::new(FILE).parent().unwrap()).unwrap();
        std::fs::write(FILE, &text).unwrap();
    }
    let saved = std::fs::read_to_string(FILE).unwrap_or_default();
    assert!(saved == text, "Mobil zkouší proti starým vzorům. Spusť LISTEK_VZORY=1 cargo test --test core vzory.");
}
