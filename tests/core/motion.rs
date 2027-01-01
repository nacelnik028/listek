use eframe::egui::{Pos2, Vec2, pos2, vec2};
use listek::marks::{Mark, Pen};
use listek::motion::Motion;
use listek::paper::{stroke_shape, trace, trace_line};
use listek::text;

fn mark(start: usize, end: usize, seed: u32) -> Mark {
    Mark { start, end, pen: Pen::Yellow, seed }
}

fn after(old: (&str, &[Mark]), new: (&str, &[Mark])) -> Motion {
    let mut m = Motion::default();
    m.follow(old, new);
    m
}

#[test]
fn new_stroke_runs_from_its_start_to_its_end() {
    let new = mark(4, 7, 1);
    let mut m = after(("abc def", &[]), ("abc def", std::slice::from_ref(&new)));
    assert!(m.advance(50.0));
    assert_eq!(m.reach(&new), 4.0);
    let mut last = 4.0;
    for i in 1..8 {
        assert!(m.advance(50.0 + i as f64 * 0.01));
        assert!(m.reach(&new) > last && m.reach(&new) < 7.0);
        last = m.reach(&new);
    }
    assert!(!m.advance(51.0));
    assert!(m.reach(&new) >= 7.0);
}

#[test]
fn longer_stroke_continues_where_it_ended() {
    let (old, new) = (mark(0, 3, 5), mark(0, 7, 5));
    let mut m = after(("abc def", &[old]), ("abc def", std::slice::from_ref(&new)));
    m.advance(1.0);
    assert_eq!(m.reach(&new), 3.0);
}

#[test]
fn erasing_the_middle_moves_nothing() {
    let text = "0123456789";
    let halves = [mark(0, 4, 5), mark(6, 10, 5)];
    let mut m = after((text, &[mark(0, 10, 5)]), (text, &halves));
    assert!(!m.advance(1.0));
    assert!(halves.iter().all(|h| m.reach(h) >= h.end as f32));
}

#[test]
fn even_a_very_long_stroke_is_quick() {
    let text = "a".repeat(5000);
    let mut m = after((&text, &[]), (&text, &[mark(0, 5000, 5)]));
    assert!(m.advance(1.0));
    assert!(!m.advance(1.55));
}

#[test]
fn only_the_new_box_is_drawn() {
    let new = "# A\n[ ] b\n[ ] ";
    let mut m = after(("# A\n[ ] b", &[]), (new, &[]));
    assert!(m.advance(1.0));
    let drawn: Vec<f32> = text::lines(new).iter().map(|l| m.line(l)).collect();
    assert_eq!(drawn, [1.0, 1.0, 0.0]);
    assert!(!m.advance(2.0));
    assert_eq!(m.line(&text::lines(new)[2]), 1.0);
}

#[test]
fn tick_is_drawn_and_taken_back() {
    for (old, new, from, to) in [("x\n[ ] a", "x\n[x] a", 0.0, 1.0), ("x\n[x] a", "x\n[ ] a", 1.0, 0.0)] {
        let mut m = after((old, &[]), (new, &[]));
        let line = &text::lines(new)[1];
        assert!(m.advance(1.0));
        assert_eq!((m.line(line), m.check(line)), (1.0, from));
        m.advance(1.05);
        assert!((0.01..0.99).contains(&m.check(line)));
        assert!(!m.advance(2.0));
        assert_eq!(m.check(line), to);
    }
}

#[test]
fn plain_writing_moves_nothing() {
    for (old, new) in [
        ("# A\n[ ] b", "# A\n[ ] bc"),
        ("# A\n[x] b", "\n# A\n[x] b"),
        ("# A\nb\n[ ] c", "# A\n[ ] c"),
        ("a", "ab"),
    ] {
        assert!(!after((old, &[]), (new, &[])).advance(1.0), "{old:?} -> {new:?}");
    }
}

#[test]
fn sheet_slides_in_and_stops() {
    let mut m = Motion::default();
    assert!(!m.advance(1.0));
    assert_eq!(m.sheet(), (Vec2::ZERO, 1.0));
    m.turn(vec2(-16.0, 0.0));
    // Čas běží až od prvního nakresleného snímku.
    assert!(m.advance(900.0));
    let (shift, opacity) = m.sheet();
    assert_eq!(shift, vec2(-16.0, 0.0));
    assert!(opacity < 0.5);
    assert!(!m.advance(900.3));
    assert_eq!(m.sheet(), (Vec2::ZERO, 1.0));
}

#[test]
fn window_just_shown_does_not_slide() {
    let mut m = Motion::default();
    m.turn(vec2(0.0, 12.0));
    m.stop_turn();
    assert!(!m.advance(1.0));
    assert_eq!(m.sheet(), (Vec2::ZERO, 1.0));
}

#[test]
fn nothing_moves_when_windows_says_so() {
    let new = mark(0, 3, 5);
    let mut m = Motion::default();
    m.set_on(false);
    m.follow(("abc", &[]), ("abc", std::slice::from_ref(&new)));
    m.turn(vec2(16.0, 0.0));
    assert!(!m.advance(1.0));
    assert!(m.reach(&new) >= 3.0);
    assert_eq!(m.sheet(), (Vec2::ZERO, 1.0));
}

#[test]
fn part_of_a_stroke_is_its_beginning() {
    let whole = stroke_shape(10.0, 210.0, 50.0, 20.0, 42);
    let middle = |c: &[Pos2; 2]| (c[0].x + c[1].x) / 2.0;
    let (left, right) = (middle(&whole[0]), middle(whole.last().unwrap()));
    assert!(trace(&whole, 0.0).is_empty());
    assert_eq!(trace(&whole, 1.0), whole);
    for t in [0.01, 0.3, 0.5, 0.97] {
        let part = trace(&whole, t);
        let end = middle(part.last().unwrap());
        assert!(part.len() >= 2);
        assert!((end - (left + (right - left) * t)).abs() < 0.5, "{t}: {end}");
        assert_eq!(part[..part.len() - 1], whole[..part.len() - 1]);
    }
}

#[test]
fn part_of_a_line_is_measured_by_length() {
    let corner = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 30.0)];
    assert!(trace_line(&corner, 0.0).is_empty());
    assert_eq!(trace_line(&corner, 1.0), corner);
    assert_eq!(trace_line(&corner, 0.125), [pos2(0.0, 0.0), pos2(5.0, 0.0)]);
    assert_eq!(trace_line(&corner, 0.5), [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0)]);
}
