//! Vykreslí hlavní obrazovky do PNG, bez okna na ploše.
//! `cargo run --example snimky -- <složka pro obrázky>`

use std::path::PathBuf;

use eframe::egui::{self, Event, Key, Modifiers, ViewportCommand};
use listek::marks::{Mark, Pen};
use listek::notebook::Notebook;
use listek::platform::Window;
use listek::settings::{Paper, Settings, Writing};
use listek::store::Store;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

const NOTE: &str = "Výlet na Ještěd\nsobota 9. ledna, sraz v 8:15 u kašny\n# Vzít s sebou\n[x] svačina a čaj v termosce\n[ ] teplé rukavice\n[ ] lyže od Terezy, ty delší, a vosk na mokrý sníh\n# Cestou\nVyzvednout balík do 18:00, heslo je žluťoučký kůň.";

struct Shot {
    name: &'static str,
    paper: Paper,
    writing: Writing,
    size: [f32; 2],
    keys: Vec<Event>,
}

struct Camera {
    notebook: Option<Notebook>,
    shots: Vec<Shot>,
    frame: usize,
    inject: Vec<Event>,
    notes: PathBuf,
    out: PathBuf,
}

fn key(modifiers: Modifiers, key: Key) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

impl eframe::App for Camera {
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        raw.events.append(&mut self.inject);
        raw.focused = true;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.request_repaint();
        let Some(shot) = self.shots.first_mut() else {
            return ctx.send_viewport_cmd(ViewportCommand::Close);
        };
        let notebook = self.notebook.get_or_insert_with(|| {
            let settings = Settings { paper: shot.paper, writing: shot.writing, ..Default::default() };
            Notebook::new(Store::open(&self.notes).unwrap(), settings)
        });
        if shot.name.contains("mobil") {
            notebook.phone.code = Some(format!("LISTEK1:192.168.1.20:47821:{}:{}", "3A9F".repeat(16), "C07B".repeat(8)));
            if self.frame == 25 {
                notebook.show_phone();
            }
        }
        notebook.ui(ui);
        self.frame += 1;
        match self.frame {
            1 => ctx.send_viewport_cmd(ViewportCommand::InnerSize(shot.size.into())),
            // Film: poslední klávesa až po ustálení a pak každý snímek zvlášť.
            f if shot.name.starts_with("film") && f >= 50 => match f {
                50 => self.inject.append(&mut shot.keys),
                51..=63 => {
                    let path = self.out.join(format!("{}-{:02}.png", shot.name, f - 51));
                    ctx.request_screenshot(move |image| save(&path, &image));
                }
                80 => {
                    self.shots.remove(0);
                    self.notebook = None;
                    self.frame = 0;
                }
                _ => {}
            },
            f if f >= 12 && f % 4 == 0 && shot.keys.len() > shot.name.starts_with("film") as usize => {
                self.inject.push(shot.keys.remove(0));
            }
            60 => {
                let path = self.out.join(format!("{}.png", shot.name));
                ctx.request_screenshot(move |image| save(&path, &image));
            }
            70 => {
                self.shots.remove(0);
                self.notebook = None;
                self.frame = 0;
            }
            _ => {}
        }
    }
}

fn save(path: &std::path::Path, image: &egui::ColorImage) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, image.resolution()[0] as u32, image.resolution()[1] as u32);
    encoder.set_color(png::ColorType::Rgba);
    let bytes: Vec<u8> = image.pixels().iter().flat_map(|c| c.to_array()).collect();
    encoder.write_header().unwrap().write_image_data(&bytes).unwrap();
}

fn main() -> eframe::Result {
    let out = PathBuf::from(std::env::args().nth(1).expect("chybí složka pro obrázky"));
    let notes = out.join("lístky");
    let _ = std::fs::remove_dir_all(&notes);
    let mut store = Store::open(&notes).unwrap();
    for (id, text) in [
        ("2026-11-02 08.10.00.txt", "Wifi na chatě\nsíť Borovice, heslo na zadní straně routeru"),
        ("2026-12-03 19.45.00.txt", "Knihy k přečtení\nSaturnin, Spalovač mrtvol, Babička"),
        ("2026-12-20 12.00.00.txt", "Zavolat do servisu kvůli kotli"),
        ("2026-12-28 16.30.00.txt", "Nápad na dárek pro mámu\nkeramika, nebo kurz vaření"),
    ] {
        store.save(id, text, &[]).unwrap();
    }
    let chars = |needle: &str| {
        let start = NOTE[..NOTE.find(needle).unwrap()].chars().count();
        (start, start + needle.chars().count())
    };
    let marks: Vec<Mark> = [
        ("8:15", Pen::Circle),
        ("teplé rukavice", Pen::Yellow),
        ("Terezy", Pen::Blue),
        ("čaj v termosce", Pen::Strike),
        ("Vyzvednout balík", Pen::Pink),
        ("do 18:00, heslo", Pen::Circle),
        ("žluťoučký kůň", Pen::Underline),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (needle, pen))| {
        let (start, end) = chars(needle);
        Mark { start, end, pen, seed: 77 + i as u32 * 31 }
    })
    .collect();
    store.save("2027-01-01 09.05.00.txt", NOTE, &marks).unwrap();

    let ctrl = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
    let alt = Modifiers::ALT;
    let size = [540.0, 440.0];
    let shot = |name, paper, writing, size, keys| Shot { name, paper, writing, size, keys };
    let older = || vec![key(alt, Key::ArrowLeft)];
    let select = || {
        let mut keys = older();
        keys.push(key(ctrl, Key::Home));
        keys.extend([key(Modifiers::NONE, Key::ArrowDown), key(Modifiers::NONE, Key::ArrowDown)]);
        keys.push(key(Modifiers::SHIFT, Key::End));
        keys
    };
    let then = |mut keys: Vec<Event>, last: Event| {
        keys.push(last);
        keys
    };
    let task = || {
        let mut keys = older();
        keys.push(key(ctrl, Key::Home));
        keys.extend((0..4).map(|_| key(Modifiers::NONE, Key::ArrowDown)));
        keys
    };
    let search = || vec![key(ctrl, Key::F), Event::Text("na".into())];
    let shots = vec![
        shot("1-prazdny", Paper::White, Writing::Hand, size, vec![]),
        shot("2-listek", Paper::White, Writing::Hand, size, older()),
        shot("3-fixy", Paper::White, Writing::Hand, size, select()),
        shot("4-seznam", Paper::White, Writing::Hand, size, vec![key(ctrl, Key::F)]),
        shot("5-hledani", Paper::White, Writing::Hand, size, search()),
        shot("9-nastaveni", Paper::White, Writing::Hand, size, vec![key(ctrl, Key::Comma)]),
        shot("12-mobil", Paper::White, Writing::Hand, size, vec![key(ctrl, Key::Comma)]),
        shot("13-mobil-maly", Paper::White, Writing::Hand, [400.0, 260.0], vec![key(ctrl, Key::Comma)]),
        shot("6-tmavy", Paper::Dark, Writing::Hand, size, older()),
        shot("7-tiskaci", Paper::White, Writing::Print, size, older()),
        shot("8-maly", Paper::White, Writing::Hand, [400.0, 260.0], older()),
        shot("11-uzky-prazdny", Paper::White, Writing::Hand, [400.0, 400.0], vec![]),
        shot("10-uzky", Paper::White, Writing::Hand, [400.0, 520.0], older()),
        shot("film-kruh", Paper::White, Writing::Hand, size, then(select(), key(ctrl, Key::Num7))),
        shot("film-fix", Paper::White, Writing::Hand, size, then(select(), key(ctrl, Key::Num3))),
        shot("film-paleta", Paper::White, Writing::Hand, size, select()),
        shot("film-listovani", Paper::White, Writing::Hand, size, then(older(), key(alt, Key::ArrowLeft))),
        shot("film-fajfka", Paper::White, Writing::Hand, size, then(task(), key(ctrl, Key::Enter))),
        shot("film-seznam", Paper::White, Writing::Hand, size, vec![key(ctrl, Key::F), key(Modifiers::NONE, Key::ArrowDown)]),
    ];
    let viewport = listek::shell::options().viewport.with_active(false).with_taskbar(false);
    eframe::run_native(
        "Snímky",
        eframe::NativeOptions { viewport, multisampling: 0, ..Default::default() },
        Box::new(|cc| {
            if let RawWindowHandle::Win32(h) = cc.window_handle()?.as_raw() {
                Window::new(h.hwnd.get()).cloak(true);
            }
            Ok(Box::new(Camera { notebook: None, shots, frame: 0, inject: vec![], notes, out }))
        }),
    )
}
