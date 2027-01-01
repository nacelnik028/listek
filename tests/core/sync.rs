use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use listek::marks::{Mark, Pen};
use listek::store::{Saved, Store};
use listek::sync::{Answer, Ask, Desk, fingerprint, is_safe_name};
use tempfile::TempDir;

const ID: &str = "2027-01-01 12.00.00.txt";

fn desk() -> (TempDir, Desk) {
    let dir = TempDir::new().unwrap();
    let desk = Desk::open(dir.path()).unwrap();
    (dir, desk)
}

fn mark(start: usize, end: usize, pen: Pen) -> Mark {
    Mark { start, end, pen, seed: 7 }
}

fn put(id: &str, text: &str, expect: Option<&str>) -> Ask {
    Ask::Put { id: id.into(), text: text.into(), marks: vec![], modified: 1_700_000_000_000, expect: expect.map(Into::into) }
}

fn done(text: &str) -> (Answer, bool) {
    (Answer::Done { hash: Some(fingerprint(text, &[])) }, true)
}

#[test]
fn fingerprint_sees_text_and_marks_but_not_their_order() {
    let (a, b) = (mark(0, 3, Pen::Yellow), mark(0, 3, Pen::Circle));
    let both = fingerprint("abc", &[a.clone(), b.clone()]);
    assert_eq!(both, fingerprint("abc", &[b, a.clone()]));
    assert_ne!(both, fingerprint("abc", &[a.clone()]));
    assert_ne!(fingerprint("abc", &[a]), fingerprint("abd", &[]));
    assert_eq!(both.len(), 64);
}

#[test]
fn note_from_the_phone_becomes_an_ordinary_file() {
    let (dir, mut desk) = desk();
    let marks = vec![mark(0, 5, Pen::Pink)];
    let ask = Ask::Put {
        id: ID.into(),
        text: "Nákup\nmléko".into(),
        marks: marks.clone(),
        modified: 1_700_000_000_000,
        expect: None,
    };
    let hash = fingerprint("Nákup\nmléko", &marks);
    assert_eq!(desk.answer(ask), (Answer::Done { hash: Some(hash.clone()) }, true));
    assert_eq!(fs::read_to_string(dir.path().join(ID)).unwrap(), "Nákup\nmléko");
    let store = Store::open(dir.path()).unwrap();
    assert_eq!(store.get(ID).unwrap().marks, marks);
    assert_eq!(store.get(ID).unwrap().modified, UNIX_EPOCH + Duration::from_millis(1_700_000_000_000));

    let (Answer::List { digest, notes }, false) = desk.answer(Ask::List { known: None }) else { panic!() };
    assert_eq!(notes, [(ID.to_string(), hash.clone())]);
    assert_eq!(desk.answer(Ask::List { known: Some(digest) }), (Answer::Same, false));
    let (Answer::Notes { notes }, false) = desk.answer(Ask::Get { ids: vec![ID.into(), "jiný.txt".into()] }) else { panic!() };
    assert_eq!(notes.len(), 1);
    assert_eq!((&notes[0].text[..], &notes[0].marks, &notes[0].hash), ("Nákup\nmléko", &marks, &hash));
}

#[test]
fn phone_cannot_overwrite_what_it_has_not_seen() {
    let (dir, mut desk) = desk();
    fs::write(dir.path().join(ID), "napsáno v počítači").unwrap();
    assert_eq!(desk.answer(put(ID, "z mobilu", None)), (Answer::Changed, false));
    let old = fingerprint("starší podoba", &[]);
    assert_eq!(desk.answer(put(ID, "z mobilu", Some(&old))), (Answer::Changed, false));
    assert_eq!(desk.answer(Ask::Delete { id: ID.into(), expect: old }), (Answer::Changed, false));
    assert_eq!(fs::read_to_string(dir.path().join(ID)).unwrap(), "napsáno v počítači");

    let seen = fingerprint("napsáno v počítači", &[]);
    assert_eq!(desk.answer(put(ID, "z mobilu", Some(&seen))), done("z mobilu"));
    // Smazaný lístek se nesmí vrátit jen proto, že ho mobil pořád má.
    fs::remove_file(dir.path().join(ID)).unwrap();
    assert_eq!(desk.answer(put(ID, "znovu", Some(&seen))), (Answer::Changed, false));
}

#[test]
fn note_deleted_on_the_phone_goes_to_the_bin() {
    let (dir, mut desk) = desk();
    desk.answer(put(ID, "na zahození", None));
    let expect = fingerprint("na zahození", &[]);
    assert_eq!(desk.answer(Ask::Delete { id: ID.into(), expect }), (Answer::Done { hash: None }, true));
    assert!(!dir.path().join(ID).exists());
    assert_eq!(fs::read_to_string(dir.path().join("Koš").join(ID)).unwrap(), "na zahození");
}

#[test]
fn names_cannot_lead_out_of_the_folder() {
    for good in [ID, "2027-01-01 12.00.00 (2).txt", "Nákup na víkend.txt", "a.b.TXT"] {
        assert!(is_safe_name(good), "{good}");
    }
    let long = format!("{}.txt", "a".repeat(300));
    for bad in [
        "", ".txt", "..\\x.txt", "../x.txt", "a/b.txt", "C:x.txt", "a.txt:b.txt", "x.exe", "x.txt ", ".zvyrazneni",
        "con.txt", "NUL.txt", "com1.a.txt", "a\n.txt", "a?.txt", "a*.txt", " .txt", &long,
    ] {
        assert!(!is_safe_name(bad), "{bad:?}");
    }
    let (dir, mut desk) = desk();
    let inside = dir.path().join("x");
    fs::create_dir(&inside).unwrap();
    let mut nested = Desk::open(&inside).unwrap();
    assert!(matches!(nested.answer(put("..\\venku.txt", "text", None)), (Answer::Refused { .. }, false)));
    assert!(!dir.path().join("venku.txt").exists());
    assert!(matches!(desk.answer(put(ID, " \n", None)), (Answer::Refused { .. }, false)));
}

#[test]
fn time_from_the_future_does_not_stick_to_the_top() {
    let (dir, mut desk) = desk();
    let ask = Ask::Put { id: ID.into(), text: "text".into(), marks: vec![], modified: 32_503_680_000_000, expect: None };
    desk.answer(ask);
    let modified = Store::open(dir.path()).unwrap().get(ID).unwrap().modified;
    assert!(modified <= SystemTime::now() + Duration::from_secs(2));
}

#[test]
fn open_page_does_not_lose_to_the_phone() {
    let (dir, mut desk) = desk();
    let mut window = Store::open(dir.path()).unwrap();
    window.save(ID, "první", &[]).unwrap();
    desk.answer(put(ID, "z mobilu", Some(&fingerprint("první", &[]))));
    let Saved::Conflict { new_id } = window.save(ID, "z počítače", &[]).unwrap() else { panic!() };
    assert_eq!(window.get(ID).unwrap().text, "z mobilu");
    assert_eq!(window.get(&new_id).unwrap().text, "z počítače");
}

#[test]
fn messages_look_the_same_to_both_sides() {
    let ask = Ask::Put { id: "a.txt".into(), text: "á".into(), marks: vec![mark(0, 1, Pen::Blue)], modified: 5, expect: None };
    let json = r#"{"op":"put","id":"a.txt","text":"á","marks":[{"start":0,"end":1,"pen":"Blue","seed":7}],"modified":5,"expect":null}"#;
    assert_eq!(serde_json::to_string(&ask).unwrap(), json);
    assert_eq!(serde_json::from_str::<Ask>(json).unwrap(), ask);
    assert_eq!(serde_json::to_string(&Answer::Same).unwrap(), r#"{"is":"same"}"#);
    assert_eq!(serde_json::to_string(&Answer::Done { hash: None }).unwrap(), r#"{"is":"done","hash":null}"#);
}
