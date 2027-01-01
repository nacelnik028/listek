use std::sync::mpsc;
use std::time::Duration;

use listek::args::{Args, autostart_command, parse};
use listek::{icon, platform};

#[test]
fn arguments() {
    let ok = |list: &[&str]| parse(list.iter().map(|s| s.into())).unwrap();
    assert_eq!(ok(&[]), Args::default());
    assert_eq!(ok(&["--skryte"]), Args { hidden: true, ..Default::default() });
    assert_eq!(ok(&["--slozka", "D:\\moje lístky"]).folder.unwrap().to_str(), Some("D:\\moje lístky"));
    assert!(parse(["--slozka".into()]).is_err());
    assert!(parse(["--něco".into()]).is_err());
}

#[test]
fn autostart_command_survives_spaces_and_keeps_folder() {
    let args = Args { folder: Some("D:\\moje lístky".into()), ..Default::default() };
    assert_eq!(autostart_command("C:\\a b\\listek.exe", &Args::default()), "\"C:\\a b\\listek.exe\" --skryte");
    assert_eq!(
        autostart_command("C:\\a b\\listek.exe", &args),
        "\"C:\\a b\\listek.exe\" --skryte --slozka \"D:\\moje lístky\""
    );
}

#[test]
fn autostart_can_be_turned_on_and_off() {
    // Vlastní klíč, ať test nesahá na skutečné spouštění s Windows.
    let key = "Software\\Listek-test";
    platform::set_autostart(key, Some("\"C:\\žluťoučký\\listek.exe\" --skryte")).unwrap();
    assert_eq!(platform::autostart(key).as_deref(), Some("\"C:\\žluťoučký\\listek.exe\" --skryte"));
    platform::set_autostart(key, None).unwrap();
    assert_eq!(platform::autostart(key), None);
}

#[test]
fn second_start_wakes_the_first() {
    let name = format!("listek-test-{}", std::process::id());
    let first = platform::Instance::acquire(&name).expect("první kopie");
    let (tx, rx) = mpsc::channel();
    first.on_second_start(move || tx.send(()).unwrap());
    assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
    assert!(platform::Instance::acquire(&name).is_none());
    rx.recv_timeout(Duration::from_secs(5)).expect("první kopie se měla ozvat");
}

#[test]
fn icon_is_a_paper_with_transparent_corners() {
    for size in [16, 32, 256] {
        let px = icon::pixels(size);
        assert_eq!(px.len(), (size * size * 4) as usize);
        assert_eq!(px[3], 0, "roh má být průhledný");
        let middle = ((size / 2 * size + size / 2) * 4) as usize;
        assert_eq!(px[middle + 3], 255);
    }
}

#[test]
fn hidden_start_waits_for_the_window_to_open_before_hiding_it() {
    use listek::shell::HiddenStart::{Hiding, Opening, Over};
    // Okno ještě nevzniklo. To není totéž co schované.
    assert_eq!(Opening.next(false), Opening);
    assert_eq!(Opening.next(true), Hiding);
    assert_eq!(Hiding.next(true), Hiding);
    assert_eq!(Hiding.next(false), Over);
    assert_eq!(Over.next(true), Over);
}

#[test]
fn address_for_the_phone_can_be_chosen() {
    let args = |list: &[&str]| parse(list.iter().map(|a| a.into()));
    assert_eq!(args(&["--adresa", "127.0.0.1"]).unwrap().address, Some(std::net::Ipv4Addr::LOCALHOST));
    assert!(args(&["--adresa"]).is_err());
    assert!(args(&["--adresa", "doma"]).is_err());
}

#[test]
fn copying_reaches_other_programs() {
    use egui_winit::clipboard::Clipboard;
    // Bez funkce „clipboard“ v eframe má Lístek jen vlastní schránku, která je na začátku prázdný text.
    // Schránka Windows vrátí svůj obsah, nebo nic. Test jen čte, ať nepřepíše, co je zrovna zkopírované.
    let mut clipboard = unsafe { Clipboard::new(None) };
    assert_ne!(clipboard.get().as_deref(), Some(""), "kopírování by zůstalo jen uvnitř Lístku");
}

#[test]
fn updated_copy_can_take_the_place_of_the_old_one() {
    let name = format!("listek-test-vymena-{}", std::process::id());
    let old = platform::Instance::acquire(&name).expect("první kopie");
    old.release();
    assert!(platform::Instance::acquire(&name).is_some());
}

#[test]
fn restart_after_an_update_is_hidden_and_keeps_the_arguments() {
    let list = |list: &[&str]| parse(list.iter().map(|a| a.into())).unwrap();
    for args in [list(&[]), list(&["--slozka", "D:\\moje lístky", "--adresa", "127.0.0.1"])] {
        assert_eq!(parse(args.hidden_again()).unwrap(), Args { hidden: true, ..args });
    }
}
