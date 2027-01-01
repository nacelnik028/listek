//! Ovládání celé aplikace bez okna: klávesy, myš a soubory na disku.

use eframe::egui::epaint::ColorMode;
use eframe::egui::{Color32, Event, Key, Modifiers, Pos2, Rect, Shape, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use listek::marks::Pen;
use listek::notebook::{Command, Notebook};
use listek::paper;
use listek::settings::{Settings, Writing};
use listek::store::Store;
use tempfile::TempDir;

/// Tak, jak Ctrl hlásí skutečná klávesnice ve Windows.
const CTRL: Modifiers = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };

struct App {
    dir: TempDir,
    h: Harness<'static, Notebook>,
}

impl App {
    fn new(notes: &[&str]) -> Self {
        Self::with_step(notes, 0.1)
    }

    /// Kratší krok mezi snímky, aby byly vidět animace.
    fn with_step(notes: &[&str], dt: f32) -> Self {
        let dir = tempfile::tempdir().unwrap();
        for (i, text) in notes.iter().enumerate() {
            let path = dir.path().join(format!("2026-12-{:02} 10.00.00.txt", i + 1));
            std::fs::write(&path, text).unwrap();
            let when = std::time::SystemTime::now() - std::time::Duration::from_secs(9000 - i as u64 * 60);
            std::fs::File::options().write(true).open(&path).unwrap().set_modified(when).unwrap();
        }
        let notebook = Notebook::new(Store::open(dir.path()).unwrap(), Settings::default());
        let h = Harness::builder()
            .with_size(vec2(520.0, 420.0))
            .with_step_dt(dt)
            .with_context_setup(|ctx| paper::apply_writing(ctx, Writing::Hand))
            .build_ui_state(|ui, nb: &mut Notebook| nb.ui(ui), notebook);
        let mut app = Self { dir, h };
        app.steps(3);
        app
    }

    fn steps(&mut self, n: usize) {
        self.h.run_steps(n);
    }

    fn write(&mut self, text: &str) {
        self.h.event(Event::Text(text.into()));
        self.steps(2);
    }

    fn press(&mut self, modifiers: Modifiers, key: Key) {
        self.h.key_press_modifiers(modifiers, key);
        self.steps(3);
    }

    fn click(&mut self, label: &str) {
        self.h.get_by_label(label).click();
        self.steps(4);
    }

    fn nb(&self) -> &Notebook {
        self.h.state()
    }

    fn hidden(&self) -> bool {
        self.nb().commands.contains(&Command::Hide)
    }

    fn saved(&self) -> Vec<String> {
        Store::open(self.dir.path()).unwrap().notes().iter().map(|n| n.text.clone()).collect()
    }

    /// Vodorovný rozsah toho, co je nakreslené danou barvou, a kde svisle začíná.
    fn painted(&self, color: Color32) -> Option<Rect> {
        fn visit(shape: &Shape, color: Color32, found: &mut Option<Rect>) {
            let mut add = |r: Rect| *found = Some(found.map_or(r, |f| f.union(r)));
            match shape {
                Shape::Vec(v) => v.iter().for_each(|s| visit(s, color, found)),
                Shape::Mesh(m) => m.vertices.iter().filter(|v| v.color == color).for_each(|v| add(Rect::from_pos(v.pos))),
                Shape::Path(p) if p.stroke.color == ColorMode::Solid(color) => {
                    p.points.iter().for_each(|p| add(Rect::from_pos(*p)));
                }
                _ => {}
            }
        }
        let mut found = None;
        self.h.output().shapes.iter().for_each(|s| visit(&s.shape, color, &mut found));
        found
    }

    /// Místo a průhlednost napsaného textu, který obsahuje `needle`.
    fn written(&self, needle: &str) -> Option<(Pos2, f32)> {
        fn visit(shape: &Shape, needle: &str) -> Option<(Pos2, f32)> {
            match shape {
                Shape::Vec(v) => v.iter().find_map(|s| visit(s, needle)),
                Shape::Text(t) if t.galley.text().contains(needle) => {
                    let letters = t.galley.rows.iter().flat_map(|r| &r.visuals.mesh.vertices);
                    Some((t.pos, letters.map(|v| v.color.a()).max()? as f32 / 255.0))
                }
                _ => None,
            }
        }
        self.h.output().shapes.iter().find_map(|s| visit(&s.shape, needle))
    }

    /// Nic se nehýbe, další snímek může počkat.
    fn rests(&self) -> bool {
        self.h.output().viewport_output.values().all(|v| v.repaint_delay.as_millis() > 30)
    }

    fn pens(&self) -> Vec<(usize, usize, Pen)> {
        self.nb().marks().iter().map(|m| (m.start, m.end, m.pen)).collect()
    }
}

#[test]
fn write_and_escape_saves_and_hides() {
    let mut a = App::new(&[]);
    a.write("mléko");
    a.press(Modifiers::NONE, Key::Escape);
    assert_eq!(a.saved(), ["mléko"]);
    assert!(a.hidden());
}

#[test]
fn escape_on_blank_page_leaves_no_file() {
    let mut a = App::new(&[]);
    a.press(Modifiers::NONE, Key::Escape);
    assert!(a.hidden());
    assert!(a.saved().is_empty());
}

#[test]
fn text_saves_itself_after_a_pause() {
    let mut a = App::new(&[]);
    a.write("nezavřu okno");
    a.steps(10);
    assert_eq!(a.saved(), ["nezavřu okno"]);
    assert!(!a.hidden());
}

#[test]
fn new_page_keeps_the_previous_one() {
    let mut a = App::new(&[]);
    a.write("první");
    a.press(CTRL, Key::N);
    assert_eq!(a.nb().text(), "");
    a.write("druhá");
    a.press(Modifiers::NONE, Key::Escape);
    let mut saved = a.saved();
    saved.sort();
    assert_eq!(saved, ["druhá", "první"]);
}

#[test]
fn hotkey_gives_a_blank_page_ready_for_typing() {
    let mut a = App::new(&["stará"]);
    a.press(CTRL, Key::F);
    a.h.state_mut().new_page();
    a.steps(3);
    a.write("hned píšu");
    assert_eq!(a.nb().text(), "hned píšu");
}

#[test]
fn search_opens_note_and_typing_continues_there() {
    let mut a = App::new(&["Recept na štrúdl", "Nákup"]);
    a.press(CTRL, Key::F);
    a.write("strudl");
    a.press(Modifiers::NONE, Key::Enter);
    assert_eq!(a.nb().text(), "Recept na štrúdl");
    a.write(" od babičky");
    assert_eq!(a.nb().text(), "Recept na štrúdl od babičky");
}

#[test]
fn arrows_choose_in_the_list() {
    let mut a = App::new(&["nejstarší", "prostřední", "nejnovější"]);
    a.press(CTRL, Key::F);
    a.press(Modifiers::NONE, Key::ArrowDown);
    a.press(Modifiers::NONE, Key::Enter);
    assert_eq!(a.nb().text(), "prostřední");
}

#[test]
fn clicking_in_the_list_opens_the_note() {
    let mut a = App::new(&["Nákup\nmléko", "Wifi"]);
    a.click("Všechny lístky");
    a.click("Nákup");
    assert_eq!(a.nb().text(), "Nákup\nmléko");
}

#[test]
fn search_without_result_starts_a_note() {
    let mut a = App::new(&["Nákup"]);
    a.press(CTRL, Key::F);
    a.write("Zavolat Petrovi");
    a.press(Modifiers::NONE, Key::Enter);
    assert_eq!(a.nb().text(), "Zavolat Petrovi");
    a.press(Modifiers::NONE, Key::Escape);
    assert!(a.saved().contains(&"Zavolat Petrovi".to_string()));
}

#[test]
fn escape_in_the_list_only_goes_back() {
    let mut a = App::new(&["Nákup"]);
    a.press(CTRL, Key::F);
    a.press(Modifiers::NONE, Key::Escape);
    assert!(!a.hidden());
    a.write("píšu dál");
    assert_eq!(a.nb().text(), "píšu dál");
}

#[test]
fn shortcut_highlights_selection_and_saves_it() {
    let mut a = App::new(&[]);
    a.write("důležité");
    a.press(CTRL, Key::A);
    a.press(CTRL, Key::Num1);
    assert_eq!(a.pens(), [(0, 8, Pen::Yellow)]);
    a.press(Modifiers::NONE, Key::Escape);
    assert_eq!(Store::open(a.dir.path()).unwrap().notes()[0].marks.len(), 1);
}

#[test]
fn shortcut_without_selection_marks_the_word() {
    let mut a = App::new(&[]);
    a.write("malý kůň");
    a.press(CTRL, Key::Num6);
    assert_eq!(a.pens(), [(5, 8, Pen::Strike)]);
}

#[test]
fn czech_number_row_works_and_does_not_zoom() {
    let mut a = App::new(&[]);
    a.write("slovo");
    a.h.event(Event::Key { key: Key::Plus, physical_key: Some(Key::Num1), pressed: true, repeat: false, modifiers: CTRL });
    a.steps(3);
    assert_eq!(a.pens(), [(0, 5, Pen::Yellow)]);
    assert_eq!(a.nb().settings.zoom, 1.0);
}

#[test]
fn pens_appear_over_selection_and_can_be_clicked() {
    let mut a = App::new(&[]);
    a.write("růžový text");
    assert!(a.h.query_by_label("Růžová").is_none());
    a.press(CTRL, Key::A);
    a.click("Růžová");
    assert_eq!(a.pens(), [(0, 11, Pen::Pink)]);
    a.write("!");
    assert_eq!(a.nb().text(), "růžový text!");
}

#[test]
fn eraser_removes_marks() {
    let mut a = App::new(&[]);
    a.write("text");
    a.press(CTRL, Key::Num1);
    a.press(CTRL, Key::Num5);
    a.press(CTRL, Key::A);
    a.click("Guma");
    assert!(a.pens().is_empty());
}

#[test]
fn undo_takes_back_highlight_then_text() {
    let mut a = App::new(&[]);
    a.write("první");
    a.steps(15);
    a.write(" druhé");
    a.steps(15);
    a.press(CTRL, Key::Num3);
    assert_eq!(a.pens(), [(6, 11, Pen::Green)]);
    a.press(CTRL, Key::Z);
    assert!(a.pens().is_empty());
    assert_eq!(a.nb().text(), "první druhé");
    a.press(CTRL, Key::Z);
    assert_eq!(a.nb().text(), "první");
    a.press(CTRL, Key::Y);
    a.press(CTRL, Key::Y);
    assert_eq!(a.pens(), [(6, 11, Pen::Green)]);
}

#[test]
fn deleting_marked_text_and_undo_brings_the_mark_back() {
    let mut a = App::new(&[]);
    a.write("heslo");
    a.press(CTRL, Key::Num1);
    a.steps(15);
    a.press(CTRL, Key::A);
    a.press(Modifiers::NONE, Key::Backspace);
    assert!(a.pens().is_empty());
    a.press(CTRL, Key::Z);
    assert_eq!(a.nb().text(), "heslo");
    assert_eq!(a.pens(), [(0, 5, Pen::Yellow)]);
}

#[test]
fn undo_never_reaches_into_another_note() {
    let mut a = App::new(&["jiná"]);
    a.write("tahle");
    a.steps(15);
    a.press(Modifiers::ALT, Key::ArrowLeft);
    assert_eq!(a.nb().text(), "jiná");
    a.press(CTRL, Key::Z);
    assert_eq!(a.nb().text(), "jiná");
}

#[test]
fn enter_continues_a_list() {
    let mut a = App::new(&[]);
    a.write("- mléko");
    a.press(Modifiers::NONE, Key::Enter);
    a.write("chleba");
    assert_eq!(a.nb().text(), "- mléko\n- chleba");
    a.press(Modifiers::NONE, Key::Enter);
    a.press(Modifiers::NONE, Key::Enter);
    a.write("konec");
    assert_eq!(a.nb().text(), "- mléko\n- chleba\nkonec");
}

#[test]
fn delete_can_be_taken_back() {
    let mut a = App::new(&[]);
    a.write("omylem");
    a.press(CTRL, Key::D);
    assert!(a.saved().is_empty());
    assert_eq!(a.nb().text(), "");
    a.click("Vrátit");
    assert_eq!(a.saved(), ["omylem"]);
    assert_eq!(a.nb().text(), "omylem");
}

#[test]
fn emptied_note_goes_to_the_bin_with_its_last_text() {
    let mut a = App::new(&["původní text"]);
    a.press(Modifiers::ALT, Key::ArrowLeft);
    a.press(CTRL, Key::A);
    a.press(Modifiers::NONE, Key::Backspace);
    a.steps(10);
    assert_eq!(a.saved(), ["původní text"]);
    a.press(Modifiers::NONE, Key::Escape);
    assert!(a.saved().is_empty());
    let bin = Store::open(a.dir.path().join("Koš")).unwrap();
    assert_eq!(bin.notes()[0].text, "původní text");
}

#[test]
fn flipping_goes_through_notes_in_order() {
    let mut a = App::new(&["starší", "novější"]);
    a.press(Modifiers::ALT, Key::ArrowLeft);
    assert_eq!(a.nb().text(), "novější");
    a.press(Modifiers::ALT, Key::ArrowLeft);
    assert_eq!(a.nb().text(), "starší");
    a.press(Modifiers::ALT, Key::ArrowLeft);
    assert_eq!(a.nb().text(), "starší");
    a.press(Modifiers::ALT, Key::ArrowRight);
    assert_eq!(a.nb().text(), "novější");
    a.press(Modifiers::ALT, Key::ArrowRight);
    assert_eq!(a.nb().text(), "");
}

#[test]
fn failed_save_keeps_window_and_text() {
    let mut a = App::new(&[]);
    let dir = a.dir.path().to_path_buf();
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::write(&dir, "na místě složky je soubor").unwrap();
    a.write("nesmí se ztratit");
    a.press(Modifiers::NONE, Key::Escape);
    assert!(!a.hidden());
    assert_eq!(a.nb().text(), "nesmí se ztratit");
    assert!(a.h.query_by_label_contains("Nejde uložit").is_some());
    std::fs::remove_file(&dir).unwrap();
    std::fs::create_dir(&dir).unwrap();
    a.press(Modifiers::NONE, Key::Escape);
    assert!(a.hidden());
    assert_eq!(a.saved(), ["nesmí se ztratit"]);
}

#[test]
fn outside_edit_shows_up_when_window_wakes() {
    let mut a = App::new(&["původní"]);
    a.press(Modifiers::ALT, Key::ArrowLeft);
    std::fs::write(a.dir.path().join("2026-12-01 10.00.00.txt"), "upraveno jinde").unwrap();
    a.h.state_mut().wake();
    a.steps(2);
    assert_eq!(a.nb().text(), "upraveno jinde");
}

#[test]
fn settings_change_the_shortcut() {
    let mut a = App::new(&[]);
    a.click("Nastavení");
    a.click("Ctrl+Shift+Mezerník");
    assert!(a.nb().commands.contains(&Command::PauseShortcut(true)));
    a.press(CTRL, Key::C);
    assert_eq!(a.nb().settings.shortcut, "control+shift+space");
    a.press(Modifiers::ALT, Key::Q);
    assert_eq!(a.nb().settings.shortcut, "alt+KeyQ");
    assert!(a.nb().commands.contains(&Command::ApplySettings));
    assert!(a.nb().commands.contains(&Command::PauseShortcut(false)));
}

#[test]
fn settings_toggle_autostart_and_on_top() {
    let mut a = App::new(&[]);
    a.click("Nastavení");
    a.click("Spouštět s Windows");
    a.click("Držet nad ostatními okny");
    assert!(a.nb().commands.contains(&Command::Autostart(true)));
    assert!(a.nb().settings.on_top);
}

#[test]
fn settings_show_the_version() {
    let mut a = App::new(&[]);
    a.h.state_mut().version = "Verze 0.1.7, aktualizuje se sama.".into();
    a.click("Nastavení");
    a.h.get_by_label("Verze 0.1.7, aktualizuje se sama.");
}

#[test]
fn keyboard_reaches_both_ends_of_the_text() {
    let mut a = App::new(&["první řádek\ndruhý"]);
    a.press(Modifiers::ALT, Key::ArrowLeft);
    a.press(CTRL, Key::Home);
    a.press(Modifiers::SHIFT, Key::End);
    a.press(CTRL, Key::Num2);
    assert_eq!(a.pens(), [(0, 11, Pen::Pink)]);
    a.press(CTRL, Key::End);
    a.write("!");
    assert_eq!(a.nb().text(), "první řádek\ndruhý!");
}

#[test]
fn circle_from_keyboard_and_strip() {
    let mut a = App::new(&[]);
    a.write("v pátek");
    a.press(CTRL, Key::Num7);
    assert_eq!(a.pens(), [(2, 7, Pen::Circle)]);
    a.press(CTRL, Key::A);
    a.click("Guma");
    a.press(CTRL, Key::A);
    a.click("Zakroužkovat");
    assert_eq!(a.pens(), [(0, 7, Pen::Circle)]);
}

#[test]
fn heading_keeps_the_cursor_and_can_be_undone() {
    let mut a = App::new(&[]);
    a.write("první\nNadpis");
    a.steps(15);
    a.press(CTRL, Key::Num8);
    a.write("!");
    assert_eq!(a.nb().text(), "první\n# Nadpis!");
    a.steps(15);
    a.press(CTRL, Key::Z);
    a.press(CTRL, Key::Z);
    assert_eq!(a.nb().text(), "první\nNadpis");
}

#[test]
fn heading_can_be_chosen_before_writing() {
    let mut a = App::new(&[]);
    a.press(CTRL, Key::Num8);
    a.write("Plán");
    a.press(Modifiers::NONE, Key::Enter);
    a.write("text");
    assert_eq!(a.nb().text(), "# Plán\ntext");
}

#[test]
fn unused_heading_leaves_no_file() {
    let mut a = App::new(&[]);
    a.press(CTRL, Key::Num8);
    a.press(Modifiers::NONE, Key::Escape);
    assert!(a.hidden());
    assert!(a.saved().is_empty());
    assert_eq!(a.nb().text(), "");
}

#[test]
fn writing_at_the_start_of_a_heading_stays_in_it() {
    let mut a = App::new(&["x\n# adpis"]);
    a.press(Modifiers::ALT, Key::ArrowLeft);
    a.press(Modifiers::NONE, Key::Home);
    a.write("N");
    assert_eq!(a.nb().text(), "x\n# Nadpis");
    a.press(Modifiers::NONE, Key::ArrowLeft);
    a.press(Modifiers::NONE, Key::ArrowLeft);
    a.write("y");
    assert_eq!(a.nb().text(), "xy\n# Nadpis");
}

#[test]
fn backspace_at_the_start_turns_a_heading_into_text() {
    let mut a = App::new(&["x\n# Nadpis"]);
    a.press(Modifiers::ALT, Key::ArrowLeft);
    a.press(Modifiers::NONE, Key::Home);
    a.press(Modifiers::NONE, Key::Backspace);
    assert_eq!(a.nb().text(), "x\nNadpis");
    a.press(Modifiers::NONE, Key::Backspace);
    assert_eq!(a.nb().text(), "xNadpis");
}

#[test]
fn box_is_ticked_by_click_and_writing_goes_on() {
    let mut a = App::new(&[]);
    a.write("mléko");
    a.press(CTRL, Key::Num9);
    assert_eq!(a.nb().text(), "[ ] mléko");
    a.click("mléko");
    assert_eq!(a.nb().text(), "[x] mléko");
    a.write("!");
    assert_eq!(a.nb().text(), "[x] mléko!");
    a.press(CTRL, Key::Enter);
    assert_eq!(a.nb().text(), "[ ] mléko!");
    a.press(Modifiers::NONE, Key::Escape);
    assert_eq!(a.saved(), ["[ ] mléko!"]);
}

#[test]
fn highlights_stay_on_their_words_when_lines_become_tasks() {
    let mut a = App::new(&[]);
    a.write("mléko\nchleba");
    a.press(CTRL, Key::Num1);
    a.press(CTRL, Key::A);
    a.click("Políčko");
    assert_eq!(a.nb().text(), "[ ] mléko\n[ ] chleba");
    assert_eq!(a.pens(), [(14, 20, Pen::Yellow)]);
    a.press(CTRL, Key::A);
    a.click("Nadpis");
    assert_eq!(a.nb().text(), "# mléko\n# chleba");
    assert_eq!(a.pens(), [(10, 16, Pen::Yellow)]);
}

#[test]
fn box_reacts_to_a_slow_human_click() {
    for (frames, shake) in [(1, 0.0), (3, 0.0), (3, 2.0)] {
        let mut a = App::new(&["[ ] mléko\n[ ] chleba"]);
        a.press(Modifiers::ALT, Key::ArrowLeft);
        let at = a.h.get_by_label("mléko").rect().center();
        let button = |pressed, pos| Event::PointerButton {
            pos,
            button: eframe::egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        a.h.event(Event::PointerMoved(at));
        a.steps(frames);
        a.h.event(button(true, at));
        a.steps(frames);
        let end = at + vec2(shake, 0.0);
        a.h.event(Event::PointerMoved(end));
        a.h.event(button(false, end));
        a.steps(3);
        assert_eq!(a.nb().text(), "[x] mléko\n[ ] chleba", "{frames} snímků, posun {shake}");
        a.write("!");
        assert_eq!(a.nb().text(), "[x] mléko\n[ ] chleba!");
    }
}

#[test]
fn hints_fit_into_the_window() {
    fn right_edge(shape: &eframe::egui::Shape) -> f32 {
        match shape {
            eframe::egui::Shape::Text(t) => t.visual_bounding_rect().right(),
            eframe::egui::Shape::Vec(v) => v.iter().map(right_edge).fold(0.0, f32::max),
            _ => 0.0,
        }
    }
    let mut a = App::new(&[]);
    a.h.state_mut().shortcut_error =
        Some("Zkratku Ctrl+Shift+Mezerník už má jiný program, změň ji v Nastavení.".into());
    for width in [520.0, 400.0] {
        a.h.set_size(vec2(width, 420.0));
        a.steps(3);
        let right = a.h.output().shapes.iter().map(|s| right_edge(&s.shape)).fold(0.0, f32::max);
        assert!(right > 100.0 && right <= width, "text sahá do {right} z {width}");
    }
}

#[test]
fn box_can_be_clicked_again_and_again() {
    let mut a = App::new(&["[ ] mléko\nkonec"]);
    a.press(Modifiers::ALT, Key::ArrowLeft);
    let at = a.h.get_by_label("mléko").rect().center();
    let mut done = false;
    for hold in [1, 2, 1, 3, 1, 1] {
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: eframe::egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        a.h.event(Event::PointerMoved(at));
        a.steps(1);
        a.h.event(button(true));
        a.steps(hold);
        a.h.event(button(false));
        a.steps(1);
        a.h.event(Event::PointerGone);
        a.steps(9);
        done = !done;
        let expected = if done { "[x] mléko\nkonec" } else { "[ ] mléko\nkonec" };
        assert_eq!(a.nb().text(), expected, "držení {hold}");
        assert_eq!(a.saved(), [expected]);
    }
}

fn yellow(a: &App) -> Color32 {
    paper::Palette::of(&a.h.ctx).pen(Pen::Yellow).gamma_multiply(0.88)
}

fn red(a: &App) -> Color32 {
    paper::Palette::of(&a.h.ctx).red
}

#[test]
fn highlight_is_drawn_like_by_hand_and_then_rests() {
    let mut a = App::with_step(&[], 0.02);
    a.write("zvýrazněná slova");
    a.steps(60);
    a.press(CTRL, Key::A);
    a.h.key_press_modifiers(CTRL, Key::Num1);
    let widths: Vec<f32> = (0..40)
        .map(|_| {
            a.steps(1);
            a.painted(yellow(&a)).map_or(0.0, |r| r.width())
        })
        .collect();
    let whole = widths[39];
    assert!(whole > 100.0, "{widths:?}");
    assert!(widths.windows(2).all(|w| w[0] <= w[1]), "{widths:?}");
    assert!(widths.iter().filter(|w| **w > 0.0 && **w < whole).count() >= 5, "{widths:?}");
    a.steps(60);
    assert!(a.rests());
}

#[test]
fn circle_and_tick_are_drawn_too() {
    let mut a = App::with_step(&["termín v pátek", "[ ] mléko"], 0.02);
    a.press(Modifiers::ALT, Key::ArrowLeft);
    a.steps(40);
    assert_eq!(a.painted(red(&a)), None);
    a.press(CTRL, Key::Enter);
    let first = a.painted(red(&a)).expect("fajfka se kreslí").width();
    a.steps(40);
    assert!(a.painted(red(&a)).unwrap().width() > first);

    a.press(Modifiers::ALT, Key::ArrowLeft);
    a.steps(40);
    a.h.key_press_modifiers(CTRL, Key::Num7);
    a.steps(2);
    let first = a.painted(red(&a)).expect("kroužek se kreslí").width();
    a.steps(60);
    let whole = a.painted(red(&a)).unwrap().width();
    assert!(whole > first + 10.0, "{first} {whole}");
    assert!(a.rests());
}

#[test]
fn note_slides_in_from_its_side() {
    let mut a = App::with_step(&["druhý", "první"], 0.02);
    for (key, text, from_left) in
        [(Key::ArrowLeft, "první", true), (Key::ArrowLeft, "druhý", true), (Key::ArrowRight, "první", false)]
    {
        a.h.key_press_modifiers(Modifiers::ALT, key);
        a.steps(1);
        let (start, faint) = a.written(text).unwrap();
        a.steps(60);
        let (end, full) = a.written(text).unwrap();
        assert_eq!(start.x < end.x, from_left, "{text}: {start} {end}");
        assert!(faint < 0.9 && full == 1.0, "{text}: {faint} {full}");
        assert!(a.rests());
    }
}

#[test]
fn sliding_note_can_be_written_into_at_once() {
    let mut a = App::with_step(&["lístek"], 0.02);
    a.h.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
    a.h.event(Event::Text("!".into()));
    a.steps(1);
    assert_eq!(a.nb().text(), "lístek!");
    assert!(!a.rests());
}

#[test]
fn everything_comes_to_rest() {
    let mut a = App::with_step(&["starší lístek"], 0.02);
    for what in ["Nastavení", "Zpátky", "Všechny lístky", "starší lístek", "Smazat"] {
        a.click(what);
        a.steps(60);
        assert!(a.rests(), "po kliknutí na {what}");
    }
    a.write("text");
    a.press(CTRL, Key::A);
    a.steps(60);
    assert!(a.rests(), "s otevřenou paletou");
}

#[test]
fn without_animations_everything_is_there_at_once() {
    let mut a = App::with_step(&["jiný"], 0.02);
    a.h.state_mut().lively = false;
    a.write("slovo");
    a.steps(60);
    a.h.key_press_modifiers(CTRL, Key::Num1);
    a.steps(1);
    let first = a.painted(yellow(&a));
    a.steps(60);
    assert!(first.is_some());
    assert_eq!(first, a.painted(yellow(&a)));
    a.h.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
    a.steps(1);
    let first = a.written("jiný");
    a.steps(60);
    assert_eq!(first, a.written("jiný"));
}

#[test]
fn phone_is_connected_from_settings() {
    let mut a = App::new(&[]);
    a.click("Nastavení");
    a.click("Připojit mobil");
    assert!(a.nb().commands.contains(&Command::Phone(true)));
    a.h.state_mut().phone.code = Some("LISTEK1:192.168.1.20:47821:ABC:DEF".into());
    a.steps(3);
    a.h.get_by_label("QR kód pro mobil");
    assert!(a.h.query_by_label_contains("Spojeno").is_none());
    a.h.state_mut().phone.device = Some("Pixel 8".into());
    a.steps(3);
    a.h.get_by_label_contains("Spojeno s mobilem Pixel 8");
    a.click("Odpojit mobil");
    assert!(a.nb().commands.contains(&Command::Phone(false)));
}

#[test]
fn failed_connection_says_why() {
    let mut a = App::new(&[]);
    a.click("Nastavení");
    a.click("Připojit mobil");
    a.h.state_mut().phone.problem = Some("Počítač není v žádné síti.".into());
    a.steps(3);
    a.h.get_by_label("Počítač není v žádné síti.");
}

#[test]
fn change_from_the_phone_shows_up_and_keeps_the_cursor() {
    let mut a = App::new(&["mléko\nchleba"]);
    a.press(Modifiers::ALT, Key::ArrowLeft);
    a.press(CTRL, Key::Home);
    a.press(Modifiers::NONE, Key::End);
    let path = a.dir.path().join("2026-12-01 10.00.00.txt");
    std::fs::write(&path, "mléko\nchleba\nmáslo").unwrap();
    a.h.state_mut().synced();
    a.steps(3);
    assert_eq!(a.nb().text(), "mléko\nchleba\nmáslo");
    a.write("!");
    assert_eq!(a.nb().text(), "mléko!\nchleba\nmáslo");
    // Rozepsaný text má přednost, podoba z mobilu zůstane vedle.
    std::fs::write(&path, "z mobilu").unwrap();
    a.h.state_mut().synced();
    a.steps(20);
    let mut saved = a.saved();
    saved.sort();
    assert_eq!(saved, ["mléko!\nchleba\nmáslo", "z mobilu"]);
}

#[test]
fn note_deleted_on_the_phone_leaves_the_page() {
    let mut a = App::new(&["zbytečný"]);
    a.press(Modifiers::ALT, Key::ArrowLeft);
    std::fs::remove_file(a.dir.path().join("2026-12-01 10.00.00.txt")).unwrap();
    a.h.state_mut().synced();
    a.steps(3);
    assert_eq!(a.nb().text(), "");
}
