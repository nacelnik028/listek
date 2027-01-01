use listek::marks::*;

fn spans(marks: &[Mark]) -> Vec<(usize, usize, Pen)> {
    let mut v: Vec<_> = marks.iter().map(|m| (m.start, m.end, m.pen)).collect();
    v.sort_by_key(|m| (m.0, m.1));
    v
}

fn with(list: &[(usize, usize, Pen)]) -> Vec<Mark> {
    list.iter().map(|&(start, end, pen)| Mark { start, end, pen, seed: 7 }).collect()
}

#[test]
fn toggle_marks_and_unmarks() {
    let mut m = vec![];
    toggle(&mut m, 2..6, Pen::Yellow, 1);
    assert_eq!(spans(&m), [(2, 6, Pen::Yellow)]);
    toggle(&mut m, 3..5, Pen::Yellow, 2);
    assert_eq!(spans(&m), [(2, 3, Pen::Yellow), (5, 6, Pen::Yellow)]);
}

#[test]
fn empty_range_does_nothing() {
    let mut m = vec![];
    toggle(&mut m, 2..2, Pen::Yellow, 1);
    assert!(m.is_empty());
}

#[test]
fn new_color_replaces_the_old_one() {
    let mut m = with(&[(0, 10, Pen::Yellow)]);
    toggle(&mut m, 4..6, Pen::Pink, 1);
    assert_eq!(spans(&m), [(0, 4, Pen::Yellow), (4, 6, Pen::Pink), (6, 10, Pen::Yellow)]);
}

#[test]
fn underline_and_strike_live_over_highlight() {
    let mut m = with(&[(0, 5, Pen::Yellow)]);
    toggle(&mut m, 0..5, Pen::Underline, 1);
    toggle(&mut m, 0..5, Pen::Strike, 1);
    assert_eq!(m.len(), 3);
}

#[test]
fn touching_marks_of_one_pen_join_and_keep_their_look() {
    let mut m = with(&[(0, 4, Pen::Green)]);
    toggle(&mut m, 3..8, Pen::Green, 99);
    assert_eq!(m, [Mark { start: 0, end: 8, pen: Pen::Green, seed: 7 }]);
}

#[test]
fn erase_removes_every_pen_in_range() {
    let mut m = with(&[(0, 10, Pen::Yellow), (4, 6, Pen::Strike)]);
    erase(&mut m, 4..10);
    assert_eq!(spans(&m), [(0, 4, Pen::Yellow)]);
}

#[test]
fn marks_follow_edits() {
    let case = |old: &str, new: &str, from: (usize, usize)| {
        let mut m = with(&[(from.0, from.1, Pen::Yellow)]);
        follow_edit(&mut m, old, new);
        spans(&m).first().map(|s| (s.0, s.1))
    };
    // Psaní před, uvnitř, těsně za a za značkou. Značka je „kůň“.
    assert_eq!(case("malý kůň běží", "můj malý kůň běží", (5, 8)), Some((9, 12)));
    assert_eq!(case("malý kůň běží", "malý kůXň běží", (5, 8)), Some((5, 9)));
    assert_eq!(case("malý kůň běží", "malý kůňX běží", (5, 8)), Some((5, 8)));
    assert_eq!(case("malý kůň běží", "malý kůň běží dál", (5, 8)), Some((5, 8)));
    // Mazání přes okraj a celé značky.
    assert_eq!(case("malý kůň běží", "malůň běží", (5, 8)), Some((3, 5)));
    assert_eq!(case("malý kůň běží", "malý běží", (5, 8)), None);
}

#[test]
fn anchored_marks_find_their_text_after_outside_edit() {
    let marks = with(&[(5, 8, Pen::Pink)]);
    let saved = anchor(&marks, "malý kůň běží");
    assert_eq!(resolve(&saved, "malý kůň běží"), marks);
    assert_eq!(spans(&resolve(&saved, "kůň? ten malý kůň běží")), [(0, 3, Pen::Pink)]);
    assert_eq!(spans(&resolve(&saved, "ten malý kůň běží")), [(9, 12, Pen::Pink)]);
    assert!(resolve(&saved, "pes").is_empty());
}

#[test]
fn circle_lives_over_highlight_and_goes_away_whole() {
    let mut m = with(&[(0, 9, Pen::Yellow), (2, 7, Pen::Circle)]);
    assert_eq!(m.len(), 2);
    toggle(&mut m, 3..4, Pen::Circle, 1);
    assert_eq!(spans(&m), [(0, 9, Pen::Yellow)]);
    toggle(&mut m, 2..5, Pen::Circle, 1);
    toggle(&mut m, 4..8, Pen::Circle, 2);
    assert_eq!(spans(&m), [(0, 9, Pen::Yellow), (4, 8, Pen::Circle)]);
    erase(&mut m, 7..8);
    assert_eq!(spans(&m), [(0, 7, Pen::Yellow), (8, 9, Pen::Yellow)]);
}

#[test]
fn marks_follow_an_exact_replacement() {
    // Vložení na samý začátek značky ji posune, i když se text opakuje.
    let mut m = with(&[(2, 4, Pen::Yellow)]);
    replace(&mut m, 2..2, 3);
    assert_eq!(spans(&m), [(5, 7, Pen::Yellow)]);
    replace(&mut m, 0..3, 0);
    assert_eq!(spans(&m), [(2, 4, Pen::Yellow)]);
}
