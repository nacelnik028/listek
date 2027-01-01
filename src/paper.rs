//! Vzhled: papír, inkoust, písmo a tahy kreslené jako od ruky.

use std::ops::Range;
use std::sync::Arc;

use eframe::egui::epaint::{Mesh, Vertex, WHITE_UV};
use eframe::egui::text::{ByteIndex, CharIndex, LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{
    self, Color32, ColorImage, Context, FontData, FontDefinitions, FontFamily, FontId, Galley, Painter,
    Pos2, Rangef, Rect, Shape, Stroke, TextureHandle, TextureOptions, TextureWrapMode, Ui, pos2, vec2,
};

use crate::marks::{Mark, Pen};
use crate::motion::Motion;
use crate::settings::{Paper, Writing};
use crate::text::{self, Kind, Line};

/// Výška linky, na kterou se píše.
pub const LINE: f32 = 32.0;
/// Svislá čára okraje a začátek textu, od levé hrany okna.
pub const MARGIN: f32 = 34.0;
pub const TEXT_LEFT: f32 = 46.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub paper: Color32,
    pub line: Color32,
    pub margin: Color32,
    pub ink: Color32,
    pub pencil: Color32,
    pub selection: Color32,
    pub red: Color32,
    yellow: Color32,
    pink: Color32,
    green: Color32,
    blue: Color32,
}

const DAY: Palette = Palette {
    paper: Color32::from_rgb(0xFA, 0xF9, 0xF3),
    line: Color32::from_rgb(0xCB, 0xDB, 0xEA),
    margin: Color32::from_rgb(0xE8, 0xA3, 0xA8),
    ink: Color32::from_rgb(0x1F, 0x2C, 0x5C),
    pencil: Color32::from_rgb(0x66, 0x6B, 0x7C),
    selection: Color32::from_rgb(0xCF, 0xDD, 0xF3),
    red: Color32::from_rgb(0xCB, 0x2F, 0x45),
    yellow: Color32::from_rgb(0xFF, 0xE3, 0x4D),
    pink: Color32::from_rgb(0xFF, 0xAF, 0xCC),
    green: Color32::from_rgb(0xB2, 0xEB, 0x8E),
    blue: Color32::from_rgb(0xA0, 0xDA, 0xFA),
};

const NIGHT: Palette = Palette {
    paper: Color32::from_rgb(0x26, 0x28, 0x2F),
    line: Color32::from_rgb(0x38, 0x3E, 0x4C),
    margin: Color32::from_rgb(0x74, 0x45, 0x4B),
    ink: Color32::from_rgb(0xEE, 0xEA, 0xDD),
    pencil: Color32::from_rgb(0xA3, 0xA6, 0xB2),
    selection: Color32::from_rgb(0x3F, 0x4E, 0x6E),
    red: Color32::from_rgb(0xF2, 0x7B, 0x8A),
    yellow: Color32::from_rgb(0x80, 0x69, 0x0C),
    pink: Color32::from_rgb(0x86, 0x35, 0x58),
    green: Color32::from_rgb(0x38, 0x69, 0x2E),
    blue: Color32::from_rgb(0x21, 0x5C, 0x80),
};

impl Palette {
    pub fn of(ctx: &Context) -> &'static Self {
        if ctx.theme() == egui::Theme::Dark { &NIGHT } else { &DAY }
    }

    pub fn pen(&self, pen: Pen) -> Color32 {
        match pen {
            Pen::Yellow => self.yellow,
            Pen::Pink => self.pink,
            Pen::Green => self.green,
            Pen::Blue => self.blue,
            Pen::Underline | Pen::Circle => self.red,
            Pen::Strike => self.ink,
        }
    }
}

// ---------------------------------------------------------------- písmo

pub fn body_font() -> FontId {
    FontId::proportional(16.5)
}

pub fn title_font() -> FontId {
    FontId::new(20.0, FontFamily::Name("title".into()))
}

pub fn small_font() -> FontId {
    FontId::proportional(13.5)
}

pub fn apply_writing(ctx: &Context, writing: Writing) {
    let files = match writing {
        Writing::Hand => [("segoepr.ttf", "body"), ("segoeprb.ttf", "title")],
        Writing::Print => [("segoeui.ttf", "body"), ("seguisb.ttf", "title")],
    };
    let fonts_dir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()) + "\\Fonts\\";
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (file, role) in files {
        let mut chain = fallback.clone();
        // Bez systémového písma se pořád dá psát, jen méně hezky.
        if let Ok(bytes) = std::fs::read(format!("{fonts_dir}{file}")) {
            fonts.font_data.insert(role.into(), Arc::new(FontData::from_owned(bytes)));
            chain.insert(0, role.into());
        }
        let family = if role == "body" { FontFamily::Proportional } else { FontFamily::Name(role.into()) };
        fonts.families.insert(family, chain);
    }
    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &Context, paper: Paper) {
    ctx.set_theme(match paper {
        Paper::White => egui::ThemePreference::Light,
        Paper::Dark => egui::ThemePreference::Dark,
        Paper::System => egui::ThemePreference::System,
    });
    for (theme, p) in [(egui::Theme::Light, &DAY), (egui::Theme::Dark, &NIGHT)] {
        ctx.style_mut_of(theme, |style| {
            let v = &mut style.visuals;
            v.override_text_color = Some(p.ink);
            v.panel_fill = p.paper;
            v.window_fill = p.paper;
            v.window_stroke = Stroke::new(1.0, p.line);
            v.selection.bg_fill = p.selection;
            v.selection.stroke = Stroke::new(1.0, p.ink);
            v.text_cursor.stroke = Stroke::new(2.0, p.ink);
            style.override_font_id = Some(small_font());
            style.interaction.selectable_labels = false;
        });
    }
}

// ---------------------------------------------------------------- papír

/// Jemné zrno papíru, které se dá skládat vedle sebe beze švů.
pub struct Grain {
    textures: [TextureHandle; 2],
}

const GRAIN: usize = 256;

impl Grain {
    pub fn new(ctx: &Context) -> Self {
        let options = TextureOptions { wrap_mode: TextureWrapMode::Repeat, ..TextureOptions::NEAREST };
        let textures = [(&DAY, 1.0), (&NIGHT, 0.8)]
            .map(|(p, strength)| ctx.load_texture("zrno", grain_image(p.paper, strength), options));
        Self { textures }
    }

    /// Papír přes celou plochu.
    pub fn paint(&self, painter: &Painter, rect: Rect) {
        let dark = painter.ctx().theme() == egui::Theme::Dark;
        let size = rect.size() * painter.pixels_per_point() / GRAIN as f32;
        let uv = Rect::from_min_size(Pos2::ZERO, size);
        painter.image(self.textures[dark as usize].id(), rect, uv, Color32::WHITE);
    }
}

fn grain_image(paper: Color32, strength: f32) -> ColorImage {
    let mut rng = Rng::new(20_270_101);
    let mut shade = vec![0.0_f32; GRAIN * GRAIN];
    for s in &mut shade {
        *s = rng.range(-2.2, 2.2);
    }
    // Vlákna v papíru.
    for _ in 0..260 {
        let (mut x, mut y) = (rng.range(0.0, GRAIN as f32), rng.range(0.0, GRAIN as f32));
        let mut angle = rng.range(0.0, std::f32::consts::TAU);
        let depth = rng.range(-5.0, 2.5);
        for _ in 0..rng.range(6.0, 26.0) as usize {
            let wrap = |v: f32| (v.rem_euclid(GRAIN as f32) as usize).min(GRAIN - 1);
            shade[wrap(y) * GRAIN + wrap(x)] += depth;
            angle += rng.range(-0.25, 0.25);
            x += angle.cos();
            y += angle.sin();
        }
    }
    let pixels = shade
        .iter()
        .map(|s| {
            let [r, g, b, _] = paper.to_array();
            let tone = |c: u8| (c as f32 + s * strength).round().clamp(0.0, 255.0) as u8;
            Color32::from_rgb(tone(r), tone(g), tone(b))
        })
        .collect();
    ColorImage::new([GRAIN, GRAIN], pixels)
}

/// Linky sešitu. `first` je první z nich, každá přesně jeden pixel obrazovky.
pub fn rule_lines(painter: &Painter, rect: Rect, first: f32, color: Color32) -> Shape {
    let skipped = ((rect.top() - first) / LINE).ceil().max(0.0);
    let lines = (0..)
        .map(|i| first + (skipped + i as f32) * LINE)
        .take_while(|y| *y < rect.bottom())
        .map(|y| rule_line(painter, rect.x_range(), y, color))
        .collect();
    Shape::Vec(lines)
}

pub fn rule_line(painter: &Painter, x: Rangef, y: f32, color: Color32) -> Shape {
    let scale = painter.pixels_per_point();
    let top = (y * scale).round() / scale;
    Shape::rect_filled(Rect::from_x_y_ranges(x, top..=top + 1.0 / scale), 0, color)
}

pub fn margin_line(painter: &Painter, rect: Rect, color: Color32) {
    painter.vline(rect.left() + MARGIN, rect.y_range(), Stroke::new(1.0, color));
}

// ---------------------------------------------------------------- tahy od ruky

const STEP: f32 = 12.0;

/// Sloupce tahu zleva doprava: horní a dolní okraj. Tah je vždycky trochu
/// šikmý a nerovný, ale pro stejné `seed` pokaždé stejně.
pub fn stroke_shape(x0: f32, x1: f32, center: f32, height: f32, seed: u32) -> Vec<[Pos2; 2]> {
    let mut rng = Rng::new(seed);
    let rise = rng.range(2.2, 4.2) * if rng.next() & 1 == 0 { 1.0 } else { -1.0 };
    let bow = rng.range(-0.8, 0.8);
    let rough = (height * 0.04).clamp(0.15, 0.8);
    let slant = (height * 0.14).min(3.0) * rng.range(0.4, 1.0);
    let left = x0 - slant - rng.range(1.0, 3.0);
    let right = x1 + slant + rng.range(1.0, 3.0);

    let length = right - left;
    let inner = (length / STEP).floor() as usize;
    let mut xs: Vec<f32> = (0..=inner).map(|i| left + i as f32 * STEP).collect();
    if inner > 0 && right - xs[inner] < STEP / 2.0 {
        xs.pop();
    }
    xs.push(right);

    let last = xs.len() - 1;
    xs.into_iter()
        .enumerate()
        .map(|(i, x)| {
            let t = (x - left) / length;
            let middle = center + rise * (t - 0.5) + bow * (t * std::f32::consts::PI).sin();
            let edge = i == 0 || i == last;
            let half = height / 2.0 * if edge { 0.9 } else { 1.0 };
            let lean = if edge { slant } else { 0.0 };
            let (a, b) = (rng.range(-rough, rough), rng.range(-rough, rough));
            let (a, b) = if edge { (0.0, 0.0) } else { (a, b) };
            [pos2(x + lean, middle - half + a), pos2(x - lean, middle + half + b)]
        })
        .collect()
}

/// Začátek tahu, `t` je díl jeho délky.
pub fn trace(columns: &[[Pos2; 2]], t: f32) -> Vec<[Pos2; 2]> {
    let x = |c: &[Pos2; 2]| (c[0].x + c[1].x) / 2.0;
    match columns {
        [first, .., last] if t > 0.0 && t < 1.0 => {
            let end = x(first) + (x(last) - x(first)) * t;
            let full = columns.iter().take_while(|c| x(c) < end).count().max(1);
            let (a, b) = (&columns[full - 1], &columns[full]);
            let rest = (end - x(a)) / (x(b) - x(a));
            let cut = [a[0].lerp(b[0], rest), a[1].lerp(b[1], rest)];
            columns[..full].iter().copied().chain([cut]).collect()
        }
        _ if t <= 0.0 => Vec::new(),
        _ => columns.to_vec(),
    }
}

/// Začátek lomené čáry, `t` je díl její délky.
pub fn trace_line(points: &[Pos2], t: f32) -> Vec<Pos2> {
    if t <= 0.0 || t >= 1.0 {
        return if t <= 0.0 { Vec::new() } else { points.to_vec() };
    }
    let mut left = points.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>() * t;
    let mut out: Vec<Pos2> = points.first().copied().into_iter().collect();
    for w in points.windows(2) {
        let length = w[0].distance(w[1]);
        if left <= length {
            out.push(w[0].lerp(w[1], if length > 0.0 { left / length } else { 1.0 }));
            break;
        }
        out.push(w[1]);
        left -= length;
    }
    out
}

/// Pás s vyhlazenými okraji.
fn ribbon(mesh: &mut Mesh, columns: &[[Pos2; 2]], color: Color32, feather: f32) {
    if columns.len() < 2 {
        return;
    }
    let base = mesh.vertices.len() as u32;
    let last = columns.len() - 1;
    for (i, [top, bottom]) in columns.iter().enumerate() {
        let out = if i == 0 { -feather } else if i == last { feather } else { 0.0 };
        let fade = if i == 0 || i == last { Color32::TRANSPARENT } else { color };
        // Krajní sloupec zdvojíme, aby byl vyhlazený i konec tahu.
        let mut push = |dx: f32, inner: Color32| {
            for (p, dy, c) in [
                (top, -feather, Color32::TRANSPARENT),
                (top, 0.0, inner),
                (bottom, 0.0, inner),
                (bottom, feather, Color32::TRANSPARENT),
            ] {
                mesh.vertices.push(Vertex { pos: *p + vec2(dx, dy), uv: WHITE_UV, color: c });
            }
        };
        if i == 0 {
            push(out, fade);
            push(0.0, color);
        } else if i == last {
            push(0.0, color);
            push(out, fade);
        } else {
            push(0.0, color);
        }
    }
    let total = (mesh.vertices.len() as u32 - base) / 4;
    for column in 0..total - 1 {
        for row in 0..3 {
            let a = base + column * 4 + row;
            mesh.indices.extend([a, a + 1, a + 4, a + 1, a + 5, a + 4]);
        }
    }
}

/// Tah perem přes vodorovný úsek `x` textu, který stojí na účaří `baseline`.
/// Nakreslí z něj díl `drawn`, celý je 1.
pub fn pen_stroke(pen: Pen, x: [f32; 2], baseline: f32, seed: u32, p: &Palette, drawn: f32) -> Shape {
    let color = p.pen(pen);
    if pen == Pen::Circle {
        let path = circle_shape(x[0], x[1], baseline - 4.5, seed);
        return Shape::line(trace_line(&path, drawn), Stroke::new(1.6, color));
    }
    let stroke = |center, height| trace(&stroke_shape(x[0], x[1], center, height, seed), drawn);
    let mut mesh = Mesh::default();
    match pen {
        Pen::Underline => ribbon(&mut mesh, &stroke(baseline + 4.5, 1.7), color, 0.7),
        Pen::Strike => ribbon(&mut mesh, &stroke(baseline - 5.5, 1.5), color, 0.7),
        _ => {
            let shape = stroke(baseline - 5.5, 20.0);
            ribbon(&mut mesh, &shape, color.gamma_multiply(0.88), 0.8);
            // Druhý, užší průchod: fix nikdy nepustí barvu všude stejně.
            let mut rng = Rng::new(seed ^ 0x5bd1_e995);
            let (from, to) = (rng.range(0.5, 0.62), rng.range(0.86, 0.96));
            let streak: Vec<[Pos2; 2]> =
                shape.iter().map(|[a, b]| [a.lerp(*b, from), a.lerp(*b, to)]).collect();
            let deeper = Color32::from_rgb(
                (color.r() as f32 * 0.93) as u8,
                (color.g() as f32 * 0.9) as u8,
                (color.b() as f32 * 0.88) as u8,
            );
            ribbon(&mut mesh, &streak, deeper.gamma_multiply(0.55), 1.6);
        }
    }
    Shape::mesh(mesh)
}

/// Políčko od ruky. `frame` a `tick` říkají, kolik je z něj a z fajfky nakreslené.
pub fn check_shape(center: Pos2, frame: f32, tick: f32, pencil: Color32, p: &Palette) -> Shape {
    let at = |v: [f32; 2]| center + vec2(v[0], v[1]);
    let corners = [[-6.5, -6.0], [6.0, -7.0], [6.8, 6.2], [-6.0, 6.8]].map(at);
    let pencil = Stroke::new(1.3, pencil);
    let mut shapes = vec![if frame < 1.0 {
        let [a, b, c, d] = corners;
        Shape::line(trace_line(&[a, b, c, d, a], frame), pencil)
    } else {
        Shape::closed_line(corners.to_vec(), pencil)
    }];
    if tick > 0.0 {
        let path = [[-4.0, -0.5], [-0.8, 4.0], [8.5, -9.0]].map(at);
        shapes.push(Shape::line(trace_line(&path, tick), Stroke::new(2.4, p.red)));
    }
    Shape::Vec(shapes)
}

/// Kroužek tužkou kolem textu od `x0` do `x1`. Konce se minou a přetáhnou,
/// u delšího textu je kroužek hranatější, aby zbytečně nezabíral místo.
pub fn circle_shape(x0: f32, x1: f32, center: f32, seed: u32) -> Vec<Pos2> {
    use std::f32::consts::TAU;
    /// Kam nejdál od středu sahají písmena.
    const LETTERS: f32 = 9.5;
    let mut rng = Rng::new(seed);
    let half = (x1 - x0) / 2.0;
    let power = (2.0 + half / 30.0).clamp(2.2, 6.0);
    let ry = rng.range(13.6, 14.6);
    // Nejmenší poloměr, při kterém oblouk ještě mine rohy textu.
    let rx = half / (1.0 - (LETTERS / ry).powf(power)).powf(1.0 / power) + rng.range(2.0, 3.5);
    let tilt = rng.range(0.6, 1.6) * if rng.next() & 1 == 0 { 1.0 } else { -1.0 };
    let start = rng.range(3.5, 4.3);
    let sweep = TAU + rng.range(0.25, 0.55);
    let drift = rng.range(1.2, 2.2);
    let wobble = (rng.range(0.0, TAU), rng.range(0.2, 0.5));
    let middle = pos2((x0 + x1) / 2.0, center);

    let steps = (28.0 + half / 6.0).min(90.0) as usize;
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let angle = start + sweep * t;
            let bend = |v: f32| v.signum() * v.abs().powf(2.0 / power);
            let out = drift * t + wobble.1 * (1.0 + (angle * 2.0 + wobble.0).sin());
            let (x, y) = (bend(angle.cos()), bend(angle.sin()));
            middle + vec2(x * (rx + out), y * (ry + out) + tilt * x)
        })
        .collect()
}

// ---------------------------------------------------------------- sazba lístku

/// Místo pro políčko před textem úkolu.
const BOX_SPACE: f32 = 25.0;
/// Značky nadpisů a úkolů v textu zůstávají, jen se sázejí tak malé, že nejsou vidět.
const HIDDEN: f32 = 1.0;

pub fn line_format(font: FontId, color: Color32) -> TextFormat {
    TextFormat { font_id: font, color, line_height: Some(LINE), ..Default::default() }
}

/// Název a nadpisy tučně, úkoly odsazené za políčko a hotové zešedlé.
pub fn layout_page(text: &str, width: f32, p: &Palette) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let mut title_done = false;
    for (line, source) in text::lines(text).iter().zip(text.split_inclusive('\n')) {
        let content = source.char_indices().nth(line.content - line.start).map_or(source.len(), |(i, _)| i);
        let (hidden, visible) = if line.kind == Kind::Plain { ("", source) } else { source.split_at(content) };
        let is_title = !title_done && !visible.trim().is_empty();
        title_done |= is_title;

        let todo = matches!(line.kind, Kind::Todo { .. });
        if !hidden.is_empty() {
            let space = if todo { BOX_SPACE + (line.mark - line.start) as f32 * 7.0 } else { 0.0 };
            job.append(hidden, space, line_format(FontId::proportional(HIDDEN), Color32::TRANSPARENT));
            if let Some(section) = job.sections.last_mut().filter(|_| todo) {
                debug_assert_eq!(section.byte_range.end, ByteIndex(job.text.len()));
                section.wrap_indent = space;
            }
        }
        let font = if is_title || line.kind == Kind::Heading { title_font() } else { body_font() };
        let color = if line.kind == (Kind::Todo { done: true }) { p.pencil } else { p.ink };
        job.append(visible, 0.0, line_format(font, color));
    }
    job
}

/// Podtržení nadpisů a středy políček u úkolů.
pub fn line_shapes(
    lines: &[Line],
    galley: &Galley,
    origin: Pos2,
    base: f32,
    p: &Palette,
    motion: &Motion,
) -> (Shape, Vec<(Pos2, Line)>) {
    let (mut shapes, mut boxes) = (Vec::new(), Vec::new());
    let mut special = lines.iter().filter(|l| l.kind != Kind::Plain).enumerate().peekable();
    let mut first = 0;
    for row in &galley.rows {
        let end = first + row.char_count_excluding_newline().0;
        let next = first + row.char_count_including_newline().0;
        let rect = row.rect().translate(origin.to_vec2());
        while special.next_if(|(_, l)| l.end < first).is_some() {}
        if let Some((nth, line)) = special.peek().filter(|(_, l)| l.start <= first) {
            let x = |at: usize| rect.left() + row.x_offset(CharIndex(at - first));
            if line.kind != Kind::Heading {
                if line.start == first {
                    boxes.push((pos2(x(first) - BOX_SPACE + 9.0, rect.top() + base - 5.5), (*line).clone()));
                }
            } else if line.content.max(first) < end {
                let shape = stroke_shape(x(line.content.max(first)), x(end), rect.top() + base + 6.0, 1.6, 41 + *nth as u32);
                let mut mesh = Mesh::default();
                ribbon(&mut mesh, &trace(&shape, motion.line(line)), p.ink.gamma_multiply(0.85), 0.7);
                shapes.push(Shape::mesh(mesh));
            }
        }
        first = next;
    }
    (Shape::Vec(shapes), boxes)
}

/// Jak hluboko pod horní hranou linky je účaří běžného písma.
pub fn baseline(ui: &Ui) -> f32 {
    let format = TextFormat { font_id: body_font(), line_height: Some(LINE), ..Default::default() };
    let galley = ui.fonts_mut(|f| f.layout_job(LayoutJob::single_section("x".into(), format)));
    galley.rows[0].glyphs[0].pos.y
}

/// Jeden řádek zkrácený třemi tečkami, když se nevejde.
pub fn layout_line(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Napíše řádek tak, aby stál na účaří `pos.y`.
pub fn write_galley(ui: &Ui, pos: Pos2, galley: Arc<Galley>, color: Color32) {
    let ascent = galley.rows.first().and_then(|r| r.glyphs.first()).map_or(0.0, |g| g.pos.y);
    ui.painter().galley(pos2(pos.x, pos.y - ascent), galley, color);
}

pub fn write(ui: &Ui, pos: Pos2, text: &str, font: FontId, color: Color32, width: f32) {
    write_galley(ui, pos, layout_line(ui, text, font, color, width), color);
}

/// Vodorovný rozsah znaků v jednořádkovém textu začínajícím na `left`.
pub fn span(galley: &Galley, chars: Range<usize>, left: f32) -> Option<[f32; 2]> {
    let row = galley.rows.first()?;
    let count = row.char_count_excluding_newline().0;
    let end = chars.end.min(count);
    (chars.start < end).then(|| [chars.start, end].map(|c| left + row.x_offset(CharIndex(c))))
}

/// Všechny tahy poznámky. Vrací zvlášť ty pod textem a ty přes text.
pub fn mark_shapes(marks: &[Mark], galley: &Galley, origin: Pos2, p: &Palette, motion: &Motion) -> (Shape, Shape) {
    let (mut under, mut over) = (Vec::new(), Vec::new());
    let mut first = 0;
    for (index, row) in galley.rows.iter().enumerate() {
        let count = row.char_count_excluding_newline().0;
        for m in marks.iter().filter(|m| m.start < first + count && first < m.end) {
            let mut from = m.start.saturating_sub(first);
            let mut to = (m.end - first).min(count);
            while to > from && row.glyphs[to - 1].chr.is_whitespace() {
                to -= 1;
            }
            while from < to && row.glyphs[from].font_height < 4.0 * HIDDEN {
                from += 1;
            }
            if from >= to {
                continue;
            }
            let rect = row.rect().translate(origin.to_vec2());
            let x = [from, to].map(|c| rect.left() + row.x_offset(CharIndex(c)));
            let baseline = rect.top() + row.glyphs[from].pos.y;
            // Přes víc řádků se kreslí postupně, jeden po druhém.
            let drawn = (motion.reach(m) - (first + from) as f32) / (to - from) as f32;
            let shape = pen_stroke(m.pen, x, baseline, m.seed.wrapping_add(index as u32 * 0x9E37), p, drawn);
            if matches!(m.pen, Pen::Strike | Pen::Circle) { over.push(shape) } else { under.push(shape) }
        }
        first += row.char_count_including_newline().0;
    }
    (Shape::Vec(under), Shape::Vec(over))
}

/// Stálé semínko z textu, pro tahy v ovládání.
pub fn seed_of(text: &str) -> u32 {
    text.bytes().fold(2_166_136_261, |h, b| (h ^ b as u32).wrapping_mul(16_777_619))
}

pub fn fresh_seed() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.subsec_nanos() ^ d.as_secs() as u32)
}

struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// Splitmix32.
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9);
        let mut z = self.0;
        z = (z ^ (z >> 16)).wrapping_mul(0x21F0_AAAD);
        z = (z ^ (z >> 15)).wrapping_mul(0x735A_2D97);
        z ^ (z >> 15)
    }

    fn range(&mut self, from: f32, to: f32) -> f32 {
        from + (to - from) * (self.next() >> 8) as f32 / (1 << 24) as f32
    }
}

