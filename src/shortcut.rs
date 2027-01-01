//! Globální klávesová zkratka: převod ze stisku a český popis.

use eframe::egui::{Key, Modifiers};
use global_hotkey::hotkey::{HotKey, Modifiers as Mods};

pub const DEFAULT: &str = "control+shift+space";

/// Odmítne zkratky, které by rozbily psaní nebo kopírování v jiných programech.
pub fn from_press(modifiers: Modifiers, key: Key) -> Result<HotKey, &'static str> {
    let name = key.name();
    let function_key = name.strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok());
    let plain = name.len() == 1 && name.chars().all(|c| c.is_ascii_alphanumeric());
    if !function_key && !plain && !matches!(key, Key::Space | Key::Insert) {
        return Err("Použij písmeno, číslici, mezerník nebo F1 až F24.");
    }
    if modifiers.ctrl && modifiers.alt {
        return Err("Ctrl+Alt je na české klávesnici pravý Alt, nešly by psát znaky jako @ a {.");
    }
    if !function_key && !modifiers.ctrl && !modifiers.alt {
        return Err("Přidej Ctrl+Shift nebo Alt.");
    }
    if plain && modifiers.ctrl && !modifiers.shift {
        return Err("Přidej k Ctrl ještě Shift, jinak by nefungovalo třeba kopírování.");
    }
    let mut text = String::new();
    for (on, part) in [(modifiers.ctrl, "control+"), (modifiers.shift, "shift+"), (modifiers.alt, "alt+")] {
        if on {
            text.push_str(part);
        }
    }
    text.push_str(name);
    text.parse().map_err(|_| "Tuhle klávesu použít nejde.")
}

pub fn label(hotkey: &HotKey) -> String {
    let mut out = String::new();
    for (flag, name) in [
        (Mods::CONTROL, "Ctrl+"),
        (Mods::SHIFT, "Shift+"),
        (Mods::ALT, "Alt+"),
        (Mods::META, "Win+"),
    ] {
        if hotkey.mods.contains(flag) {
            out.push_str(name);
        }
    }
    let key = hotkey.key.to_string();
    let key = key.strip_prefix("Key").or(key.strip_prefix("Digit")).unwrap_or(&key);
    out.push_str(if key == "Space" { "Mezerník" } else { key });
    out
}
