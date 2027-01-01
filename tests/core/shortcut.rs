use eframe::egui::{Key, Modifiers};
use global_hotkey::hotkey::HotKey;
use listek::shortcut::*;

const CTRL_SHIFT: Modifiers = Modifiers { ctrl: true, shift: true, command: true, ..Modifiers::NONE };

#[test]
fn default_parses_and_reads_in_czech() {
    let h: HotKey = DEFAULT.parse().unwrap();
    assert_eq!(label(&h), "Ctrl+Shift+Mezerník");
}

#[test]
fn press_becomes_the_same_hotkey_after_saving() {
    for (mods, key, text) in [
        (CTRL_SHIFT, Key::Space, "Ctrl+Shift+Mezerník"),
        (CTRL_SHIFT, Key::K, "Ctrl+Shift+K"),
        (Modifiers::ALT, Key::Num2, "Alt+2"),
        (Modifiers::NONE, Key::F9, "F9"),
    ] {
        let h = from_press(mods, key).unwrap();
        assert_eq!(label(&h), text);
        assert_eq!(h.to_string().parse::<HotKey>().unwrap(), h);
    }
}

#[test]
fn shortcuts_that_would_break_typing_are_refused() {
    assert!(from_press(Modifiers::NONE, Key::A).is_err());
    assert!(from_press(Modifiers::SHIFT, Key::A).is_err());
    // Ctrl+C by přestalo kopírovat v celých Windows.
    assert!(from_press(Modifiers { ctrl: true, command: true, ..Modifiers::NONE }, Key::C).is_err());
    // Ctrl+Alt je pravý Alt, tedy znaky jako @ a {.
    assert!(from_press(Modifiers { ctrl: true, alt: true, command: true, ..Modifiers::NONE }, Key::V).is_err());
}
