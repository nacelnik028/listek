use listek::search::*;
use listek::store::Store;

fn find(texts: &[(&str, &str)], query: &str) -> Vec<Hit> {
    let dir = tempfile::tempdir().unwrap();
    for (age, (id, text)) in texts.iter().enumerate() {
        let path = dir.path().join(id);
        std::fs::write(&path, text).unwrap();
        let when = std::time::SystemTime::now() - std::time::Duration::from_secs(age as u64 * 60);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(when).unwrap();
    }
    search(Store::open(dir.path()).unwrap().notes(), query)
}

fn ids(hits: &[Hit]) -> Vec<&str> {
    hits.iter().map(|h| h.id.as_str()).collect()
}

fn marked(line: &Line) -> Vec<&str> {
    line.hits.iter().map(|r| &line.text[r.clone()]).collect()
}

#[test]
fn empty_query_lists_everything_from_newest() {
    let hits = find(&[("a.txt", "Nákup\n\n mléko\nchleba"), ("b.txt", "Jen název")], " ");
    assert_eq!(ids(&hits), ["a.txt", "b.txt"]);
    assert_eq!(hits[0].title.text, "Nákup");
    assert_eq!(hits[0].snippet.text, "mléko");
    assert_eq!(hits[1].snippet.text, "");
}

#[test]
fn search_ignores_case_and_diacritics() {
    let hits = find(&[("a.txt", "NÁKUP na víkend")], "nakup vikend");
    assert_eq!(marked(&hits[0].title), ["NÁKUP", "víkend"]);
    assert_eq!(find(&[("a.txt", "nakup")], "nákup").len(), 1);
}

#[test]
fn all_words_must_match() {
    let notes = [("a.txt", "mléko\nchleba"), ("b.txt", "mléko")];
    assert_eq!(ids(&find(&notes, "mleko chleba")), ["a.txt"]);
}

#[test]
fn title_match_goes_first() {
    let notes = [("novější.txt", "Různé\nheslo na wifi"), ("starší.txt", "Wifi v kanceláři")];
    assert_eq!(ids(&find(&notes, "wifi")), ["starší.txt", "novější.txt"]);
}

#[test]
fn snippet_shows_the_matching_line() {
    let hits = find(&[("a.txt", "Různé\nnic\nheslo na Wifi je dlouhé")], "wifi");
    assert_eq!(hits[0].snippet.text, "heslo na Wifi je dlouhé");
    assert_eq!(marked(&hits[0].snippet), ["Wifi"]);
}

#[test]
fn match_far_in_a_long_line_stays_visible() {
    let text = format!("Název\n{}jehla konec", "seno ".repeat(200));
    let hits = find(&[("a.txt", &text)], "jehla");
    assert!(hits[0].snippet.text.starts_with('…'));
    assert!(hits[0].snippet.hits[0].start < 60);
    assert_eq!(marked(&hits[0].snippet), ["jehla"]);
}

#[test]
fn list_shows_lines_without_hidden_marks() {
    let notes = [("a.txt", "# Nákup\n[x] mléko\n[ ] chleba")];
    let hit = &find(&notes, "")[0];
    assert_eq!((hit.title.text.as_str(), hit.snippet.text.as_str()), ("Nákup", "mléko"));
    assert_eq!(find(&notes, "chleba")[0].snippet.text, "chleba");
}
