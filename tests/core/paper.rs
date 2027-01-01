use listek::paper::stroke_shape;

const ROW: f32 = 30.0;

fn tilt(shape: &[[eframe::egui::Pos2; 2]]) -> f32 {
    let middle = |c: &[eframe::egui::Pos2; 2]| (c[0].y + c[1].y) / 2.0;
    middle(shape.last().unwrap()) - middle(&shape[0])
}

fn many() -> impl Iterator<Item = (f32, u32)> {
    (0..200).flat_map(|seed| [12.0, 60.0, 250.0, 700.0].map(|w| (w, seed * 7919)))
}

#[test]
fn stroke_is_never_level_but_stays_readable() {
    for (width, seed) in many() {
        let tilt = tilt(&stroke_shape(50.0, 50.0 + width, 100.0, 20.0, seed)).abs();
        assert!((1.0..=5.0).contains(&tilt), "sklon {tilt} pro šířku {width}, semínko {seed}");
    }
}

#[test]
fn strokes_lean_both_ways() {
    let tilts: Vec<f32> = many().map(|(w, s)| tilt(&stroke_shape(0.0, w, 0.0, 20.0, s))).collect();
    let up = tilts.iter().filter(|t| **t < 0.0).count();
    assert!(up > tilts.len() / 4 && up < tilts.len() * 3 / 4, "{up} z {}", tilts.len());
}

#[test]
fn stroke_covers_its_text_and_not_the_neighbours() {
    for (width, seed) in many() {
        let shape = stroke_shape(50.0, 50.0 + width, 100.0, 20.0, seed);
        assert!(shape[0].iter().all(|p| p.x <= 50.0));
        assert!(shape.last().unwrap().iter().all(|p| p.x >= 50.0 + width));
        for p in shape.iter().flatten() {
            assert!((p.y - 100.0).abs() < ROW / 2.0 + 1.0, "{p:?}");
        }
    }
}

#[test]
fn stroke_does_not_jitter_between_frames() {
    assert_eq!(stroke_shape(0.0, 90.0, 5.0, 20.0, 42), stroke_shape(0.0, 90.0, 5.0, 20.0, 42));
}

#[test]
fn growing_stroke_keeps_its_beginning() {
    let short = stroke_shape(0.0, 200.0, 0.0, 20.0, 42);
    let long = stroke_shape(0.0, 210.0, 0.0, 20.0, 42);
    for (a, b) in short.iter().zip(&long).take(8) {
        assert!(a[0].distance(b[0]) < 1.0, "{a:?} {b:?}");
    }
}

#[test]
fn circle_goes_around_the_text_without_closing_neatly() {
    for (width, seed) in many() {
        let (x0, x1, y) = (50.0, 50.0 + width, 100.0);
        let path = listek::paper::circle_shape(x0, x1, y, seed);
        // Písmena sahají zhruba 8 bodů nad střed a pod něj, žádný tah přes ně nevede.
        for p in &path {
            let inside = p.x > x0 && p.x < x1 && (p.y - y).abs() < 8.0;
            assert!(!inside, "{p:?} pro šířku {width}, semínko {seed}");
            assert!((p.y - y).abs() < 19.0, "{p:?} zasahuje do sousední linky");
            assert!(p.x > x0 - 16.0 && p.x < x1 + 16.0, "{p:?} je moc daleko");
        }
        let gap = path[0].distance(*path.last().unwrap());
        assert!(gap > 1.0, "konce se potkaly přesně");
        assert!(path.iter().any(|p| p.x < x0) && path.iter().any(|p| p.x > x1));
    }
}
