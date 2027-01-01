//! Ovládací prvky kreslené stejnou tužkou a fixem jako poznámky.

use eframe::egui::epaint::Mesh;
use eframe::egui::{
    self, Color32, Id, Rect, Response, Role, Sense, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use qrcodegen::{QrCode, QrCodeEcc};

use crate::marks::Pen;
use crate::paper::{self, Palette};

/// Čím se dá upravit označený text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tool {
    Pen(Pen),
    Heading,
    Todo,
    Eraser,
}

/// Pořadí na proužku. Prvních devět je zároveň na Ctrl+1 až Ctrl+9.
pub const TOOLS: [(Tool, &str); 10] = [
    (Tool::Pen(Pen::Yellow), "Žlutá"),
    (Tool::Pen(Pen::Pink), "Růžová"),
    (Tool::Pen(Pen::Green), "Zelená"),
    (Tool::Pen(Pen::Blue), "Modrá"),
    (Tool::Pen(Pen::Underline), "Podtrhnout"),
    (Tool::Pen(Pen::Strike), "Škrtnout"),
    (Tool::Pen(Pen::Circle), "Zakroužkovat"),
    (Tool::Heading, "Nadpis"),
    (Tool::Todo, "Políčko"),
    (Tool::Eraser, "Guma"),
];

/// Místo kolem textu tlačítka z každé strany.
pub const PAD: Vec2 = vec2(7.0, 3.0);

/// Popisek, který sedí na stejné lince jako tlačítka vedle něj.
pub fn pen_label(ui: &mut Ui, text: &str, p: &Palette) {
    let galley = ui.painter().layout_no_wrap(text.into(), paper::small_font(), p.ink);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(0.0, 2.0 * PAD.y), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    ui.painter().galley(rect.min + vec2(0.0, PAD.y), galley, p.ink);
}

/// Kolik je nakresleno z tahu, který se právě objevil nebo mizí.
pub fn drawn(ui: &Ui, what: impl std::hash::Hash + std::fmt::Debug, shown: bool) -> f32 {
    ui.ctx().animate_bool_responsive(Id::unique(("tah", what)), shown)
}

/// Text jako tlačítko: vybraný je zvýrazněný, pod myší podtržený.
pub fn pen_button(ui: &mut Ui, text: &str, on: bool) -> Response {
    let p = Palette::of(ui.ctx());
    let enabled = ui.is_enabled();
    let color = if on { p.ink } else if enabled { p.pencil } else { p.pencil.gamma_multiply(0.35) };
    let galley = ui.painter().layout_no_wrap(text.into(), paper::small_font(), color);
    let (rect, response) = ui.allocate_exact_size(galley.size() + 2.0 * PAD, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));

    let pos = rect.center() - galley.size() / 2.0;
    let base = pos.y + galley.rows[0].glyphs.first().map_or(0.0, |g| g.pos.y);
    let x = [pos.x, pos.x + galley.size().x];
    let seed = paper::seed_of(text);
    let touched = enabled && (response.hovered() || response.has_focus());
    for (pen, shown) in [(Pen::Yellow, on), (Pen::Underline, touched)] {
        let drawn = drawn(ui, (text, pen), shown);
        if drawn > 0.0 {
            ui.painter().add(paper::pen_stroke(pen, x, base, seed, p, drawn));
        }
    }
    ui.painter().galley(pos, galley, color);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Políčko nakreslené od ruky.
pub fn check(ui: &mut Ui, text: &str, on: bool, p: &Palette) -> Response {
    let galley = ui.painter().layout_no_wrap(text.into(), paper::small_font(), p.ink);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(28.0, 4.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), on, text));
    let c = pos2(rect.left() + 9.0, rect.center().y);
    let pencil = if response.hovered() { p.ink } else { p.pencil };
    ui.painter().add(paper::check_shape(c, 1.0, drawn(ui, text, on), pencil, p));
    ui.painter().galley(pos2(rect.left() + 26.0, rect.center().y - galley.size().y / 2.0), galley, p.ink);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub const SWATCH: Vec2 = vec2(32.0, 30.0);

/// Vzorek nástroje v proužku nad výběrem.
pub fn tool_swatch(ui: &mut Ui, tool: Tool, name: &str, hint: &str, p: &Palette) -> Response {
    let (rect, response) = ui.allocate_exact_size(SWATCH, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let touched = drawn(ui, name, response.hovered());
    if touched > 0.0 {
        ui.painter().rect_filled(rect.shrink(1.0), 4, p.selection.gamma_multiply(touched));
    }
    let c = rect.center();
    let base = c.y + 5.5;
    let letters = |text: &str, font| {
        let galley = ui.painter().layout_no_wrap(text.into(), font, p.ink);
        let left = c.x - galley.size().x / 2.0;
        paper::write_galley(ui, pos2(left, base), galley, p.ink);
    };
    match tool {
        Tool::Pen(pen) => {
            let stroke = paper::pen_stroke(pen, [c.x - 8.0, c.x + 8.0], base, paper::seed_of(name), p, 1.0);
            let over = matches!(pen, Pen::Strike | Pen::Circle);
            let place = ui.painter().add(egui::Shape::Noop);
            letters("ab", paper::small_font());
            if over {
                ui.painter().add(stroke);
            } else {
                ui.painter().set(place, stroke);
            }
        }
        Tool::Heading => {
            letters("N", paper::title_font());
            let line = [pos2(c.x - 9.0, base + 4.5), pos2(c.x + 9.0, base + 3.5)];
            ui.painter().line_segment(line, Stroke::new(1.6, p.ink));
        }
        Tool::Todo => {
            ui.painter().add(paper::check_shape(c, 1.0, 1.0, p.ink, p));
        }
        Tool::Eraser => {
            // Školní guma, modrá a červená půlka.
            let turn = |x: f32, y: f32| c + vec2(x * 0.94 + y * 0.34, y * 0.94 - x * 0.34);
            let half = |from: f32, to: f32, color: Color32| {
                let shape = [turn(from, -4.5), turn(to, -4.5), turn(to, 4.5), turn(from, 4.5)];
                ui.painter().add(egui::Shape::convex_polygon(shape.to_vec(), color, Stroke::new(0.8, p.pencil)));
            };
            half(-9.0, 1.5, p.pen(Pen::Pink));
            half(1.5, 9.0, p.pen(Pen::Blue));
        }
    }
    response.on_hover_text(hint)
}

/// QR kód. Vždycky černý na bílém a na celé body obrazovky, jinak ho foťák čte hůř.
pub fn qr_code(ui: &mut Ui, text: &str, side: f32) {
    /// Prázdný okraj, který norma vyžaduje.
    const QUIET: i32 = 4;
    let Ok(qr) = QrCode::encode_text(text, QrCodeEcc::Medium) else { return };
    let cells = qr.size() + 2 * QUIET;
    let scale = ui.ctx().pixels_per_point();
    let cell = (side * scale / cells as f32).floor().max(1.0) / scale;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(cell * cells as f32), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, "QR kód pro mobil"));
    let corner = (rect.min.to_vec2() * scale).round() / scale;
    let mut dark = Mesh::default();
    for (x, y) in (0..qr.size()).flat_map(|y| (0..qr.size()).map(move |x| (x, y))) {
        if qr.get_module(x, y) {
            let at = corner + vec2((x + QUIET) as f32, (y + QUIET) as f32) * cell;
            dark.add_colored_rect(Rect::from_min_size(at.to_pos2(), Vec2::splat(cell)), Color32::BLACK);
        }
    }
    ui.painter().rect_filled(Rect::from_min_size(corner.to_pos2(), rect.size()), 3, Color32::WHITE);
    ui.painter().add(dark);
}
