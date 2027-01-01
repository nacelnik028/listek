//! Krátké pohyby: tah se nakreslí, fajfka se odškrtne, lístek se přisune.
//! Všechno jen pro oko, text i klikání platí hned od prvního snímku.

use eframe::egui::emath::easing;
use eframe::egui::{Vec2, vec2};

use crate::marks::{Mark, Pen};
use crate::text::{self, Kind, Line};

/// Jak dlouho se mění drobnosti pod myší a jak dlouho se odkrývá paleta.
pub const BLINK: f32 = 0.12;
const TURN: f64 = 0.16;
const NOTICE: f64 = 0.18;

#[derive(Debug, Clone, Copy, PartialEq)]
enum What {
    /// Tah podle semínka, od kterého znaku se má dokreslit.
    Mark { seed: u32, from: usize },
    /// Podtržení nadpisu nebo políčko na řádku, který začíná tímhle znakem.
    Line(usize),
    Tick(usize),
}

#[derive(Debug, Clone, Copy)]
struct Move<T> {
    what: T,
    /// Čas prvního snímku, na kterém se to objeví. Než přijde, nic neutíká.
    since: Option<f64>,
    time: f64,
}

impl<T> Move<T> {
    fn new(what: T, time: f64) -> Self {
        Self { what, since: None, time }
    }

    fn progress(&self, now: f64) -> f32 {
        let since = self.since.unwrap_or(now);
        (((now - since) / self.time) as f32).clamp(0.0, 1.0)
    }
}

pub struct Motion {
    on: bool,
    now: f64,
    turn: Option<Move<Vec2>>,
    strokes: Vec<Move<What>>,
    palette: Option<Move<()>>,
}

impl Default for Motion {
    fn default() -> Self {
        Self { on: true, now: 0.0, turn: None, strokes: Vec::new(), palette: None }
    }
}

impl Motion {
    pub fn set_on(&mut self, on: bool) {
        self.on = on;
    }

    /// Začátek snímku. `true`: něco se hýbe a je potřeba další.
    pub fn advance(&mut self, now: f64) -> bool {
        self.now = now;
        if !self.on {
            self.turn = None;
            self.strokes.clear();
        }
        fn runs<T>(m: &mut Move<T>, now: f64) -> bool {
            m.since.get_or_insert(now);
            m.progress(now) < 1.0
        }
        self.strokes.retain_mut(|s| runs(s, now));
        self.turn.take_if(|t| !runs(t, now));
        let opening = self.on && self.palette.as_mut().is_some_and(|p| runs(p, now));
        opening || self.turn.is_some() || !self.strokes.is_empty()
    }

    // ------------------------------------------------------------ lístek

    /// Nový obsah okna přijede z `from`.
    pub fn turn(&mut self, from: Vec2) {
        self.turn = Some(Move::new(from, TURN));
    }

    /// Okno se právě ukazuje a má být celé hned.
    pub fn stop_turn(&mut self) {
        self.turn = None;
    }

    /// Posun a průhlednost obsahu okna.
    pub fn sheet(&self) -> (Vec2, f32) {
        self.turn.as_ref().map_or((Vec2::ZERO, 1.0), |t| arriving(t.progress(self.now), t.what))
    }

    /// Zpráva dole, která se ukázala v čase `since`. Vrací i to, jestli se ještě hýbe.
    pub fn notice(&self, since: f64) -> (Vec2, f32, bool) {
        let t = if self.on { ((self.now - since) / NOTICE).clamp(0.0, 1.0) as f32 } else { 1.0 };
        let (shift, opacity) = arriving(t, vec2(0.0, 10.0));
        (shift, opacity, t < 1.0)
    }

    /// Paleta nad výběrem. Průhlednost jí mění už samo egui.
    pub fn palette(&mut self, shown: bool) -> Vec2 {
        if !shown {
            self.palette = None;
            return Vec2::ZERO;
        }
        let now = self.now;
        let opening = self.palette.get_or_insert_with(|| Move { since: Some(now), ..Move::new((), BLINK as f64) });
        if self.on { arriving(opening.progress(now), vec2(0.0, 7.0)).0 } else { Vec2::ZERO }
    }

    // ------------------------------------------------------------ tahy

    /// Rozpohybuje všechno, co v nové podobě lístku přibylo.
    pub fn follow(&mut self, old: (&str, &[Mark]), new: (&str, &[Mark])) {
        for m in new.1 {
            let mut before = old.1.iter().filter(|o| o.seed == m.seed && o.pen == m.pen).peekable();
            let from = if before.peek().is_none() {
                m.start
            } else if old.0 != new.0 || before.clone().any(|o| o.start <= m.start && m.end <= o.end) {
                continue;
            } else {
                before.find(|o| o.start == m.start).map_or(m.start, |o| o.end)
            };
            self.draw_mark(m, from);
        }
        if old.0 != new.0 {
            self.follow_lines(old.0, new.0);
        }
    }

    pub fn draw_mark(&mut self, mark: &Mark, from: usize) {
        let base = if mark.pen == Pen::Circle { 0.3 } else { 0.16 };
        let time = (base + 0.007 * (mark.end - from) as f64).min(0.5);
        self.strokes.push(Move::new(What::Mark { seed: mark.seed, from }, time));
    }

    /// Porovná jen řádky, které se opravdu změnily. Ostatní se můžou posunout, ale ne kreslit znovu.
    fn follow_lines(&mut self, old: &str, new: &str) {
        let (a, b): (Vec<&str>, Vec<&str>) = (old.split('\n').collect(), new.split('\n').collect());
        let first = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
        let last = a[first..].iter().rev().zip(b[first..].iter().rev()).take_while(|(a, b)| a == b).count();
        let (old, new) = (text::lines(old), text::lines(new));
        let before = &old[first..old.len() - last];
        for (i, line) in new[first..new.len() - last].iter().enumerate() {
            let was = before.get(i).map_or(Kind::Plain, |l| l.kind);
            let (what, time) = match (was, line.kind) {
                (a, b) if a == b => continue,
                (_, Kind::Plain) => continue,
                (Kind::Todo { .. }, Kind::Todo { .. }) => (What::Tick(line.start), 0.2),
                _ => (What::Line(line.start), 0.26),
            };
            self.strokes.push(Move::new(what, time));
        }
    }

    fn drawn(&self, what: impl Fn(What) -> bool) -> f32 {
        let found = self.strokes.iter().rev().find(|s| what(s.what));
        found.map_or(1.0, |s| easing::quadratic_out(s.progress(self.now)))
    }

    /// Ke kterému znaku už je tah dokreslený.
    pub fn reach(&self, mark: &Mark) -> f32 {
        let wanted = |w: What| matches!(w, What::Mark { seed, .. } if seed == mark.seed);
        let from = self.strokes.iter().rev().find_map(|s| match s.what {
            What::Mark { from, .. } if wanted(s.what) => Some(from as f32),
            _ => None,
        });
        from.map_or(f32::INFINITY, |from| from + (mark.end as f32 - from) * self.drawn(wanted))
    }

    /// Kolik je hotového z podtržení nadpisu nebo z políčka.
    pub fn line(&self, line: &Line) -> f32 {
        self.drawn(|w| w == What::Line(line.start))
    }

    /// Kolik je vidět z fajfky. Při odškrtnutí zpátky se zase smaže.
    pub fn check(&self, line: &Line) -> f32 {
        let t = self.drawn(|w| w == What::Tick(line.start));
        if line.kind == (Kind::Todo { done: true }) { t } else { 1.0 - t }
    }
}

fn arriving(t: f32, from: Vec2) -> (Vec2, f32) {
    let t = easing::cubic_out(t);
    (from * (1.0 - t), 0.15 + 0.85 * t)
}
