//! Okno, ikona u hodin a globální zkratka kolem `Notebook`.

use std::cell::Cell;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::{self, Color32, ViewportCommand, WindowLevel};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::args::{Args, autostart_command};
use crate::link::{self, Identity, Link};
use crate::notebook::{Command, Notebook, Phone};
use crate::paper::Palette;
use crate::platform::{self, Instance, RUN_KEY, Window};
use crate::update::{self, Updater, Version};
use crate::{icon, shortcut};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Request {
    Hotkey,
    NewPage,
    ShowLast,
    List,
    Settings,
    /// Mobil se připojil nebo něco změnil.
    Phone,
    /// Je co říct o aktualizaci.
    Update,
    Quit,
}

/// Skrytý start. eframe okno po prvním snímku samo ukáže, takže se musí počkat na to,
/// a teprve pak jde schovat a odkrýt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HiddenStart {
    Opening,
    Hiding,
    Over,
}

impl HiddenStart {
    pub fn next(self, visible: bool) -> Self {
        match (self, visible) {
            (Self::Opening, false) => Self::Opening,
            (Self::Opening | Self::Hiding, true) => Self::Hiding,
            (Self::Hiding, false) | (Self::Over, _) => Self::Over,
        }
    }
}

pub struct Shell {
    notebook: Notebook,
    args: Args,
    settings_path: PathBuf,
    window: Window,
    requests: Receiver<Request>,
    send: Sender<Request>,
    phone_path: PathBuf,
    identity: Option<Identity>,
    link: Option<Link>,
    updater: Option<Updater>,
    /// Po skončení se má spustit nová verze.
    restart: Rc<Cell<bool>>,
    hotkeys: Option<GlobalHotKeyManager>,
    registered: Option<HotKey>,
    _tray: Option<TrayIcon>,
    /// Okno čeká, až se dokreslí, a pak se ukáže.
    showing: bool,
    to_front: bool,
    hidden_start: HiddenStart,
    quitting: bool,
    quit_refused: bool,
    caption: Option<Color32>,
}

pub fn options() -> eframe::NativeOptions {
    let side = 64;
    let image = egui::IconData { rgba: icon::pixels(side), width: side, height: side };
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Lístek")
            .with_icon(Arc::new(image))
            .with_inner_size([540.0, 440.0])
            .with_min_inner_size([400.0, 260.0]),
        centered: true,
        multisampling: 0,
        ..Default::default()
    }
}

impl Shell {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        mut notebook: Notebook,
        args: Args,
        settings_path: PathBuf,
        instance: &Instance,
        restart: Rc<Cell<bool>>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let RawWindowHandle::Win32(handle) = cc.window_handle()?.as_raw() else {
            return Err("Lístek běží jen ve Windows.".into());
        };
        let window = Window::new(handle.hwnd.get());
        window.no_animation();
        window.cloak(args.hidden);
        if let Some(place) = notebook.settings.window {
            window.set_place(place);
        }

        let (send, requests) = channel();
        listen(&cc.egui_ctx, &send, instance);
        notebook.lively = platform::animations();
        notebook.autostart = platform::autostart(RUN_KEY) == Some(command_line(&args));

        let phone_path = settings_path.with_file_name(if args.folder.is_some() { ".mobil.json" } else { "mobil.json" });
        let mut shell = Self {
            notebook,
            identity: Identity::load(&phone_path),
            link: None,
            updater: None,
            restart,
            phone_path,
            send,
            settings_path,
            window,
            requests,
            hotkeys: GlobalHotKeyManager::new().ok(),
            registered: None,
            _tray: tray().ok(),
            showing: false,
            to_front: !args.hidden,
            hidden_start: if args.hidden { HiddenStart::Opening } else { HiddenStart::Over },
            quitting: false,
            quit_refused: false,
            caption: None,
            args,
        };
        shell.register_hotkey();
        shell.set_level(&cc.egui_ctx);
        shell.start_link(&cc.egui_ctx);
        shell.start_updates(&cc.egui_ctx);
        Ok(shell)
    }

    fn start_updates(&mut self, ctx: &egui::Context) {
        if let (Some(version), Ok(exe)) = (Version::built(), std::env::current_exe()) {
            let (send, ctx) = (self.send.clone(), ctx.clone());
            self.updater = Some(Updater::start(exe, version, move || {
                let _ = send.send(Request::Update);
                ctx.request_repaint();
            }));
        }
        self.update_event(ctx);
    }

    /// Novou verzi zapne, jen když je okno schované a nikomu tím nezmizí pod rukama.
    fn update_event(&mut self, ctx: &egui::Context) {
        let last = self.updater.as_ref().map_or(Ok(None), Updater::last);
        self.notebook.version = update::about(Version::built(), &last);
        if matches!(last, Ok(Some(_))) && !self.is_shown() && !self.showing && self.notebook.leave() {
            self.restart.set(true);
            self.quitting = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn register_hotkey(&mut self) {
        let wanted = self.notebook.settings.shortcut.parse::<HotKey>();
        let wanted = wanted.unwrap_or_else(|_| shortcut::DEFAULT.parse().expect("výchozí zkratka je platná"));
        if self.registered == Some(wanted) {
            return;
        }
        self.release_hotkey();
        let done = self.hotkeys.as_ref().is_some_and(|h| h.register(wanted).is_ok());
        self.registered = done.then_some(wanted);
        self.notebook.shortcut_error = (!done).then(|| {
            format!("Zkratku {} už má jiný program, změň ji v Nastavení.", shortcut::label(&wanted))
        });
    }

    fn release_hotkey(&mut self) {
        if let (Some(hotkeys), Some(old)) = (&self.hotkeys, self.registered.take()) {
            let _ = hotkeys.unregister(old);
        }
    }

    /// Čeká na mobil, jen když si ho uživatel dřív připojil.
    fn start_link(&mut self, ctx: &egui::Context) {
        let Some(identity) = &self.identity else { return };
        let (send, ctx) = (self.send.clone(), ctx.clone());
        let bind = self.args.address.unwrap_or(Ipv4Addr::UNSPECIFIED);
        let started = Link::start(identity, self.notebook.store().dir(), bind, link::PORT, move || {
            let _ = send.send(Request::Phone);
            ctx.request_repaint();
        });
        self.notebook.phone = Phone { device: identity.device.clone(), ..Default::default() };
        match (started, self.args.address.or_else(link::home_address)) {
            (Ok(link), Some(address)) => {
                self.notebook.phone.code = Some(link.code(identity, &[address]));
                self.link = Some(link);
            }
            (Ok(link), None) => {
                self.notebook.phone.code = Some(link.code(identity, &[]));
                self.notebook.phone.problem = Some("Počítač teď není v žádné síti.".into());
                self.link = Some(link);
            }
            (Err(e), _) => self.notebook.phone.problem = Some(format!("Na mobil nejde čekat: {e}")),
        }
    }

    fn set_phone(&mut self, on: bool, ctx: &egui::Context) {
        self.link = None;
        self.identity = None;
        self.notebook.phone = Phone::default();
        if !on {
            // Starý kód tím přestane platit i pro mobil, který ho už má.
            let _ = std::fs::remove_file(&self.phone_path);
            return;
        }
        let made = Identity::create().and_then(|i| i.save(&self.phone_path).map(|()| i));
        match made {
            Ok(identity) => {
                self.identity = Some(identity);
                self.start_link(ctx);
            }
            Err(e) => self.notebook.phone.problem = Some(format!("Spojení nejde připravit: {e}")),
        }
    }

    fn phone_event(&mut self) {
        let device = self.link.as_ref().and_then(Link::device);
        if let Some(identity) = &mut self.identity
            && identity.device != device
        {
            identity.device = device.clone();
            let _ = identity.save(&self.phone_path);
            self.notebook.phone.device = device;
        }
        // Schované okno si změny načte, až se ukáže.
        if self.is_shown() {
            self.notebook.synced();
        }
    }

    fn set_level(&self, ctx: &egui::Context) {
        let on_top = self.notebook.settings.on_top;
        let level = if on_top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal };
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.notebook.settings.save(&self.settings_path) {
            self.notebook.say(&format!("Nastavení nejde uložit: {e}"));
        }
    }

    fn is_shown(&self) -> bool {
        self.window.is_visible() && self.hidden_start == HiddenStart::Over
    }

    fn show(&mut self, ctx: &egui::Context) {
        if self.is_shown() {
            if self.window.is_minimized() {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            }
            self.window.bring_to_front();
            ctx.request_repaint();
        } else {
            self.notebook.lively = platform::animations();
            self.notebook.appear();
            // Nejdřív nakreslit, až potom ukázat, jinak by problikl starý obsah.
            self.showing = true;
            ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
        }
    }

    fn handle(&mut self, request: Request, ctx: &egui::Context) {
        match request {
            Request::Hotkey if self.is_shown() && self.window.is_foreground() => {
                self.notebook.hide();
                return;
            }
            Request::Hotkey | Request::NewPage => self.notebook.new_page(),
            Request::ShowLast => self.notebook.wake(),
            Request::Phone => return self.phone_event(),
            Request::Update => return self.update_event(ctx),
            Request::List => self.notebook.show_list(),
            Request::Settings => self.notebook.show_settings(),
            Request::Quit => {
                // Když text nejde uložit, první pokus o ukončení ho radši ukáže.
                if self.notebook.leave() || self.quit_refused {
                    self.quitting = true;
                    self.remember_place();
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                    return;
                }
                self.quit_refused = true;
            }
        }
        self.show(ctx);
    }

    fn remember_place(&mut self) {
        if let Some(place) = self.window.place()
            && self.notebook.settings.window != Some(place)
        {
            self.notebook.settings.window = Some(place);
            self.save_settings();
        }
    }

    fn run_commands(&mut self, ctx: &egui::Context) {
        for command in std::mem::take(&mut self.notebook.commands) {
            match command {
                Command::Hide => {
                    self.remember_place();
                    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                }
                Command::OpenFolder => {
                    let _ = std::process::Command::new("explorer").arg(self.notebook.store().dir()).spawn();
                }
                Command::ApplySettings => {
                    self.save_settings();
                    self.register_hotkey();
                    self.set_level(ctx);
                    ctx.request_repaint();
                }
                Command::Autostart(on) => {
                    let line = command_line(&self.args);
                    match platform::set_autostart(RUN_KEY, on.then_some(line.as_str())) {
                        Ok(()) => self.notebook.autostart = on,
                        Err(e) => self.notebook.say(&format!("Spouštění s Windows nejde změnit: {e}")),
                    }
                }
                Command::Phone(on) => self.set_phone(on, ctx),
                Command::PauseShortcut(true) => self.release_hotkey(),
                Command::PauseShortcut(false) => self.register_hotkey(),
            }
        }
    }
}

impl eframe::App for Shell {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(request) = self.requests.try_recv() {
            self.handle(request, ctx);
        }
        if self.hidden_start != HiddenStart::Over && !self.showing {
            self.hidden_start = self.hidden_start.next(self.window.is_visible());
            match self.hidden_start {
                HiddenStart::Opening => ctx.request_repaint(),
                HiddenStart::Hiding => {
                    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                    ctx.request_repaint();
                }
                HiddenStart::Over => self.window.cloak(false),
            }
        }
        if self.to_front && !self.showing && self.window.is_visible() {
            self.to_front = false;
            self.window.bring_to_front();
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.notebook.hide();
        }
        self.run_commands(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.notebook.ui(ui);
        self.run_commands(&ctx);

        let p = Palette::of(&ctx);
        if self.caption != Some(p.paper) {
            self.caption = Some(p.paper);
            let rgb = |c: Color32| [c.r(), c.g(), c.b()];
            self.window.caption(rgb(p.paper), rgb(p.pencil));
        }
        if std::mem::take(&mut self.showing) {
            self.hidden_start = HiddenStart::Over;
            self.window.cloak(false);
            self.to_front = true;
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.request_repaint();
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }
}

fn command_line(args: &Args) -> String {
    let exe = std::env::current_exe().unwrap_or_default();
    autostart_command(&exe.to_string_lossy(), args)
}

const MENU: [(&str, &str, Request); 4] = [
    ("novy", "Nový lístek", Request::NewPage),
    ("vsechny", "Všechny lístky", Request::List),
    ("nastaveni", "Nastavení", Request::Settings),
    ("ukoncit", "Ukončit", Request::Quit),
];

fn tray() -> Result<TrayIcon, Box<dyn std::error::Error>> {
    let menu = Menu::new();
    for (id, text, request) in MENU {
        if request == Request::Quit {
            menu.append(&PredefinedMenuItem::separator())?;
        }
        menu.append(&MenuItem::with_id(id, text, true, None))?;
    }
    Ok(TrayIconBuilder::new()
        .with_icon(Icon::from_rgba(icon::pixels(32), 32, 32)?)
        .with_tooltip("Lístek")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()?)
}

/// Události přicházejí mimo egui, proto každá okno i probudí.
fn listen(ctx: &egui::Context, send: &Sender<Request>, instance: &Instance) {
    let sender = || {
        let (ctx, send) = (ctx.clone(), send.clone());
        move |request| {
            let _ = send.send(request);
            ctx.request_repaint();
        }
    };
    let ask = sender();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state() == HotKeyState::Pressed {
            ask(Request::Hotkey);
        }
    }));
    let ask = sender();
    TrayIconEvent::set_event_handler(Some(move |e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            ask(Request::ShowLast);
        }
    }));
    let ask = sender();
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        if let Some((_, _, request)) = MENU.iter().find(|(id, ..)| e.id() == id) {
            ask(*request);
        }
    })));
    let ask = sender();
    instance.on_second_start(move || ask(Request::NewPage));
}
