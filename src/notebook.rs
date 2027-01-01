//! Celé chování zápisníku: stránka, seznam lístků a nastavení.
//! O okno, lištu a zkratku se stará `shell`, který plní `commands`.

use std::ops::Range;

use chrono::{DateTime, Local};
use eframe::egui::emath::TSTransform;
use eframe::egui::text::{CCursor, CCursorRange, LayoutJob};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::util::undoer::Undoer;
use eframe::egui::{
    self, Align2, Event, Id, Key, Modifiers, Pos2, Rect, Shape, TextEdit, Ui, UiBuilder, Vec2, pos2,
    vec2,
};
use global_hotkey::hotkey::HotKey;

use crate::marks::{self, Mark, Pen};
use crate::motion::{self, Motion};
use crate::paper::{self, Grain, LINE, Palette, TEXT_LEFT, line_format};
use crate::search::{self, Hit};
use crate::settings::{Paper, Settings, Writing};
use crate::store::{Saved, Store, Trashed};
use crate::text::{Edit, Kind};
use crate::widgets::{PAD, SWATCH, TOOLS, Tool, check, drawn, pen_button, pen_label, qr_code, tool_swatch};
use crate::{dates, shortcut, text};

const SAVE_DELAY: f64 = 0.4;
const RETRY_DELAY: f64 = 3.0;
const TOAST_TIME: f64 = 10.0;
const FOOTER: f32 = 42.0;
const RIGHT: f32 = 20.0;
const DIGITS: [Key; 9] = [
    Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9,
];
/// Odkud přijíždí lístek z jiného místa než ze sousední stránky.
const RISE: Vec2 = vec2(0.0, 10.0);
/// Nápověda na prázdné stránce má jedno slovo zvýrazněné.
const SAMPLE: Mark = Mark { start: 0, end: 0, pen: Pen::Yellow, seed: 11 };
const ZOOM: std::ops::RangeInclusive<f32> = 0.6..=3.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Hide,
    OpenFolder,
    /// Uložit `settings` a promítnout je do okna a zkratky.
    ApplySettings,
    Autostart(bool),
    /// Po dobu zadávání nové zkratky ta stará nesmí zasahovat.
    PauseShortcut(bool),
    /// Začít nebo přestat čekat na mobil v domácí síti.
    Phone(bool),
}

/// Spojení s mobilem tak, jak ho má vidět člověk. Vyplňuje ho `shell`.
#[derive(Debug, Clone, Default)]
pub struct Phone {
    /// Obsah QR kódu. Dokud není, počítač na mobil nečeká.
    pub code: Option<String>,
    pub device: Option<String>,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum View {
    Page,
    List,
    Settings,
    Phone,
}

/// To, co jde vrátit přes Ctrl+Z.
#[derive(Debug, Clone, PartialEq, Default)]
struct Page {
    text: String,
    marks: Vec<Mark>,
}

impl Page {
    fn is_blank(&self) -> bool {
        text::is_blank(&self.text)
    }

    /// Nahradí úsek textu. Vrací, kam se tím posunulo místo `at`.
    fn replace(&mut self, (range, new): Edit, at: usize) -> usize {
        let byte = |i: usize| self.text.char_indices().nth(i).map_or(self.text.len(), |(b, _)| b);
        let bytes = byte(range.start)..byte(range.end);
        self.text.replace_range(bytes, &new);
        let inserted = new.chars().count();
        marks::replace(&mut self.marks, range.clone(), inserted);
        if at >= range.end { at - range.len() + inserted } else { at.min(range.start + inserted) }
    }
}

struct Toast {
    text: String,
    trashed: Option<Trashed>,
    until: f64,
}

pub struct Notebook {
    pub settings: Settings,
    pub commands: Vec<Command>,
    pub autostart: bool,
    pub shortcut_error: Option<String>,
    /// Windows mají zapnuté animace.
    pub lively: bool,
    pub phone: Phone,
    /// Řádek o verzi a aktualizacích do Nastavení.
    pub version: String,

    store: Store,
    view: View,
    time: f64,

    id: String,
    page: Page,
    undoer: Undoer<Page>,
    dirty: bool,
    save_at: f64,
    /// Mění se s každou otevřenou stránkou, aby si pole nepletlo jejich stav.
    editor: u64,
    selection: Range<usize>,
    /// Pohyblivý konec výběru, tedy místo, kde bliká kurzor.
    caret: usize,
    place_cursor: Option<usize>,
    take_focus: bool,

    query: String,
    hits: Vec<Hit>,
    chosen: usize,
    scroll_to_chosen: bool,
    list_offset: f32,

    toast: Option<Toast>,
    error: Option<String>,
    capturing: bool,
    capture_error: Option<&'static str>,

    motion: Motion,
    animated: Option<bool>,
    /// Kolikrát se otevřel seznam, aby si nepamatoval pohyby z minula.
    listing: u32,

    grain: Option<Grain>,
    writing: Option<Writing>,
    paper: Option<Paper>,
}

impl Notebook {
    pub fn new(store: Store, settings: Settings) -> Self {
        let id = store.new_id(now());
        let mut motion = Motion::default();
        motion.draw_mark(&SAMPLE, 0);
        Self {
            settings,
            commands: Vec::new(),
            autostart: false,
            shortcut_error: None,
            lively: true,
            phone: Phone::default(),
            version: String::new(),
            store,
            view: View::Page,
            time: 0.0,
            id,
            page: Page::default(),
            undoer: Undoer::default(),
            dirty: false,
            save_at: 0.0,
            editor: 0,
            selection: 0..0,
            caret: 0,
            place_cursor: Some(0),
            take_focus: true,
            query: String::new(),
            hits: Vec::new(),
            chosen: 0,
            scroll_to_chosen: false,
            list_offset: 0.0,
            toast: None,
            error: None,
            capturing: false,
            capture_error: None,
            motion,
            animated: None,
            listing: 0,
            grain: None,
            writing: None,
            paper: None,
        }
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn text(&self) -> &str {
        &self.page.text
    }

    pub fn marks(&self) -> &[Mark] {
        &self.page.marks
    }

    // ------------------------------------------------------------ lístky

    fn start(&mut self, id: String, page: Page) {
        self.place_cursor = Some(page.text.chars().count());
        self.id = id;
        self.undoer = Undoer::default();
        self.undoer.add_undo(&page);
        self.page = page;
        self.dirty = false;
        self.editor += 1;
        self.selection = 0..0;
        self.take_focus = true;
        self.view = View::Page;
    }

    fn start_blank(&mut self) {
        self.start(self.store.new_id(now()), Page::default());
        self.motion.draw_mark(&SAMPLE, 0);
    }

    /// Prázdná stránka připravená k psaní. Rozepsaný lístek se nejdřív uloží.
    pub fn new_page(&mut self) {
        self.stop_capturing();
        if self.leave() {
            let _ = self.store.refresh();
            self.start_blank();
            self.motion.turn(RISE);
        }
    }

    /// Okno se ukazuje a musí být hned celé, bez přisouvání.
    pub fn appear(&mut self) {
        self.motion.stop_turn();
    }

    /// Okno se znovu ukazuje: převezme, co se ve složce mezitím změnilo.
    pub fn wake(&mut self) {
        self.take_focus = true;
        self.synced();
    }

    /// Soubory změnil mobil nebo jiný program. Rozepsaný text se musí uložit ještě před
    /// načtením, po něm už by se nepoznalo, že pod ním někdo lístek změnil.
    pub fn synced(&mut self) {
        if self.dirty && !self.page.is_blank() && !self.flush() {
            return;
        }
        let _ = self.store.refresh();
        if self.view == View::List {
            self.find();
        }
        if self.dirty || self.page.is_blank() {
            return;
        }
        let (view, focus) = (self.view, self.take_focus);
        match self.store.get(&self.id) {
            Some(n) if n.text != self.page.text || n.marks != self.page.marks => {
                let page = Page { text: n.text.clone(), marks: n.marks.clone() };
                let caret = self.caret.min(page.text.chars().count());
                self.start(self.id.clone(), page);
                self.place_cursor = Some(caret);
            }
            Some(_) => return,
            None => self.start_blank(),
        }
        self.view = view;
        self.take_focus = focus || view == View::Page;
    }

    pub fn hide(&mut self) {
        self.stop_capturing();
        if self.leave() {
            if self.page.is_blank() {
                self.start_blank();
            }
            self.view = View::Page;
            self.take_focus = true;
            self.motion.stop_turn();
            self.commands.push(Command::Hide);
        }
    }

    /// Uloží stránku před odchodem z ní. `false`: nejde to a text musí zůstat na očích.
    pub fn leave(&mut self) -> bool {
        if !self.page.is_blank() {
            return self.flush();
        }
        self.dirty = false;
        if self.store.get(&self.id).is_none() {
            return true;
        }
        // Všechno smazané ručně: do koše jde poslední uložená podoba.
        self.move_to_trash()
    }

    fn flush(&mut self) -> bool {
        match self.store.save(&self.id, &self.page.text, &self.page.marks) {
            Ok(saved) => {
                self.dirty = false;
                self.error = None;
                if let Saved::Conflict { new_id } = saved {
                    self.id = new_id;
                    self.say("Lístek se mezitím změnil jinde. Tohle je tvoje verze, ta druhá zůstala vedle.");
                }
                true
            }
            Err(e) => self.fail("Nejde uložit", &e),
        }
    }

    fn fail(&mut self, what: &str, error: &std::io::Error) -> bool {
        self.error = Some(format!("{what}: {error}"));
        self.save_at = self.time + RETRY_DELAY;
        self.view = View::Page;
        false
    }

    /// Krátká zpráva dole na stránce.
    pub fn say(&mut self, text: &str) {
        self.toast = Some(Toast { text: text.into(), trashed: None, until: self.time + TOAST_TIME });
    }

    fn open(&mut self, id: &str) {
        if !self.leave() {
            return;
        }
        if let Some(note) = self.store.get(id) {
            let page = Page { text: note.text.clone(), marks: note.marks.clone() };
            self.start(id.to_owned(), page);
        }
    }

    fn delete(&mut self) {
        if self.page.is_blank() && self.store.get(&self.id).is_none() {
            return;
        }
        if self.leave() && (self.store.get(&self.id).is_none() || self.move_to_trash()) {
            self.start_blank();
            self.motion.turn(RISE);
        }
    }

    fn move_to_trash(&mut self) -> bool {
        self.trash(&self.id.clone())
    }

    fn trash(&mut self, id: &str) -> bool {
        match self.store.trash(id) {
            Ok(trashed) => {
                self.say("Lístek je v koši.");
                if let Some(t) = &mut self.toast {
                    t.trashed = Some(trashed);
                }
                true
            }
            Err(e) => self.fail("Nejde smazat", &e),
        }
    }

    fn restore(&mut self) {
        let Some(trashed) = self.toast.take().and_then(|t| t.trashed) else { return };
        match self.store.restore(&trashed) {
            Ok(_) if self.view == View::List => self.find(),
            Ok(id) => {
                self.open(&id);
                self.motion.turn(-RISE);
            }
            Err(e) => {
                self.fail("Nejde vrátit", &e);
            }
        }
    }

    fn neighbour(&self, older: bool) -> Option<&str> {
        let notes = self.store.notes();
        let here = notes.iter().position(|n| n.id == self.id);
        let index = match (here, older) {
            (None, true) => 0,
            (None, false) | (Some(0), false) => return None,
            (Some(i), true) => i + 1,
            (Some(i), false) => i - 1,
        };
        notes.get(index).map(|n| n.id.as_str())
    }

    fn flip(&mut self, older: bool) {
        if !self.leave() {
            return;
        }
        if let Some(id) = self.neighbour(older).map(str::to_owned) {
            self.open(&id);
        } else if !older {
            self.start_blank();
        } else {
            return;
        }
        self.motion.turn(vec2(if older { -18.0 } else { 18.0 }, 0.0));
    }

    // ------------------------------------------------------------ úpravy textu

    fn changed(&mut self) {
        self.dirty = true;
        self.save_at = self.time + SAVE_DELAY;
    }

    fn use_tool(&mut self, tool: Tool) {
        let kind = match tool {
            Tool::Pen(pen) => return self.mark(Some(pen)),
            Tool::Eraser => return self.mark(None),
            Tool::Heading => Kind::Heading,
            Tool::Todo => Kind::Todo { done: false },
        };
        self.edit(text::toggle_kind(&self.page.text, self.selection.clone(), kind));
    }

    /// `None` je guma.
    fn mark(&mut self, pen: Option<Pen>) {
        let mut range = text::trim_range(&self.page.text, self.selection.clone());
        range.start = text::visible_cursor(&self.page.text, range.start, false);
        if range.is_empty() {
            range = text::word_at(&self.page.text, self.selection.end);
        }
        if range.is_empty() {
            return;
        }
        self.undoer.add_undo(&self.page);
        let (end, before) = (range.end, self.page.clone());
        match pen {
            Some(pen) => marks::toggle(&mut self.page.marks, range, pen, paper::fresh_seed()),
            None => marks::erase(&mut self.page.marks, range),
        }
        self.undoer.add_undo(&self.page);
        self.animate_from(&before);
        // Výběr zrušíme, aby bylo vidět, co vzniklo.
        self.place_cursor = Some(end);
        self.take_focus = true;
        self.changed();
    }

    /// Provede úpravy jako jeden krok pro Ctrl+Z.
    fn edit(&mut self, edits: Vec<Edit>) {
        if edits.is_empty() {
            return;
        }
        self.undoer.add_undo(&self.page);
        let before = self.page.clone();
        let mut cursor = self.selection.end;
        for edit in edits {
            cursor = self.page.replace(edit, cursor);
        }
        self.animate_from(&before);
        self.undoer.add_undo(&self.page);
        self.place_cursor = Some(cursor);
        self.take_focus = true;
        self.changed();
    }

    fn undo(&mut self, back: bool) {
        let step = if back { self.undoer.undo(&self.page) } else { self.undoer.redo(&self.page) };
        let Some(page) = step.cloned() else { return };
        let same = page.text.chars().rev().zip(self.page.text.chars().rev()).take_while(|(a, b)| a == b).count();
        if page.text != self.page.text {
            self.place_cursor = Some(page.text.chars().count() - same);
        }
        let before = std::mem::replace(&mut self.page, page);
        self.animate_from(&before);
        self.changed();
    }

    fn animate_from(&mut self, before: &Page) {
        self.motion.follow((&before.text, &before.marks), (&self.page.text, &self.page.marks));
    }

    fn find(&mut self) {
        self.hits = search::search(self.store.notes(), &self.query);
        self.chosen = self.chosen.min(self.hits.len().saturating_sub(1));
    }

    pub fn show_list(&mut self) {
        if !self.leave() {
            return;
        }
        let _ = self.store.refresh();
        if self.page.is_blank() {
            self.start_blank();
        }
        if self.view != View::List {
            self.listing += 1;
            self.motion.turn(RISE);
        }
        self.view = View::List;
        self.take_focus = true;
        self.query.clear();
        self.chosen = 0;
        self.find();
    }

    pub fn show_settings(&mut self) {
        if self.leave() && self.view != View::Settings {
            self.view = View::Settings;
            self.motion.turn(RISE);
        }
    }

    fn open_chosen(&mut self) {
        if let Some(id) = self.hits.get(self.chosen).map(|h| h.id.clone()) {
            self.open(&id);
            self.motion.turn(RISE);
        } else if !self.query.trim().is_empty() && self.leave() {
            let text = self.query.trim().to_owned();
            self.start(self.store.new_id(now()), Page { text, marks: Vec::new() });
            self.changed();
        }
    }

    fn back_to_page(&mut self) {
        self.stop_capturing();
        self.view = View::Page;
        self.take_focus = true;
        self.motion.turn(-RISE);
    }

    // ------------------------------------------------------------ klávesy

    fn keys(&mut self, ctx: &egui::Context) {
        if self.capturing {
            return self.capture(ctx);
        }
        let (mut tool, mut zoom) = (None, None);
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                let Event::Key { key, physical_key, pressed: true, modifiers, .. } = e else { return true };
                if !modifiers.command || modifiers.alt || modifiers.shift {
                    return true;
                }
                // Na české klávesnici jsou číslice až se Shiftem, rozhoduje poloha klávesy.
                let place = physical_key.unwrap_or(*key);
                if let Some(i) = DIGITS.iter().position(|d| *d == place) {
                    tool = Some(TOOLS[i].0);
                    return false;
                }
                match (place, *key) {
                    (Key::Num0, _) => zoom = Some(1.0),
                    (_, Key::Plus | Key::Equals) => zoom = Some(self.settings.zoom + 0.1),
                    (_, Key::Minus) => zoom = Some(self.settings.zoom - 0.1),
                    _ => return true,
                }
                false
            });
        });
        let wheel = ctx.input(|i| i.zoom_delta());
        if wheel != 1.0 {
            zoom = Some(self.settings.zoom * wheel);
        }
        if let Some(zoom) = zoom {
            self.settings.zoom = zoom.clamp(*ZOOM.start(), *ZOOM.end());
            self.commands.push(Command::ApplySettings);
        }

        let press = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        const CTRL: Modifiers = Modifiers::COMMAND;
        if press(CTRL, Key::N) {
            return self.new_page();
        }
        if press(CTRL, Key::F) {
            return self.show_list();
        }
        if press(CTRL, Key::Comma) {
            return self.show_settings();
        }
        if press(CTRL, Key::S) {
            if self.view == View::Page && self.flush() {
                self.say("Uloženo. Příště nemusíš, ukládá se to samo.");
            }
            return;
        }
        match self.view {
            View::Page => {
                if press(Modifiers::NONE, Key::Escape) {
                    self.hide();
                } else if press(CTRL, Key::D) {
                    self.delete();
                } else if press(Modifiers::ALT, Key::ArrowLeft) {
                    self.flip(true);
                } else if press(Modifiers::ALT, Key::ArrowRight) {
                    self.flip(false);
                } else if press(CTRL | Modifiers::SHIFT, Key::Z) || press(CTRL, Key::Y) {
                    self.undo(false);
                } else if press(CTRL, Key::Z) {
                    self.undo(true);
                } else if press(CTRL, Key::Enter) {
                    self.edit(text::toggle_done(&self.page.text, self.selection.end).into_iter().collect());
                } else if let Some(tool) = tool {
                    self.use_tool(tool);
                }
            }
            View::List => {
                let last = self.hits.len().saturating_sub(1);
                if press(Modifiers::NONE, Key::Escape) {
                    self.back_to_page();
                } else if press(Modifiers::NONE, Key::Enter) {
                    self.open_chosen();
                } else if press(Modifiers::NONE, Key::ArrowDown) {
                    self.chosen = (self.chosen + 1).min(last);
                    self.scroll_to_chosen = true;
                } else if press(Modifiers::NONE, Key::ArrowUp) {
                    self.chosen = self.chosen.saturating_sub(1);
                    self.scroll_to_chosen = true;
                } else if press(CTRL, Key::D)
                    && let Some(id) = self.hits.get(self.chosen).map(|h| h.id.clone())
                    && self.trash(&id)
                {
                    if id == self.id {
                        self.start_blank();
                        self.view = View::List;
                    }
                    self.find();
                }
            }
            View::Settings | View::Phone => {
                if press(Modifiers::NONE, Key::Escape) {
                    self.back_to_page();
                }
            }
        }
    }

    fn capture(&mut self, ctx: &egui::Context) {
        let pressed = ctx.input_mut(|i| {
            let found = i.events.iter().find_map(|e| match e {
                Event::Key { key, physical_key, pressed: true, repeat: false, modifiers, .. } => {
                    let digit = physical_key.filter(|k| k.name().len() == 1 && k.name() <= "9");
                    Some((*modifiers, digit.unwrap_or(*key)))
                }
                _ => None,
            });
            i.events.retain(|e| !matches!(e, Event::Key { .. } | Event::Text(_)));
            found
        });
        match pressed {
            None => {}
            Some((Modifiers::NONE, Key::Escape)) => self.stop_capturing(),
            Some((modifiers, key)) => match shortcut::from_press(modifiers, key) {
                Ok(hotkey) => {
                    self.settings.shortcut = hotkey.to_string();
                    self.shortcut_error = None;
                    self.stop_capturing();
                    self.commands.push(Command::ApplySettings);
                }
                Err(why) => self.capture_error = Some(why),
            },
        }
    }

    fn stop_capturing(&mut self) {
        if self.capturing {
            self.capturing = false;
            self.capture_error = None;
            self.commands.push(Command::PauseShortcut(false));
        }
    }

    // ------------------------------------------------------------ kreslení

    pub fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.time = ctx.input(|i| i.time);
        self.look(&ctx);
        self.keys(&ctx);
        if ctx.input(|i| i.events.contains(&Event::WindowFocused(true))) {
            self.wake();
        }
        if self.motion.advance(self.time) {
            ctx.request_repaint();
        }

        let p = Palette::of(&ctx);
        let full = ui.max_rect();
        if let Some(grain) = &self.grain {
            grain.paint(ui.painter(), full);
        }
        paper::margin_line(ui.painter(), full, p.margin);
        let (body, footer) = full.split_top_bottom_at_y(full.bottom() - FOOTER);

        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(body.intersect(ui.clip_rect()));
            match self.view {
                View::Page => self.page_ui(ui, p),
                View::List => self.sliding(ui, |nb, ui| nb.list_ui(ui, p)),
                View::Settings => self.sliding(ui, |nb, ui| nb.settings_ui(ui, p)),
                View::Phone => self.sliding(ui, |nb, ui| nb.phone_ui(ui, p)),
            }
        });
        ui.scope_builder(UiBuilder::new().max_rect(footer), |ui| self.footer_ui(ui, p));

        self.autosave(&ctx);
    }

    /// Obsah, který se při otevření přisune. Myši platí rovnou konečné místo.
    fn sliding(&mut self, ui: &mut Ui, content: impl FnOnce(&mut Self, &mut Ui)) {
        let (shift, opacity) = self.motion.sheet();
        ui.with_visual_transform(TSTransform::from_translation(shift), |ui| {
            ui.multiply_opacity(opacity);
            content(self, ui);
        });
    }

    fn look(&mut self, ctx: &egui::Context) {
        if self.animated != Some(self.lively) {
            self.animated = Some(self.lively);
            self.motion.set_on(self.lively);
            ctx.all_styles_mut(|s| s.animation_time = if self.lively { motion::BLINK } else { 0.0 });
        }
        if self.grain.is_none() {
            self.grain = Some(Grain::new(ctx));
            ctx.options_mut(|o| o.zoom_with_keyboard = false);
        }
        if self.paper != Some(self.settings.paper) {
            paper::apply_theme(ctx, self.settings.paper);
            self.paper = Some(self.settings.paper);
        }
        if self.writing != Some(self.settings.writing) {
            paper::apply_writing(ctx, self.settings.writing);
            self.writing = Some(self.settings.writing);
        }
        ctx.set_zoom_factor(self.settings.zoom);
    }

    fn autosave(&mut self, ctx: &egui::Context) {
        if self.dirty {
            let wait = self.save_at - self.time;
            let losing_focus = ctx.input(|i| i.events.contains(&Event::WindowFocused(false)));
            if wait <= 0.0 || losing_focus {
                self.flush();
            }
            if self.dirty {
                ctx.request_repaint_after_secs((self.save_at - self.time).max(0.05) as f32);
            }
        }
        if let Some(toast) = &self.toast {
            if toast.until <= self.time {
                self.toast = None;
            } else {
                ctx.request_repaint_after_secs((toast.until - self.time) as f32);
            }
        }
    }

    fn page_ui(&mut self, ui: &mut Ui, p: &'static Palette) {
        // Linky patří papíru, takže zůstávají na místě a přijíždí jen písmo.
        let paper = ui.painter().clone();
        let ruled = paper.add(Shape::Noop);
        egui::ScrollArea::vertical().id_salt(self.editor).auto_shrink(false).show(ui, |ui| {
            self.page_header(ui, p);
            let first = ui.available_rect_before_wrap().top() + paper::baseline(ui) + 2.5;
            paper.set(ruled, paper::rule_lines(&paper, paper.clip_rect(), first, p.line));
            self.sliding(ui, |nb, ui| nb.editor_ui(ui, p));
        });
    }

    fn page_header(&mut self, ui: &mut Ui, p: &Palette) {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), LINE + 4.0), egui::Sense::hover());
        let when = Store::created(&self.id)
            .or_else(|| self.store.get(&self.id).map(|n| DateTime::<Local>::from(n.modified).naive_local()))
            .unwrap_or_else(now);
        let (shift, opacity) = self.motion.sheet();
        let middle = pos2(row.left() + TEXT_LEFT, row.center().y) + shift;
        let color = p.pencil.gamma_multiply(opacity);
        ui.painter().text(middle, Align2::LEFT_CENTER, dates::page_date(when), paper::small_font(), color);

        let (older, newer) = (self.neighbour(true).is_some(), self.store.get(&self.id).is_some());
        let buttons = Rect::from_min_max(pos2(row.right() - 130.0, row.top()), pos2(row.right() - 12.0, row.bottom()));
        ui.scope_builder(
            UiBuilder::new().max_rect(buttons).layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let newer = ui.add_enabled_ui(newer, |ui| pen_button(ui, "novější", false)).inner;
                let older = ui.add_enabled_ui(older, |ui| pen_button(ui, "starší", false)).inner;
                if newer.on_hover_text("Alt+šipka doprava").clicked() {
                    self.flip(false);
                } else if older.on_hover_text("Alt+šipka doleva").clicked() {
                    self.flip(true);
                }
            },
        );
    }

    fn editor_ui(&mut self, ui: &mut Ui, p: &'static Palette) {
        let id = Id::unique(("lístek", self.editor));
        let ctx = ui.ctx().clone();
        self.line_keys(&ctx, id);
        if let Some(at) = self.place_cursor.take() {
            let mut state = TextEditState::load(&ctx, id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(at))));
            state.store(&ctx, id);
            self.selection = at..at;
            self.caret = at;
        }

        let free = ui.available_rect_before_wrap();
        let area = Rect::from_min_max(free.min + vec2(TEXT_LEFT, 0.0), pos2(free.right() - RIGHT, free.bottom()));
        let under = ui.painter().add(Shape::Noop);

        let before = self.page.text.clone();
        let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, width: f32| {
            ui.fonts_mut(|f| f.layout_job(paper::layout_page(text.as_str(), width, p)))
        };
        let height = (ui.clip_rect().bottom() - free.top()).max(LINE * 3.0);
        let out = ui
            .scope_builder(UiBuilder::new().max_rect(area), |ui| {
                TextEdit::multiline(&mut self.page.text)
                    .id(id)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .desired_width(area.width())
                    .min_size(vec2(area.width(), height))
                    .lock_focus(true)
                    .layouter(&mut layouter)
                    .show(ui)
            })
            .inner;
        let response = &out.response.response;
        ctx.accesskit_node_builder(id, |node| node.set_label("Text lístku"));
        if self.take_focus {
            response.request_focus();
            self.take_focus = false;
        }
        if self.page.text != before {
            marks::follow_edit(&mut self.page.marks, &before, &self.page.text);
            self.motion.follow((&before, &self.page.marks), (&self.page.text, &self.page.marks));
            self.changed();
        }
        self.undoer.feed_state(self.time, &self.page);
        if let Some(mut range) = out.cursor_range.filter(|_| response.has_focus()) {
            let at = range.primary.index.0;
            let edge = text::visible_cursor(&self.page.text, at, false);
            if edge != at {
                let left = ctx.input(|i| i.key_pressed(Key::ArrowLeft)) && self.caret == edge;
                let cursor = CCursor::new(text::visible_cursor(&self.page.text, at, left));
                range = if range.is_empty() {
                    CCursorRange::one(cursor)
                } else {
                    CCursorRange { primary: cursor, ..range }
                };
                let mut state = out.state.clone();
                state.cursor.set_char_range(Some(range));
                state.store(&ctx, id);
                ctx.request_repaint();
            }
            self.caret = range.primary.index.0;
            let sorted = range.as_sorted_char_range();
            self.selection = sorted.start.0..sorted.end.0;
        }

        let (below, above) = paper::mark_shapes(&self.page.marks, &out.galley, out.galley_pos, p, &self.motion);
        let base = paper::baseline(ui);
        let lines = text::lines(&self.page.text);
        let (underlines, boxes) = paper::line_shapes(&lines, &out.galley, out.galley_pos, base, p, &self.motion);
        ui.painter().set(under, Shape::Vec(vec![below, underlines]));
        ui.painter().add(above);
        self.boxes_ui(ui, id, boxes, p);

        let choosing = !self.page.text.is_empty() && !self.selection.is_empty() && !response.dragged();
        let lift = self.motion.palette(choosing);
        if self.page.text.is_empty() {
            self.hints(ui, out.galley_pos, p);
        } else if choosing {
            let row = |at: usize| out.galley.pos_from_cursor(CCursor::new(at)).translate(out.galley_pos.to_vec2());
            self.pens_ui(&ctx, row(self.selection.start), row(self.selection.end), lift, p);
        }
    }

    /// Políčka před úkoly. Kliknutí odškrtne a píše se dál, kde kurzor byl.
    fn boxes_ui(&mut self, ui: &Ui, id: Id, boxes: Vec<(Pos2, text::Line)>, p: &Palette) {
        for (i, (center, line)) in boxes.into_iter().enumerate() {
            let area = Rect::from_center_size(center, vec2(24.0, LINE - 4.0));
            if !ui.is_rect_visible(area) {
                continue;
            }
            let done = line.kind == Kind::Todo { done: true };
            let (frame, tick) = (self.motion.line(&line), self.motion.check(&line));
            let response = ui
                // I tažení patří políčku, jinak by si stisk vzal text a přesunul by kurzor.
                .interact(area, id.with(("políčko", i)), egui::Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| {
                let name: String = self.page.text.chars().skip(line.content).take(line.end - line.content).collect();
                let name = if name.trim().is_empty() { "Prázdný úkol".into() } else { name };
                egui::WidgetInfo::selected(egui::Role::CheckBox, true, done, name)
            });
            let pencil = if response.hovered() { p.ink } else { p.pencil };
            ui.painter().add(paper::check_shape(center, frame, tick, pencil, p));
            if response.clicked() {
                self.edit(text::toggle_done(&self.page.text, line.start).into_iter().collect());
            } else if response.drag_stopped() {
                self.take_focus = true;
            }
        }
    }

    /// Enter v seznamu přidá další odrážku, mazání na hraně nadpisu nebo úkolu
    /// vezme celou jeho značku.
    fn line_keys(&mut self, ctx: &egui::Context, id: Id) {
        if !self.selection.is_empty() || !ctx.memory(|m| m.has_focus(id)) {
            return;
        }
        let at = self.selection.end;
        let pressed = |wanted: Key| {
            ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(e, Event::Key { key, pressed: true, modifiers, .. } if *key == wanted && modifiers.is_none())
                })
            })
        };
        let swallow = |wanted: Key| {
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Key { key, .. } if *key == wanted)));
        };
        if pressed(Key::Enter) {
            if let Some((text, cursor)) = text::continue_list(&self.page.text, at) {
                swallow(Key::Enter);
                let before = self.page.clone();
                marks::follow_edit(&mut self.page.marks, &before.text, &text);
                self.page.text = text;
                self.animate_from(&before);
                self.place_cursor = Some(cursor);
                self.changed();
            }
            return;
        }
        for (key, back) in [(Key::Backspace, true), (Key::Delete, false)] {
            if pressed(key)
                && let Some(edit) = text::delete_mark(&self.page.text, at, back)
            {
                swallow(key);
                return self.edit(vec![edit]);
            }
        }
    }

    /// Nápověda na prázdné stránce.
    fn hints(&self, ui: &Ui, origin: Pos2, p: &Palette) {
        let width = ui.max_rect().right() - RIGHT - origin.x;
        let faint = p.pencil.gamma_multiply(0.8);
        let mut top = origin;
        // Vrací konec posledního řádku.
        let mut write = |text: &str, color, marked: &str| {
            let mut job = LayoutJob::single_section(text.into(), line_format(paper::body_font(), color));
            job.wrap.max_width = width;
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            if let Some(at) = text.find(marked).filter(|_| !marked.is_empty()) {
                let start = text[..at].chars().count();
                let end = start + marked.chars().count();
                let mark = Mark { start, end, ..SAMPLE };
                ui.painter().add(paper::mark_shapes(&[mark], &galley, top, p, &self.motion).0);
            }
            let last = galley.rows.last().map_or(Rect::ZERO, |r| r.rect()).translate(top.to_vec2());
            top.y = last.bottom();
            ui.painter().galley(pos2(origin.x, top.y - galley.size().y), galley, color);
            last.right_top()
        };
        write("Piš, ukládá se to samo.", faint, "");
        match &self.shortcut_error {
            Some(error) => write(error, p.red, ""),
            None => write(&format!("Esc lístek schová, {} ukáže nový.", self.shortcut_label()), faint, ""),
        };
        write("Označ text a můžeš ho zvýraznit.", faint, "zvýraznit");
        let end = write("Ctrl+8 je nadpis, Ctrl+9 políčko", faint, "");
        let center = end + vec2(18.0, paper::baseline(ui) - 5.5);
        ui.painter().add(paper::check_shape(center, 1.0, 1.0, faint, p));
    }

    fn shortcut_label(&self) -> String {
        self.settings.shortcut.parse::<HotKey>().map_or_else(|_| self.settings.shortcut.clone(), |h| shortcut::label(&h))
    }

    /// Proužek s fixy nad označeným textem.
    fn pens_ui(&mut self, ctx: &egui::Context, first: Rect, last: Rect, lift: Vec2, p: &Palette) {
        let size = vec2(TOOLS.len() as f32 * SWATCH.x + 12.0, SWATCH.y + 10.0);
        let screen = ctx.content_rect().shrink(6.0);
        let above = first.top() - size.y - 6.0;
        let y = if above >= screen.top() { above } else { last.bottom() + 6.0 };
        let x = first.left().min(screen.right() - size.x).max(screen.left());
        let area = egui::Area::new(Id::unique("fixy")).order(egui::Order::Foreground).fixed_pos(pos2(x, y));
        area.show(ctx, |ui| {
            ui.with_visual_transform(TSTransform::from_translation(lift), |ui| self.pens_strip(ui, p));
        });
    }

    fn pens_strip(&mut self, ui: &mut Ui, p: &Palette) {
        egui::Frame::new()
            .fill(p.paper)
            .stroke(egui::Stroke::new(1.0, p.line))
            .corner_radius(5)
            .shadow(egui::Shadow { offset: [1, 3], blur: 10, spread: 0, color: egui::Color32::from_black_alpha(50) })
            .inner_margin(egui::Margin::symmetric(5, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (i, (tool, name)) in TOOLS.into_iter().enumerate() {
                        let hint = match tool {
                            Tool::Eraser => "Guma: smaže zvýraznění".to_owned(),
                            _ => format!("{name} (Ctrl+{})", i + 1),
                        };
                        if tool_swatch(ui, tool, name, &hint, p).clicked() {
                            self.use_tool(tool);
                        }
                    }
                });
            });
    }

    fn list_ui(&mut self, ui: &mut Ui, p: &'static Palette) {
        let sheet = ui.max_rect();
        let base = paper::baseline(ui);
        let top = sheet.top() + 10.0;
        let field = Rect::from_min_max(pos2(sheet.left() + TEXT_LEFT, top), pos2(sheet.right() - RIGHT, top + LINE));
        let out = ui
            .scope_builder(UiBuilder::new().max_rect(field), |ui| {
                let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _: f32| {
                    let format = line_format(paper::body_font(), p.ink);
                    ui.fonts_mut(|f| f.layout_job(LayoutJob::single_section(text.as_str().into(), format)))
                };
                TextEdit::singleline(&mut self.query)
                    .id(Id::unique("hledat"))
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .desired_width(field.width())
                    .layouter(&mut layouter)
                    .show(ui)
            })
            .inner;
        let response = &out.response.response;
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_label("Hledat ve všech lístcích"));
        if self.take_focus {
            response.request_focus();
            self.take_focus = false;
        }
        if response.changed() {
            self.chosen = 0;
            self.find();
        }
        if self.query.is_empty() {
            let pos = pos2(field.left() + 2.0, field.top() + base);
            paper::write(ui, pos, "Hledat ve všech lístcích", paper::body_font(), p.pencil.gamma_multiply(0.8), f32::INFINITY);
        }
        // Linka pod hledáním je výraznější, patří k poli.
        ui.painter().hline(field.x_range(), field.top() + base + 5.0, egui::Stroke::new(1.5, p.pencil));

        let rows = Rect::from_min_max(pos2(sheet.left(), field.bottom() + 8.0), sheet.max);
        if self.hits.is_empty() {
            let text = if self.query.trim().is_empty() {
                "Zatím tu nic není. Stiskni Esc a piš.".to_owned()
            } else {
                format!("Nic takového tu není. Enter založí lístek „{}“.", self.query.trim())
            };
            let pos = pos2(field.left(), rows.top() + base);
            paper::write(ui, pos, &text, paper::small_font(), p.pencil, field.width());
            return;
        }
        let now = now();
        let mut open = None;
        ui.scope_builder(UiBuilder::new().max_rect(rows), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut area = egui::ScrollArea::vertical().id_salt("seznam").auto_shrink(false);
            if std::mem::take(&mut self.scroll_to_chosen) {
                let at = self.chosen as f32 * LINE;
                let visible = self.list_offset.min(at).max(at + LINE - rows.height());
                area = area.vertical_scroll_offset(visible.max(0.0));
            }
            let out = area.show_rows(ui, LINE, self.hits.len(), |ui, range| {
                for i in range {
                    if self.hit_ui(ui, i, now, p) {
                        open = Some(i);
                    }
                }
            });
            self.list_offset = out.state.clamped_offset().y;
        });
        if let Some(i) = open {
            self.chosen = i;
            self.open_chosen();
        }
    }

    /// Jeden lístek na jedné lince, jako obsah na konci sešitu.
    fn hit_ui(&self, ui: &mut Ui, index: usize, now: chrono::NaiveDateTime, p: &Palette) -> bool {
        let hit = &self.hits[index];
        let (row, response) = ui.allocate_exact_size(vec2(ui.available_width(), LINE), egui::Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &hit.title.text));
        let base = row.top() + paper::baseline(ui);
        let (left, right) = (row.left() + TEXT_LEFT, row.right() - RIGHT);
        ui.painter().add(paper::rule_line(ui.painter(), row.x_range(), base + 2.5, p.line));

        let modified = self.store.get(&hit.id).map(|n| DateTime::<Local>::from(n.modified).naive_local());
        let date = modified.map_or(String::new(), |m| dates::short_date(m, now));
        let date = ui.painter().layout_no_wrap(date, paper::small_font(), p.pencil);
        let date_left = right - date.size().x;
        paper::write_galley(ui, pos2(date_left, base), date, p.pencil);

        let space = date_left - 16.0 - left;
        let title_font = egui::FontId::new(16.5, paper::title_font().family);
        let title = paper::layout_line(ui, &hit.title.text, title_font, p.ink, space * 0.62);
        let title_width = title.size().x;
        let (chosen, hovered) = (index == self.chosen, response.hovered());
        for (pen, shown) in [(Pen::Yellow, chosen), (Pen::Underline, hovered && !chosen)] {
            let drawn = drawn(ui, (&hit.id, self.listing, pen), shown);
            if drawn > 0.0 {
                let x = [left, left + title_width];
                ui.painter().add(paper::pen_stroke(pen, x, base, paper::seed_of(&hit.id), p, drawn));
            }
        }
        let snippet_left = left + title_width + 14.0;
        let snippet =
            paper::layout_line(ui, &hit.snippet.text, paper::small_font(), p.pencil, date_left - 16.0 - snippet_left);
        for (line, galley, x) in [(&hit.title, &title, left), (&hit.snippet, &snippet, snippet_left)] {
            for range in &line.hits {
                let chars = line.text[..range.start].chars().count()..line.text[..range.end].chars().count();
                if let Some(x) = paper::span(galley, chars, x) {
                    ui.painter().add(paper::pen_stroke(Pen::Underline, x, base, paper::seed_of(&hit.id) ^ 5, p, 1.0));
                }
            }
        }
        paper::write_galley(ui, pos2(left, base), title, p.ink);
        paper::write_galley(ui, pos2(snippet_left, base), snippet, p.pencil);
        response.clicked()
    }

    fn settings_ui(&mut self, ui: &mut Ui, p: &'static Palette) {
        let sheet = ui.max_rect();
        let inner = Rect::from_min_max(
            pos2(sheet.left() + TEXT_LEFT, sheet.top() + 10.0),
            pos2(sheet.right() - RIGHT, sheet.bottom()),
        );
        ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
            egui::ScrollArea::vertical().id_salt("nastavení").auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
                ui.label(egui::RichText::new("Nastavení").font(paper::title_font()));

                ui.horizontal_wrapped(|ui| {
                    pen_label(ui, "Nový lístek odkudkoli:", p);
                    let label = if self.capturing { "stiskni novou zkratku".into() } else { self.shortcut_label() };
                    if pen_button(ui, &label, true).on_hover_text("Klikni a stiskni jinou zkratku").clicked()
                        && !self.capturing
                    {
                        self.capturing = true;
                        self.commands.push(Command::PauseShortcut(true));
                    }
                });
                let problem = self.capture_error.or(self.shortcut_error.as_deref());
                if let Some(problem) = problem {
                    ui.label(egui::RichText::new(problem).color(p.red));
                }

                if check(ui, "Spouštět s Windows", self.autostart, p).clicked() {
                    self.commands.push(Command::Autostart(!self.autostart));
                }
                if check(ui, "Držet nad ostatními okny", self.settings.on_top, p).clicked() {
                    self.settings.on_top = !self.settings.on_top;
                    self.commands.push(Command::ApplySettings);
                }

                ui.horizontal_wrapped(|ui| {
                    pen_label(ui, "Papír:", p);
                    for (paper, name) in
                        [(Paper::White, "bílý"), (Paper::Dark, "tmavý"), (Paper::System, "podle Windows")]
                    {
                        if pen_button(ui, name, self.settings.paper == paper).clicked() {
                            self.settings.paper = paper;
                            self.commands.push(Command::ApplySettings);
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    pen_label(ui, "Písmo:", p);
                    for (writing, name) in [(Writing::Hand, "psací"), (Writing::Print, "tiskací")] {
                        if pen_button(ui, name, self.settings.writing == writing).clicked() {
                            self.settings.writing = writing;
                            self.commands.push(Command::ApplySettings);
                        }
                    }
                });

                ui.horizontal_wrapped(|ui| {
                    let label = match (&self.phone.code, &self.phone.device) {
                        (None, _) => "Lístky i v mobilu:".into(),
                        (_, None) => "Mobil:".into(),
                        (_, Some(device)) => format!("Mobil {device}:"),
                    };
                    pen_label(ui, &label, p);
                    if self.phone.code.is_none() {
                        if pen_button(ui, "Připojit mobil", false).clicked() {
                            self.commands.push(Command::Phone(true));
                            self.show_phone();
                        }
                    } else if pen_button(ui, "Ukázat kód", false).clicked() {
                        self.show_phone();
                    }
                });

                ui.add_space(6.0);
                let about = "Lístky jsou obyčejné soubory .txt. Smazané zůstávají ve složce Koš.";
                ui.label(egui::RichText::new(about).color(p.pencil));
                ui.label(egui::RichText::new(&self.version).color(p.pencil));
                ui.horizontal(|ui| {
                    ui.add_space(-PAD.x);
                    if pen_button(ui, "Otevřít složku s lístky", false).clicked() {
                        self.commands.push(Command::OpenFolder);
                    }
                });
            });
        });
    }

    pub fn show_phone(&mut self) {
        self.view = View::Phone;
        self.motion.turn(RISE);
    }

    /// QR kód pro mobil a co s ním.
    fn phone_ui(&mut self, ui: &mut Ui, p: &'static Palette) {
        let sheet = ui.max_rect();
        let inner = Rect::from_min_max(
            pos2(sheet.left() + TEXT_LEFT, sheet.top() + 10.0),
            pos2(sheet.right() - RIGHT, sheet.bottom()),
        );
        ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
            egui::ScrollArea::vertical().id_salt("mobil").auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 8.0);
                ui.label(egui::RichText::new("Lístky i v mobilu").font(paper::title_font()));
                if let Some(problem) = &self.phone.problem {
                    ui.label(egui::RichText::new(problem).color(p.red));
                }
                let Some(code) = self.phone.code.clone() else { return };
                ui.horizontal_top(|ui| {
                    qr_code(ui, &code, (inner.height() - 60.0).min(inner.width() * 0.48).clamp(150.0, 230.0));
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        let steps = match &self.phone.device {
                            Some(device) => vec![
                                format!("Spojeno s mobilem {device}."),
                                "Lístky se srovnají samy, kdykoli je mobil na stejné síti.".into(),
                            ],
                            None => vec![
                                "V mobilu otevři Lístek, klepni na Spojit s počítačem a namiř na kód.".into(),
                                "Mobil musí být na stejné domácí síti. Kdyby se Windows ptaly na povolení, dovol soukromé sítě."
                                    .into(),
                            ],
                        };
                        for (i, step) in steps.iter().enumerate() {
                            ui.label(egui::RichText::new(step).color(if i == 0 { p.ink } else { p.pencil }));
                        }
                        ui.label(egui::RichText::new("Kód otevírá tvoje lístky, nikomu ho neposílej.").color(p.pencil));
                        ui.horizontal(|ui| {
                            ui.add_space(-PAD.x);
                            if pen_button(ui, "Odpojit mobil", false).clicked() {
                                self.commands.push(Command::Phone(false));
                                self.show_settings();
                            }
                        });
                    });
                });
            });
        });
    }

    fn footer_ui(&mut self, ui: &mut Ui, p: &Palette) {
        let area = ui.max_rect();
        let inner = Rect::from_min_max(pos2(area.left() + TEXT_LEFT - 6.0, area.top()), pos2(area.right() - 12.0, area.bottom() - 4.0));
        let left = egui::Layout::left_to_right(egui::Align::Center);
        ui.scope_builder(UiBuilder::new().max_rect(inner).layout(left), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if let Some(error) = &self.error {
                ui.add_space(6.0);
                ui.add(egui::Label::new(egui::RichText::new(error).color(p.red)).truncate());
                return;
            }
            if let Some(toast) = &self.toast {
                let (shift, opacity, moving) = self.motion.notice(toast.until - TOAST_TIME);
                let undoable = toast.trashed.is_some();
                let back = ui.with_visual_transform(TSTransform::from_translation(shift), |ui| {
                    ui.multiply_opacity(opacity);
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(egui::RichText::new(&toast.text).color(p.pencil)).truncate());
                    undoable && pen_button(ui, "Vrátit", true).clicked()
                });
                if moving {
                    ui.ctx().request_repaint();
                }
                if back.inner {
                    self.restore();
                }
                return;
            }
            if self.view == View::Page {
                if pen_button(ui, "Nový", false).on_hover_text("Nový lístek (Ctrl+N)").clicked() {
                    self.new_page();
                }
                if pen_button(ui, "Všechny lístky", false).on_hover_text("Hledat (Ctrl+F)").clicked() {
                    self.show_list();
                }
            } else if pen_button(ui, "Zpátky", false).on_hover_text("Esc").clicked() {
                self.back_to_page();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match self.view {
                View::Page => {
                    if pen_button(ui, "Nastavení", false).on_hover_text("Ctrl+čárka").clicked() {
                        self.show_settings();
                    }
                    if pen_button(ui, "Smazat", false).on_hover_text("Do koše (Ctrl+D)").clicked() {
                        self.delete();
                    }
                }
                View::List => {
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(count(self.hits.len())).color(p.pencil));
                }
                View::Settings | View::Phone => {}
            });
        });
    }
}

fn now() -> chrono::NaiveDateTime {
    Local::now().naive_local()
}

fn count(n: usize) -> String {
    let word = match n {
        1 => "lístek",
        2..=4 => "lístky",
        _ => "lístků",
    };
    format!("{n} {word}")
}
