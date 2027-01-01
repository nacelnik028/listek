use listek::text::*;

fn enter(before: &str) -> Option<String> {
    let cursor = before.chars().position(|c| c == '|').unwrap();
    let (text, cursor) = continue_list(&before.replace('|', ""), cursor)?;
    let mut chars: Vec<char> = text.chars().collect();
    chars.insert(cursor, '|');
    Some(chars.into_iter().collect())
}

#[test]
fn title_is_first_nonblank_line() {
    assert_eq!(title("\n  \n  Nákup  \nmléko"), "Nákup");
    assert_eq!(title("  \n"), "");
}

#[test]
fn enter_continues_bullets() {
    assert_eq!(enter("- mléko|").unwrap(), "- mléko\n- |");
    assert_eq!(enter("x\n  * žluť|\ny").unwrap(), "x\n  * žluť\n  * |\ny");
}

#[test]
fn enter_splits_item_in_the_middle() {
    assert_eq!(enter("- mléko|, chleba").unwrap(), "- mléko\n- |, chleba");
}

#[test]
fn enter_increments_numbers() {
    assert_eq!(enter("9. devět|").unwrap(), "9. devět\n10. |");
    assert_eq!(enter("1) jedna|").unwrap(), "1) jedna\n2) |");
}

#[test]
fn enter_on_empty_item_ends_the_list() {
    assert_eq!(enter("- mléko\n- |").unwrap(), "- mléko\n|");
    assert_eq!(enter("1. a\n2. |\nkonec").unwrap(), "1. a\n|\nkonec");
}

#[test]
fn enter_elsewhere_is_a_plain_newline() {
    for plain in ["mléko|", "|- mléko", "-| mléko", "3.5 kg|", "-5 °C|", "99999999999999999999999. x|"] {
        assert_eq!(enter(plain), None, "{plain}");
    }
}

#[test]
fn selection_is_trimmed_to_visible_text() {
    assert_eq!(trim_range("  žlutá \n", 0..9), 2..7);
    assert!(trim_range("a   b", 1..4).is_empty());
    assert_eq!(trim_range("ab", 0..99), 0..2);
}

#[test]
fn word_at_cursor() {
    assert_eq!(word_at("malý kůň, pes", 6), 5..8);
    assert_eq!(word_at("malý kůň, pes", 8), 5..8);
    assert_eq!(word_at("malý kůň, pes", 5), 5..8);
    assert_eq!(word_at("a , b", 2), 2..2);
    assert_eq!(word_at("", 0), 0..0);
}

/// Řádky jako (druh, text bez značky).
fn kinds(text: &str) -> Vec<(Kind, String)> {
    let chars: Vec<char> = text.chars().collect();
    lines(text).iter().map(|l| (l.kind, chars[l.content..l.end].iter().collect())).collect()
}

#[test]
fn headings_and_tasks_are_recognized() {
    let todo = |done| Kind::Todo { done };
    for (line, kind, rest) in [
        ("# Nadpis", Kind::Heading, "Nadpis"),
        ("### Nadpis", Kind::Heading, "Nadpis"),
        ("# ", Kind::Heading, ""),
        ("[ ] mléko", todo(false), "mléko"),
        ("[] mléko", todo(false), "mléko"),
        ("[x] mléko", todo(true), "mléko"),
        ("  - [X] mléko", todo(true), "mléko"),
        ("#1 v žebříčku", Kind::Plain, "#1 v žebříčku"),
        ("#### moc", Kind::Plain, "#### moc"),
        ("[a] poznámka", Kind::Plain, "[a] poznámka"),
        ("[ ]bez mezery", Kind::Plain, "[ ]bez mezery"),
        ("- mléko", Kind::Plain, "- mléko"),
        ("", Kind::Plain, ""),
    ] {
        assert_eq!(kinds(line), [(kind, rest.to_string())], "{line}");
    }
    assert_eq!(kinds("# ž\n\n[ ] ů\n").len(), 4);
}

/// Výběr je mezi dvěma `|`, samotné `|` je kurzor.
fn change(marked: &str, kind: Kind) -> String {
    let at: Vec<usize> = marked.chars().enumerate().filter(|(_, c)| *c == '|').map(|(i, _)| i).collect();
    let text = marked.replace('|', "");
    let range = at[0]..at.get(1).map_or(at[0], |i| i - 1);
    apply(&text, &toggle_kind(&text, range, kind))
}

fn apply(text: &str, edits: &[Edit]) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    for (range, new) in edits {
        chars.splice(range.clone(), new.chars());
    }
    chars.into_iter().collect()
}

const TODO: Kind = Kind::Todo { done: false };

#[test]
fn line_becomes_a_heading_and_back() {
    assert_eq!(change("x\nNad|pis\ny", Kind::Heading), "x\n# Nadpis\ny");
    assert_eq!(change("x\n# Nad|pis\ny", Kind::Heading), "x\nNadpis\ny");
    assert_eq!(change("|", Kind::Heading), "# ");
    assert_eq!(change("[x] hoto|vo", Kind::Heading), "# hotovo");
}

#[test]
fn selected_lines_become_tasks_and_back() {
    assert_eq!(change("|mléko\n\nchleba|\nkonec", TODO), "[ ] mléko\n\n[ ] chleba\nkonec");
    assert_eq!(change("|[x] mléko\n[ ] chleba|", TODO), "mléko\nchleba");
    // Když je úkolem jen část, doplní se zbytek a hotové zůstane hotové.
    assert_eq!(change("|[x] mléko\n- chleba|", TODO), "[x] mléko\n[ ] chleba");
    // Výběr končící na začátku dalšího řádku ho nebere.
    assert_eq!(change("|mléko\n|chleba", TODO), "[ ] mléko\nchleba");
}

#[test]
fn task_is_ticked_and_unticked() {
    let tick = |text: &str, at| toggle_done(text, at).map(|e| apply(text, &[e]));
    assert_eq!(tick("x\n[ ] mléko", 7).unwrap(), "x\n[x] mléko");
    assert_eq!(tick("x\n- [x] mléko", 2).unwrap(), "x\n- [ ] mléko");
    assert_eq!(tick("[] mléko", 5).unwrap(), "[x] mléko");
    assert_eq!(tick("x\n[ ] mléko", 0), None);
}

#[test]
fn enter_continues_tasks_unticked() {
    assert_eq!(enter("[x] mléko|").unwrap(), "[x] mléko\n[ ] |");
    assert_eq!(enter("  - [ ] a|").unwrap(), "  - [ ] a\n  - [ ] |");
    assert_eq!(enter("[ ] a\n[ ] |").unwrap(), "[ ] a\n|");
}

#[test]
fn enter_before_a_heading_moves_it_down_whole() {
    assert_eq!(enter("# |Nadpis").unwrap(), "\n# |Nadpis");
    assert_eq!(enter("# Nad|pis"), None);
}

#[test]
fn cursor_never_stays_inside_a_hidden_mark() {
    let text = "ab\n# Nadpis\n- c";
    assert_eq!(visible_cursor(text, 3, false), 5);
    assert_eq!(visible_cursor(text, 4, false), 5);
    assert_eq!(visible_cursor(text, 5, false), 5);
    // Šipka doleva ze začátku nadpisu pokračuje na konec předchozího řádku.
    assert_eq!(visible_cursor(text, 4, true), 2);
    assert_eq!(visible_cursor("# Nadpis", 1, true), 2);
    assert_eq!(visible_cursor(text, 12, false), 12);
}

#[test]
fn deleting_at_the_edge_takes_the_whole_mark() {
    let text = "ab\n# Nadpis";
    assert_eq!(delete_mark(text, 5, true), Some((3..5, String::new())));
    assert_eq!(delete_mark(text, 6, true), None);
    assert_eq!(delete_mark(text, 2, false), Some((2..5, String::new())));
    assert_eq!(delete_mark(text, 1, false), None);
    assert_eq!(delete_mark("ab\nc", 2, false), None);
    // Smazaný prázdný řádek nad nadpisem ho nechá nadpisem.
    assert_eq!(delete_mark("\n# Nadpis", 0, false), None);
}

#[test]
fn marks_alone_are_still_a_blank_note() {
    assert!(is_blank("# \n  [ ] \n"));
    assert!(!is_blank("# a"));
    assert!(!is_blank("-"));
}

#[test]
fn title_has_no_mark() {
    assert_eq!(title("# \n[x] Nákup "), "Nákup");
}
