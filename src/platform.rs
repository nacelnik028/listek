//! Tenká vrstva nad Windows API: okno, jediná běžící kopie, spouštění s Windows.

use std::ffi::c_void;
use std::io;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, RECT, WAIT_OBJECT_0,
};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_CLOAK, DWMWA_TEXT_COLOR, DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, CreateEventW, CreateMutexW, GetCurrentThreadId, INFINITE, SetEvent, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, IsZoomed, MB_ICONERROR, MessageBoxW, SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE,
    SWP_NOZORDER, SetForegroundWindow, SetWindowPos, SystemParametersInfoW,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

// ---------------------------------------------------------------- okno

#[derive(Clone, Copy)]
pub struct Window(HWND);

impl Window {
    pub fn new(handle: isize) -> Self {
        Self(handle as HWND)
    }

    fn attribute(self, attribute: i32, value: u32) {
        let value: *const u32 = &value;
        // Starší Windows některé vlastnosti neznají, okno pak jen vypadá obyčejněji.
        unsafe { DwmSetWindowAttribute(self.0, attribute as u32, value.cast::<c_void>(), 4) };
    }

    /// Neviditelné, i když je pro systém otevřené.
    pub fn cloak(self, on: bool) {
        self.attribute(DWMWA_CLOAK as i32, on as u32);
    }

    /// Ukazovat a schovávat okamžitě, bez animace.
    pub fn no_animation(self) {
        self.attribute(DWMWA_TRANSITIONS_FORCEDISABLED as i32, 1);
    }

    /// Záhlaví okna ve stejné barvě jako papír.
    pub fn caption(self, [r, g, b]: [u8; 3], text: [u8; 3]) {
        let pack = |r: u8, g: u8, b: u8| u32::from_le_bytes([r, g, b, 0]);
        self.attribute(DWMWA_CAPTION_COLOR as i32, pack(r, g, b));
        self.attribute(DWMWA_TEXT_COLOR as i32, pack(text[0], text[1], text[2]));
    }

    pub fn is_visible(self) -> bool {
        unsafe { IsWindowVisible(self.0) != 0 }
    }

    pub fn is_minimized(self) -> bool {
        unsafe { IsIconic(self.0) != 0 }
    }

    pub fn is_foreground(self) -> bool {
        unsafe { GetForegroundWindow() == self.0 }
    }

    pub fn bring_to_front(self) {
        unsafe {
            SetForegroundWindow(self.0);
            let other = GetForegroundWindow();
            if other == self.0 || other.is_null() {
                return;
            }
            // Windows někdy přepnutí odmítnou. Připojení ke vstupu okna vpředu to povolí
            // a na rozdíl od falešného stisku Altu nepřepne klávesnici.
            let (theirs, ours) = (GetWindowThreadProcessId(other, null_mut()), GetCurrentThreadId());
            AttachThreadInput(ours, theirs, 1);
            SetForegroundWindow(self.0);
            AttachThreadInput(ours, theirs, 0);
        }
    }

    /// x, y, šířka, výška. `None` pro minimalizované a maximalizované okno.
    pub fn place(self) -> Option<[i32; 4]> {
        unsafe {
            let mut r: RECT = std::mem::zeroed();
            if IsIconic(self.0) != 0 || IsZoomed(self.0) != 0 || GetWindowRect(self.0, &mut r) == 0 {
                return None;
            }
            Some([r.left, r.top, r.right - r.left, r.bottom - r.top])
        }
    }

    /// Vrátí okno na místo, pokud tam pořád je nějaký monitor.
    pub fn set_place(self, [x, y, w, h]: [i32; 4]) {
        // Záhlaví musí zůstat na dosah myši.
        let caption = RECT { left: x + 20, top: y + 5, right: x + w.max(60) - 20, bottom: y + 25 };
        unsafe {
            if w >= 200 && h >= 150 && !MonitorFromRect(&caption, MONITOR_DEFAULTTONULL).is_null() {
                SetWindowPos(self.0, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }
}

/// Nastavení Windows „Efekty animace“.
pub fn animations() -> bool {
    let mut on: i32 = 1;
    let out = (&raw mut on).cast::<c_void>();
    // Když to nejde zjistit, zůstane zapnuto.
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, out, 0) };
    on != 0
}

pub fn error_box(text: &str) {
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("Lístek").as_ptr(), MB_ICONERROR) };
}

// ---------------------------------------------------------------- jediná kopie

/// Drží místo první spuštěné kopie. Další se jen ozvou a skončí.
pub struct Instance {
    mutex: HANDLE,
    event: HANDLE,
}

impl Instance {
    /// `None`: aplikace už běží a dostala zprávu, ať se ukáže.
    pub fn acquire(name: &str) -> Option<Self> {
        unsafe {
            let mutex = CreateMutexW(null(), 0, wide(&format!("Local\\{name}-bezi")).as_ptr());
            let running = GetLastError() == ERROR_ALREADY_EXISTS;
            let event = CreateEventW(null(), 0, 0, wide(&format!("Local\\{name}-ukaz")).as_ptr());
            if running {
                AllowSetForegroundWindow(ASFW_ANY);
                SetEvent(event);
                return None;
            }
            Some(Self { mutex, event })
        }
    }

    /// Uvolní místo pro kopii, kterou tahle před svým koncem spustí.
    pub fn release(self) {
        unsafe { CloseHandle(self.mutex) };
    }

    /// Zavolá `show` pokaždé, když uživatel spustí aplikaci znovu.
    pub fn on_second_start(&self, show: impl Fn() + Send + 'static) {
        let event = self.event as isize;
        std::thread::spawn(move || {
            while unsafe { WaitForSingleObject(event as HANDLE, INFINITE) } == WAIT_OBJECT_0 {
                show();
            }
        });
    }
}

// ---------------------------------------------------------------- spouštění s Windows

pub const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

pub fn autostart(key: &str) -> Option<String> {
    let mut buffer = [0_u16; 2048];
    let mut bytes = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide("Lístek").as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    (result == 0).then(|| String::from_utf16_lossy(&buffer[..(bytes as usize / 2).saturating_sub(1)]))
}

pub fn set_autostart(key: &str, command: Option<&str>) -> io::Result<()> {
    let (key, name) = (wide(key), wide("Lístek"));
    let result = unsafe {
        match command {
            Some(command) => {
                let data = wide(command);
                let bytes = size_of_val(&data[..]) as u32;
                RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, data.as_ptr().cast(), bytes)
            }
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()),
        }
    };
    if result == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(result as i32)) }
}
